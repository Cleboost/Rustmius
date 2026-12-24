use crate::core::ssh::{SshCommand, SshEvent, SshSession};
use anyhow::{Context, Result, anyhow};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use iroh::{Endpoint, EndpointAddr, endpoint::presets};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use uuid::Uuid;

pub const MULTIPLAYER_ALPN: &[u8] = b"rustmius/multiplayer/1";
pub const SHARE_BASE_URL: &str = "https://rustmius.cleboost.com/share/";
const RING_BUFFER_MAX_BYTES: usize = 64 * 1024;
const MAX_FRAME_LEN: usize = 4 * 1024 * 1024;
const FRAME_TAG_DATA: u8 = 0x01;
const FRAME_TAG_JSON: u8 = 0x02;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const APPROVAL_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_PENDING_JOIN_REQUESTS: usize = 10;
pub const PROTOCOL_VERSION: u8 = 1;
pub const MIN_TERM_COLS: u32 = 10;
pub const MAX_TERM_COLS: u32 = 1000;
pub const MIN_TERM_ROWS: u32 = 4;
pub const MAX_TERM_ROWS: u32 = 500;

pub fn validate_resize(cols: u32, rows: u32) -> Option<(u32, u32)> {
    if (MIN_TERM_COLS..=MAX_TERM_COLS).contains(&cols)
        && (MIN_TERM_ROWS..=MAX_TERM_ROWS).contains(&rows)
    {
        Some((cols, rows))
    } else {
        None
    }
}

pub fn clamp_resize(cols: u32, rows: u32) -> (u32, u32) {
    (
        cols.clamp(MIN_TERM_COLS, MAX_TERM_COLS),
        rows.clamp(MIN_TERM_ROWS, MAX_TERM_ROWS),
    )
}

fn default_protocol_version() -> u8 {
    PROTOCOL_VERSION
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShareMode {
    #[default]
    Ro,
    Rw,
}

impl ShareMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ShareMode::Ro => "ro",
            ShareMode::Rw => "rw",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShareTicket {
    pub addr: EndpointAddr,
    pub secret: String,
    pub title: String,
    pub mode: ShareMode,
}

impl ShareTicket {
    pub fn encode(&self) -> Result<String> {
        let json = serde_json::to_vec(self).context("serialize ShareTicket")?;
        Ok(URL_SAFE_NO_PAD.encode(json))
    }

    pub fn decode(encoded: &str) -> Result<Self> {
        let bytes = URL_SAFE_NO_PAD
            .decode(encoded.trim())
            .context("decode base64url ticket")?;
        serde_json::from_slice(&bytes).context("deserialize ShareTicket")
    }

    pub fn to_share_url(&self) -> Result<String> {
        let encoded = self.encode()?;
        let title_enc = url_encode_component(&self.title);
        Ok(format!(
            "{SHARE_BASE_URL}#ticket={encoded}&title={title_enc}&mode={}",
            self.mode.as_str()
        ))
    }
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    let mut diff = a.len() ^ b.len();
    let max_len = a.len().max(b.len());
    for i in 0..max_len {
        let ab = a.get(i).copied().unwrap_or(0);
        let bb = b.get(i).copied().unwrap_or(0);
        diff |= std::hint::black_box(ab ^ bb) as usize;
    }
    diff == 0
}

pub fn sanitize_nickname(raw: &str) -> String {
    let filtered: String = raw.chars().filter(|c| !c.is_control()).collect();
    let capped: String = filtered.trim().chars().take(64).collect();
    let trimmed = capped.trim();
    if trimmed.is_empty() {
        "Guest".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn sanitize_github_username(raw: &str) -> Option<String> {
    let cleaned = raw.trim().trim_start_matches('@');
    if cleaned.is_empty() || cleaned.len() > 39 {
        return None;
    }
    if cleaned.starts_with('-') || cleaned.ends_with('-') || cleaned.contains("--") {
        return None;
    }
    if !cleaned
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return None;
    }
    Some(cleaned.to_owned())
}

pub fn github_avatar_url(username: &str) -> String {
    match sanitize_github_username(username) {
        Some(cleaned) => format!("https://github.com/{cleaned}.png?size=64"),
        None => String::new(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomPeer {
    #[serde(default)]
    pub id: Uuid,
    pub nickname: String,
    pub github_username: Option<String>,
    #[serde(default)]
    pub mode: ShareMode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomState {
    pub host_nickname: String,
    pub host_github: Option<String>,
    pub peers: Vec<RoomPeer>,
    pub my_mode: ShareMode,
    pub host_term_size: Option<(u32, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireMsg {
    Hello {
        #[serde(default = "default_protocol_version")]
        protocol_version: u8,
        secret: String,
        title: String,
        #[serde(default)]
        nickname: String,
        #[serde(default)]
        github_username: Option<String>,
    },
    Welcome {
        #[serde(default = "default_protocol_version")]
        protocol_version: u8,
        ok: bool,
        mode: ShareMode,
        title: String,
        reason: Option<String>,
    },
    Data(Vec<u8>),
    Resize {
        cols: u32,
        rows: u32,
    },
    RoomState {
        host_nickname: String,
        host_github: Option<String>,
        peers: Vec<RoomPeer>,
    },
    ModeChanged {
        mode: ShareMode,
    },
    Close,
}

async fn write_tagged_frame<W: AsyncWriteExt + Unpin>(
    w: &mut W,
    tag: u8,
    payload: &[u8],
) -> Result<()> {
    let frame_len = payload.len().saturating_add(1);
    if frame_len > MAX_FRAME_LEN {
        return Err(anyhow!("frame too large: {frame_len} bytes"));
    }
    let len_bytes = (frame_len as u32).to_le_bytes();
    let header = [len_bytes[0], len_bytes[1], len_bytes[2], len_bytes[3], tag];
    if payload.len() <= 4096 {
        let mut stack_buf = [0u8; 4101];
        stack_buf[..5].copy_from_slice(&header);
        stack_buf[5..5 + payload.len()].copy_from_slice(payload);
        w.write_all(&stack_buf[..5 + payload.len()]).await?;
    } else {
        w.write_all(&header).await?;
        w.write_all(payload).await?;
    }
    w.flush().await?;
    Ok(())
}

pub async fn write_frame<W: AsyncWriteExt + Unpin>(w: &mut W, msg: &WireMsg) -> Result<()> {
    match msg {
        WireMsg::Data(bytes) => write_tagged_frame(w, FRAME_TAG_DATA, bytes).await,
        _ => {
            let payload = serde_json::to_vec(msg).context("serialize WireMsg")?;
            write_tagged_frame(w, FRAME_TAG_JSON, &payload).await
        }
    }
}

pub async fn read_frame<R: AsyncReadExt + Unpin>(r: &mut R) -> Result<Option<WireMsg>> {
    let mut len_buf = [0u8; 4];
    match r.read_exact(&mut len_buf).await {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len == 0 {
        return Err(anyhow!("incoming frame has zero length"));
    }
    if len > MAX_FRAME_LEN {
        return Err(anyhow!("incoming frame too large: {len} bytes"));
    }
    let mut tag_buf = [0u8; 1];
    r.read_exact(&mut tag_buf).await?;
    let tag = tag_buf[0];
    let mut rest = vec![0u8; len - 1];
    r.read_exact(&mut rest).await?;
    decode_frame_payload(tag, rest).map(Some)
}

fn decode_frame_payload(tag: u8, rest: Vec<u8>) -> Result<WireMsg> {
    match tag {
        FRAME_TAG_DATA => Ok(WireMsg::Data(rest)),
        FRAME_TAG_JSON => {
            let msg = serde_json::from_slice(&rest).context("deserialize WireMsg")?;
            Ok(msg)
        }
        _ => Err(anyhow!("unknown wire frame tag: {tag:#x}")),
    }
}

enum FrameReadStage {
    Header {
        buf: [u8; 5],
        filled: usize,
    },
    Payload {
        tag: u8,
        buf: Vec<u8>,
        filled: usize,
    },
}

/// Cancel-safe frame reader for use inside `tokio::select!`.
struct FrameReader {
    stage: FrameReadStage,
}

impl FrameReader {
    fn new() -> Self {
        Self {
            stage: FrameReadStage::Header {
                buf: [0u8; 5],
                filled: 0,
            },
        }
    }

    async fn read_frame<R: AsyncReadExt + Unpin>(&mut self, r: &mut R) -> Result<Option<WireMsg>> {
        loop {
            match &mut self.stage {
                FrameReadStage::Header { buf, filled } => {
                    let target = if *filled < 4 { 4 } else { 5 };
                    let n = r.read(&mut buf[*filled..target]).await?;
                    if n == 0 {
                        return if *filled == 0 {
                            Ok(None)
                        } else {
                            Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof).into())
                        };
                    }
                    *filled += n;
                    if *filled == 4 {
                        let len = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
                        if len == 0 {
                            return Err(anyhow!("incoming frame has zero length"));
                        }
                        if len > MAX_FRAME_LEN {
                            return Err(anyhow!("incoming frame too large: {len} bytes"));
                        }
                    } else if *filled == 5 {
                        let len = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
                        let tag = buf[4];
                        let payload_len = len - 1;
                        if payload_len == 0 {
                            self.stage = FrameReadStage::Header {
                                buf: [0u8; 5],
                                filled: 0,
                            };
                            return decode_frame_payload(tag, Vec::new()).map(Some);
                        }
                        self.stage = FrameReadStage::Payload {
                            tag,
                            buf: vec![0u8; payload_len],
                            filled: 0,
                        };
                    }
                }
                FrameReadStage::Payload { tag, buf, filled } => {
                    let n = r.read(&mut buf[*filled..]).await?;
                    if n == 0 {
                        return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof).into());
                    }
                    *filled += n;
                    if *filled == buf.len() {
                        let tag = *tag;
                        let payload = std::mem::take(buf);
                        self.stage = FrameReadStage::Header {
                            buf: [0u8; 5],
                            filled: 0,
                        };
                        return decode_frame_payload(tag, payload).map(Some);
                    }
                }
            }
        }
    }
}

fn is_csi_param_or_intermediate(b: u8) -> bool {
    (0x20..=0x3F).contains(&b)
}

fn is_csi_final(b: u8) -> bool {
    (0x40..=0x7E).contains(&b)
}

/// Fixed-capacity circular byte buffer that avoids `O(capacity)` `memmove` on
/// every terminal output chunk while still producing a UTF-8 / CSI-clean snapshot
/// when a multiplayer share starts.
pub struct ByteRing {
    buf: Vec<u8>,
    max_bytes: usize,
    write_pos: usize,
    full: bool,
}

impl ByteRing {
    pub fn new(max_bytes: usize) -> Self {
        Self {
            buf: Vec::new(),
            max_bytes,
            write_pos: 0,
            full: false,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    pub fn push(&mut self, data: &[u8]) {
        if data.is_empty() || self.max_bytes == 0 {
            return;
        }
        if data.len() >= self.max_bytes {
            let tail = &data[data.len() - self.max_bytes..];
            self.buf.clear();
            self.buf.extend_from_slice(tail);
            self.write_pos = 0;
            self.full = true;
            return;
        }
        if !self.full {
            let rem = self.max_bytes - self.buf.len();
            if data.len() <= rem {
                self.buf.extend_from_slice(data);
                if self.buf.len() == self.max_bytes {
                    self.full = true;
                    self.write_pos = 0;
                }
                return;
            }
            let (first, rest) = data.split_at(rem);
            self.buf.extend_from_slice(first);
            self.full = true;
            self.write_pos = 0;
            self.buf[..rest.len()].copy_from_slice(rest);
            self.write_pos = rest.len();
            return;
        }
        let first_len = (self.max_bytes - self.write_pos).min(data.len());
        self.buf[self.write_pos..self.write_pos + first_len].copy_from_slice(&data[..first_len]);
        let rem = data.len() - first_len;
        if rem > 0 {
            self.buf[..rem].copy_from_slice(&data[first_len..]);
            self.write_pos = rem;
        } else {
            self.write_pos += first_len;
            if self.write_pos == self.max_bytes {
                self.write_pos = 0;
            }
        }
    }

    pub fn snapshot(&self) -> Vec<u8> {
        if self.buf.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(self.buf.len());
        if !self.full || self.write_pos == 0 {
            out.extend_from_slice(&self.buf);
        } else {
            out.extend_from_slice(&self.buf[self.write_pos..]);
            out.extend_from_slice(&self.buf[..self.write_pos]);
        }
        let cut = safe_trim_offset(&out, 0);
        if cut > 0 {
            out.drain(..cut);
        }
        out
    }
}

fn safe_trim_offset(buf: &[u8], initial_cut: usize) -> usize {
    let mut cut = initial_cut;
    // Never start inside a multi-byte UTF-8 character (skip continuation bytes 10xxxxxx).
    while cut < buf.len() && (buf[cut] & 0b1100_0000) == 0b1000_0000 {
        cut += 1;
    }
    // Avoid starting inside a short ANSI CSI sequence (ESC '[' <params> <0x40..=0x7E>).
    const ESC_LOOKBACK: usize = 16;
    const ESC_ADVANCE_LIMIT: usize = 16;
    let search_start = cut.saturating_sub(ESC_LOOKBACK);
    if let Some(rel) = buf[search_start..cut].iter().rposition(|&b| b == 0x1b) {
        let esc_idx = search_start + rel;
        if esc_idx + 1 < buf.len() && buf[esc_idx + 1] == b'[' {
            let params_start = esc_idx + 2;
            let params_valid = params_start >= cut
                || buf[params_start..cut]
                    .iter()
                    .all(|&b| is_csi_param_or_intermediate(b));
            if params_valid {
                let scan_start = cut.max(params_start);
                let scan_end = (scan_start + ESC_ADVANCE_LIMIT).min(buf.len());
                for (offset, &b) in buf[scan_start..scan_end].iter().enumerate() {
                    if is_csi_final(b) {
                        cut = scan_start + offset + 1;
                        while cut < buf.len() && (buf[cut] & 0b1100_0000) == 0b1000_0000 {
                            cut += 1;
                        }
                        break;
                    }
                    if !is_csi_param_or_intermediate(b) {
                        break;
                    }
                }
            }
        }
    }
    cut
}

/// Appends `data` to `buf` and trims older bytes so `buf.len()` stays within
/// `max_bytes` (or slightly shorter when avoiding splitting a UTF-8 character
/// or short ANSI CSI sequence).
pub fn push_ring_capped(buf: &mut Vec<u8>, data: &[u8], max_bytes: usize) {
    if data.len() >= max_bytes {
        buf.clear();
        let start = data.len() - max_bytes;
        let cut = safe_trim_offset(data, start);
        buf.extend_from_slice(&data[cut..]);
        return;
    }
    buf.extend_from_slice(data);
    if buf.len() <= max_bytes {
        return;
    }
    let cut = safe_trim_offset(buf, buf.len() - max_bytes);
    buf.drain(..cut);
}

fn push_ring(buf: &mut Vec<u8>, data: &[u8]) {
    push_ring_capped(buf, data, RING_BUFFER_MAX_BYTES);
}

fn url_encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Extracts the `ticket` parameter from a `rustmius://join#ticket=...` or
/// `https://rustmius.cleboost.com/share/#ticket=...` URL.
pub fn parse_join_uri(uri: &str) -> Option<String> {
    let trimmed = uri.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("rustmius://")
        && !lower.starts_with("https://rustmius.cleboost.com/share/")
    {
        return None;
    }
    let fragment = trimmed.split_once('#')?.1;
    for pair in fragment.split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        if (k == "ticket" || k == "t") && !v.is_empty() {
            return Some(v.to_owned());
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerInfo {
    pub id: Uuid,
    pub nickname: String,
    pub github_username: Option<String>,
    pub mode: ShareMode,
}

struct RingBroadcast {
    buf: Vec<u8>,
    output_tx: broadcast::Sender<Vec<u8>>,
}

type KickMap = Arc<Mutex<HashMap<Uuid, oneshot::Sender<()>>>>;
type PeerTaskMap = Arc<Mutex<HashMap<Uuid, tokio::task::AbortHandle>>>;

struct AbortOnDrop(Option<tokio::task::AbortHandle>);

impl AbortOnDrop {
    fn new(handle: tokio::task::AbortHandle) -> Self {
        Self(Some(handle))
    }

    fn abort_now(&mut self) {
        if let Some(handle) = self.0.take() {
            handle.abort();
        }
    }
}

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.abort_now();
    }
}

fn abort_peer_tasks(peer_tasks: &PeerTaskMap) -> usize {
    let handles: Vec<tokio::task::AbortHandle> = peer_tasks
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .drain()
        .map(|(_, h)| h)
        .collect();
    let count = handles.len();
    for handle in handles {
        handle.abort();
    }
    count
}

async fn wait_shutdown(rx: &mut watch::Receiver<bool>) {
    while !*rx.borrow_and_update() {
        if rx.changed().await.is_err() {
            return;
        }
    }
}

async fn wait_close_cmd(cmd_rx: &mut mpsc::UnboundedReceiver<SshCommand>) {
    while let Some(cmd) = cmd_rx.recv().await {
        if matches!(cmd, SshCommand::Close) {
            return;
        }
    }
}

fn apply_default_mode(
    ticket: &mut ShareTicket,
    default_mode: &Mutex<ShareMode>,
    share_url: &mut String,
    mode: ShareMode,
) {
    ticket.mode = mode;
    *default_mode.lock().unwrap_or_else(|e| e.into_inner()) = mode;
    if let Ok(url) = ticket.to_share_url() {
        *share_url = url;
    }
}

fn trigger_kick(kick_txs: &KickMap, peer_id: Uuid) -> bool {
    let tx = kick_txs
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&peer_id);
    match tx {
        Some(tx) => tx.send(()).is_ok(),
        None => false,
    }
}

async fn wait_kicked(rx: &mut watch::Receiver<bool>) {
    while !*rx.borrow_and_update() {
        if rx.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

/// Handle held by the host session tab while P2P sharing is active.
pub struct ShareHost {
    pub share_url: String,
    ticket: ShareTicket,
    pub mode: ShareMode,
    default_mode: Arc<Mutex<ShareMode>>,
    ring: Arc<Mutex<RingBroadcast>>,
    room_tx: broadcast::Sender<WireMsg>,
    term_size: Arc<Mutex<(u32, u32)>>,
    #[allow(dead_code)]
    peer_count: Arc<AtomicUsize>,
    peers: Arc<Mutex<Vec<PeerInfo>>>,
    peer_mode_txs: Arc<Mutex<HashMap<Uuid, mpsc::UnboundedSender<ShareMode>>>>,
    kick_txs: KickMap,
    peer_tasks: PeerTaskMap,
    shutdown_tx: watch::Sender<bool>,
    closing: Arc<AtomicBool>,
    host_nickname: String,
    host_github: Option<String>,
    endpoint: Endpoint,
    rt: tokio::runtime::Handle,
    abort_handle: tokio::task::AbortHandle,
}

impl ShareHost {
    #[allow(dead_code)]
    pub fn peer_count(&self) -> usize {
        self.peer_count.load(Ordering::Relaxed)
    }

    pub fn share_url(&self) -> String {
        let mut ticket = self.ticket.clone();
        ticket.mode = self.default_mode();
        ticket
            .to_share_url()
            .unwrap_or_else(|_| self.share_url.clone())
    }

    pub fn default_mode(&self) -> ShareMode {
        *self.default_mode.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_default_mode(&mut self, mode: ShareMode) {
        self.mode = mode;
        apply_default_mode(
            &mut self.ticket,
            &self.default_mode,
            &mut self.share_url,
            mode,
        );
    }

    pub fn set_peer_mode(&self, peer_id: Uuid, mode: ShareMode) {
        let found = {
            let mut peers = self.peers.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(p) = peers.iter_mut().find(|p| p.id == peer_id) {
                p.mode = mode;
                true
            } else {
                false
            }
        };
        if found {
            if let Some(tx) = self
                .peer_mode_txs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&peer_id)
            {
                let _ = tx.send(mode);
            }
            let _ = self.room_tx.send(build_room_state_msg(
                &self.host_nickname,
                &self.host_github,
                &self.peers,
            ));
        }
    }

    pub fn kick_peer(&self, peer_id: Uuid) {
        trigger_kick(&self.kick_txs, peer_id);
    }

    pub fn peers(&self) -> Vec<PeerInfo> {
        self.peers.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn broadcast_output(&self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        let mut guard = self.ring.lock().unwrap_or_else(|e| e.into_inner());
        push_ring(&mut guard.buf, data);
        if guard.output_tx.receiver_count() > 0 {
            let _ = guard.output_tx.send(data.to_vec());
        }
    }

    pub fn broadcast_resize(&self, cols: u32, rows: u32) {
        let Some((cols, rows)) = validate_resize(cols, rows) else {
            return;
        };
        *self.term_size.lock().unwrap_or_else(|e| e.into_inner()) = (cols, rows);
        let _ = self.room_tx.send(WireMsg::Resize { cols, rows });
    }

    pub fn stop(&self) {
        let _ = self.shutdown_tx.send(true);
        self.abort_handle.abort();
        abort_peer_tasks(&self.peer_tasks);
        if !self.closing.swap(true, Ordering::AcqRel) {
            let ep = self.endpoint.clone();
            self.rt.spawn(async move {
                let _ = tokio::time::timeout(Duration::from_secs(2), ep.close()).await;
            });
        }
    }

    pub async fn shutdown(&self) {
        self.stop_and_wait(Duration::from_millis(500)).await;
    }

    pub async fn stop_and_wait(&self, timeout: Duration) {
        let start = tokio::time::Instant::now();
        let _ = self.shutdown_tx.send(true);
        self.abort_handle.abort();
        let peer_flush_budget = timeout / 2;
        let _ = tokio::time::timeout(peer_flush_budget, async {
            let mut interval = tokio::time::interval(Duration::from_millis(10));
            loop {
                let empty = self
                    .peer_tasks
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .is_empty();
                if empty {
                    break;
                }
                interval.tick().await;
            }
        })
        .await;
        abort_peer_tasks(&self.peer_tasks);
        if !self.closing.swap(true, Ordering::AcqRel) {
            let remaining = timeout.saturating_sub(start.elapsed());
            let _ = tokio::time::timeout(remaining, self.endpoint.close()).await;
        }
    }
}

impl Drop for ShareHost {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Pending incoming guest connection waiting for host approval.
pub struct JoinRequest {
    pub tab_id: Uuid,
    pub session_title: String,
    pub nickname: String,
    pub github_username: Option<String>,
    pub reply: tokio::sync::oneshot::Sender<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingJoinKey {
    nickname_lower: String,
    github_lower: Option<String>,
}

impl PendingJoinKey {
    fn new(display_name: &str, github_username: &Option<String>) -> Self {
        Self {
            nickname_lower: display_name.to_lowercase(),
            github_lower: github_username.as_deref().map(str::to_lowercase),
        }
    }

    fn matches(&self, other: &Self) -> bool {
        self.nickname_lower == other.nickname_lower
            || match (&self.github_lower, &other.github_lower) {
                (Some(a), Some(b)) => a == b,
                _ => false,
            }
    }
}

struct PendingJoinGuard {
    pending: Arc<Mutex<Vec<PendingJoinKey>>>,
    key: PendingJoinKey,
    active: bool,
}

impl PendingJoinGuard {
    fn remove_now(&mut self) {
        if self.active {
            self.active = false;
            self.pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .retain(|k| k != &self.key);
        }
    }
}

impl Drop for PendingJoinGuard {
    fn drop(&mut self) {
        self.remove_now();
    }
}

fn matches_host_identity(
    nickname: &str,
    github_username: &Option<String>,
    host_nickname: &str,
    host_github: &Option<String>,
) -> bool {
    let nick_match =
        !host_nickname.trim().is_empty() && nickname.eq_ignore_ascii_case(host_nickname.trim());
    let github_match = match (github_username, host_github) {
        (Some(a), Some(b)) => !b.trim().is_empty() && a.trim().eq_ignore_ascii_case(b.trim()),
        _ => false,
    };
    nick_match || github_match
}

fn peer_collision(nickname: &str, github_username: &Option<String>, peers: &[PeerInfo]) -> bool {
    peers.iter().any(|p| {
        p.nickname.eq_ignore_ascii_case(nickname)
            || match (&p.github_username, github_username) {
                (Some(a), Some(b)) => {
                    !b.trim().is_empty() && a.trim().eq_ignore_ascii_case(b.trim())
                }
                _ => false,
            }
    })
}

fn resolve_guest_nickname(hello_nickname: &str, host_nickname: &str, peers: &[PeerInfo]) -> String {
    let cleaned: String = hello_nickname
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(64)
        .collect();
    let trimmed = cleaned.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    let is_taken = |candidate: &str| {
        (!host_nickname.trim().is_empty() && candidate.eq_ignore_ascii_case(host_nickname.trim()))
            || peers
                .iter()
                .any(|p| p.nickname.eq_ignore_ascii_case(candidate))
    };
    if !is_taken("Guest") {
        return "Guest".to_string();
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("Guest {n}");
        if !is_taken(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

struct PeerTaskGuard {
    task_id: Uuid,
    peer_tasks: PeerTaskMap,
    active: bool,
}

impl Drop for PeerTaskGuard {
    fn drop(&mut self) {
        if self.active {
            self.peer_tasks
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&self.task_id);
        }
    }
}

struct PeerGuard {
    id: Uuid,
    task_id: Uuid,
    peer_tasks: PeerTaskMap,
    peers: Arc<AtomicUsize>,
    peer_list: Arc<Mutex<Vec<PeerInfo>>>,
    peer_mode_txs: Arc<Mutex<HashMap<Uuid, mpsc::UnboundedSender<ShareMode>>>>,
    kick_txs: KickMap,
    room_tx: broadcast::Sender<WireMsg>,
    host_nickname: String,
    host_github: Option<String>,
    ctx: egui::Context,
}

impl Drop for PeerGuard {
    fn drop(&mut self) {
        self.peer_tasks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.task_id);
        self.peers.fetch_sub(1, Ordering::Relaxed);
        self.peer_list
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|p| p.id != self.id);
        self.peer_mode_txs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.id);
        self.kick_txs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.id);
        let _ = self.room_tx.send(build_room_state_msg(
            &self.host_nickname,
            &self.host_github,
            &self.peer_list,
        ));
        self.ctx.request_repaint();
    }
}

fn build_room_state_msg(
    host_nickname: &str,
    host_github: &Option<String>,
    peer_list: &Arc<Mutex<Vec<PeerInfo>>>,
) -> WireMsg {
    let peers = peer_list
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|p| RoomPeer {
            id: p.id,
            nickname: p.nickname.clone(),
            github_username: p.github_username.clone(),
            mode: p.mode,
        })
        .collect();
    WireMsg::RoomState {
        host_nickname: host_nickname.to_string(),
        host_github: host_github.clone(),
        peers,
    }
}

/// Starts an iroh P2P share host bound to an existing SSH session's `cmd_tx`.
#[allow(clippy::too_many_arguments)]
pub async fn start_host(
    tab_id: Uuid,
    title: String,
    mode: ShareMode,
    host_nickname: String,
    host_github: Option<String>,
    initial_cols: u32,
    initial_rows: u32,
    ssh_cmd_tx: mpsc::UnboundedSender<SshCommand>,
    join_req_tx: mpsc::UnboundedSender<JoinRequest>,
    ctx: egui::Context,
) -> Result<ShareHost> {
    let endpoint = Endpoint::builder(presets::N0)
        .alpns(vec![MULTIPLAYER_ALPN.to_vec()])
        .bind()
        .await
        .context("bind iroh host endpoint")?;

    if tokio::time::timeout(std::time::Duration::from_secs(10), endpoint.online())
        .await
        .is_err()
    {
        tracing::warn!(
            "timed out waiting for iroh host endpoint to come online; continuing with best-effort address"
        );
    }

    let addr = endpoint.addr();
    let secret = Uuid::new_v4().simple().to_string();
    let ticket = ShareTicket {
        addr,
        secret: secret.clone(),
        title: title.clone(),
        mode,
    };
    let share_url = ticket.to_share_url()?;

    let host_nickname = sanitize_nickname(&host_nickname);
    let host_github = host_github.and_then(|g| sanitize_github_username(&g));
    let (output_tx, _) = broadcast::channel::<Vec<u8>>(256);
    let (room_tx, _) = broadcast::channel::<WireMsg>(32);
    let ring = Arc::new(Mutex::new(RingBroadcast {
        buf: Vec::new(),
        output_tx,
    }));
    let peer_count = Arc::new(AtomicUsize::new(0));
    let peers = Arc::new(Mutex::new(Vec::<PeerInfo>::new()));
    let peer_mode_txs: Arc<Mutex<HashMap<Uuid, mpsc::UnboundedSender<ShareMode>>>> =
        Arc::new(Mutex::new(HashMap::new()));
    let kick_txs: KickMap = Arc::new(Mutex::new(HashMap::new()));
    let peer_tasks: PeerTaskMap = Arc::new(Mutex::new(HashMap::new()));
    let (shutdown_tx, mut accept_shutdown_rx) = watch::channel(false);
    let closing = Arc::new(AtomicBool::new(false));
    let pending_joins = Arc::new(Mutex::new(Vec::<PendingJoinKey>::new()));
    let default_mode = Arc::new(Mutex::new(mode));
    let term_size = Arc::new(Mutex::new(clamp_resize(initial_cols, initial_rows)));

    let accept_room_tx = room_tx.clone();
    let accept_ring = ring.clone();
    let accept_peers = peer_count.clone();
    let accept_peer_list = peers.clone();
    let accept_peer_mode_txs = peer_mode_txs.clone();
    let accept_kick_txs = kick_txs.clone();
    let accept_peer_tasks = peer_tasks.clone();
    let accept_pending_joins = pending_joins.clone();
    let accept_default_mode = default_mode.clone();
    let accept_host_nickname = host_nickname.clone();
    let accept_host_github = host_github.clone();
    let accept_term_size = term_size.clone();
    let endpoint_for_host = endpoint.clone();
    let ticket_for_host = ticket.clone();

    let handle = tokio::spawn(async move {
        loop {
            let incoming = tokio::select! {
                _ = wait_shutdown(&mut accept_shutdown_rx) => break,
                res = endpoint.accept() => match res {
                    Some(incoming) => incoming,
                    None => break,
                },
            };
            let conn = tokio::select! {
                _ = wait_shutdown(&mut accept_shutdown_rx) => break,
                res = incoming => match res {
                    Ok(c) => c,
                    Err(e) => {
                        tracing::warn!("multiplayer incoming connection failed: {e:#}");
                        continue;
                    }
                },
            };
            let secret = secret.clone();
            let title = title.clone();
            let host_nickname = accept_host_nickname.clone();
            let host_github = accept_host_github.clone();
            let room_tx = accept_room_tx.clone();
            let ring = accept_ring.clone();
            let peers = accept_peers.clone();
            let peer_list = accept_peer_list.clone();
            let peer_mode_txs = accept_peer_mode_txs.clone();
            let kick_txs = accept_kick_txs.clone();
            let peer_tasks = accept_peer_tasks.clone();
            let mut shutdown_rx_task = accept_shutdown_rx.clone();
            let pending_joins = accept_pending_joins.clone();
            let default_mode_ref = accept_default_mode.clone();
            let term_size = accept_term_size.clone();
            let cmd_tx = ssh_cmd_tx.clone();
            let join_tx = join_req_tx.clone();
            let ctx = ctx.clone();

            let task_id = Uuid::new_v4();
            let mut tasks_guard = accept_peer_tasks.lock().unwrap_or_else(|e| e.into_inner());
            if *accept_shutdown_rx.borrow() {
                break;
            }
            let task_handle = tokio::spawn(async move {
                let mut task_guard = PeerTaskGuard {
                    task_id,
                    peer_tasks: peer_tasks.clone(),
                    active: true,
                };
                let (mut send, mut recv) = tokio::select! {
                    _ = wait_shutdown(&mut shutdown_rx_task) => return,
                    res = tokio::time::timeout(HANDSHAKE_TIMEOUT, conn.accept_bi()) => match res {
                        Ok(Ok(s)) => s,
                        Ok(Err(e)) => {
                            tracing::warn!("multiplayer accept_bi failed: {e:#}");
                            return;
                        }
                        Err(_) => {
                            tracing::warn!("multiplayer accept_bi timed out");
                            return;
                        }
                    },
                };

                let (hello_secret, hello_nickname, hello_github) = tokio::select! {
                    _ = wait_shutdown(&mut shutdown_rx_task) => return,
                    res = tokio::time::timeout(HANDSHAKE_TIMEOUT, read_frame(&mut recv)) => match res {
                        Ok(Ok(Some(WireMsg::Hello {
                            secret: s,
                            nickname,
                            github_username,
                            ..
                        }))) => (s, nickname, github_username),
                        Ok(_) => return,
                        Err(_) => {
                            tracing::warn!("multiplayer hello read timed out");
                            return;
                        }
                    },
                };
                if !constant_time_eq(&hello_secret, &secret) {
                    let current_mode = *default_mode_ref.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = write_frame(
                        &mut send,
                        &WireMsg::Welcome {
                            protocol_version: PROTOCOL_VERSION,
                            ok: false,
                            mode: current_mode,
                            title,
                            reason: Some("invalid secret".into()),
                        },
                    )
                    .await;
                    return;
                }

                let hello_github = hello_github.and_then(|g| sanitize_github_username(&g));
                let (display_name, impersonates_host, already_connected) = {
                    let list = peer_list.lock().unwrap_or_else(|e| e.into_inner());
                    let name = resolve_guest_nickname(&hello_nickname, &host_nickname, &list);
                    let impersonates =
                        matches_host_identity(&name, &hello_github, &host_nickname, &host_github);
                    let exists = peer_collision(&name, &hello_github, &list);
                    (name, impersonates, exists)
                };
                if impersonates_host {
                    let current_mode = *default_mode_ref.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = write_frame(
                        &mut send,
                        &WireMsg::Welcome {
                            protocol_version: PROTOCOL_VERSION,
                            ok: false,
                            mode: current_mode,
                            title,
                            reason: Some("cannot use host identity".into()),
                        },
                    )
                    .await;
                    return;
                }
                if already_connected {
                    let current_mode = *default_mode_ref.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = write_frame(
                        &mut send,
                        &WireMsg::Welcome {
                            protocol_version: PROTOCOL_VERSION,
                            ok: false,
                            mode: current_mode,
                            title,
                            reason: Some("already connected".into()),
                        },
                    )
                    .await;
                    return;
                }
                let join_key = PendingJoinKey::new(&display_name, &hello_github);
                let pending_err = {
                    let mut pending = pending_joins.lock().unwrap_or_else(|e| e.into_inner());
                    if pending.iter().any(|k| k.matches(&join_key)) {
                        Some("join request already pending")
                    } else if pending.len() >= MAX_PENDING_JOIN_REQUESTS {
                        Some("too many pending join requests")
                    } else {
                        pending.push(join_key.clone());
                        None
                    }
                };
                if let Some(reason) = pending_err {
                    let current_mode = *default_mode_ref.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = write_frame(
                        &mut send,
                        &WireMsg::Welcome {
                            protocol_version: PROTOCOL_VERSION,
                            ok: false,
                            mode: current_mode,
                            title,
                            reason: Some(reason.into()),
                        },
                    )
                    .await;
                    return;
                }
                let mut pending_guard = PendingJoinGuard {
                    pending: pending_joins,
                    key: join_key,
                    active: true,
                };
                let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
                if join_tx
                    .send(JoinRequest {
                        tab_id,
                        session_title: title.clone(),
                        nickname: display_name.clone(),
                        github_username: hello_github.clone(),
                        reply: reply_tx,
                    })
                    .is_err()
                {
                    return;
                }
                ctx.request_repaint();
                let accepted = tokio::select! {
                    _ = wait_shutdown(&mut shutdown_rx_task) => {
                        pending_guard.remove_now();
                        return;
                    }
                    res = reply_rx => res.unwrap_or(false),
                    _ = tokio::time::sleep(APPROVAL_TIMEOUT) => {
                        pending_guard.remove_now();
                        let current_mode = *default_mode_ref.lock().unwrap_or_else(|e| e.into_inner());
                        let _ = write_frame(
                            &mut send,
                            &WireMsg::Welcome {
                                protocol_version: PROTOCOL_VERSION,
                                ok: false,
                                mode: current_mode,
                                title: title.clone(),
                                reason: Some("join request timed out".into()),
                            },
                        )
                        .await;
                        return;
                    }
                    frame = read_frame(&mut recv) => {
                        pending_guard.remove_now();
                        match frame {
                            Ok(Some(WireMsg::Close)) | Ok(None) | Err(_) => return,
                            Ok(Some(_)) => {
                                let current_mode = *default_mode_ref.lock().unwrap_or_else(|e| e.into_inner());
                                let _ = write_frame(
                                    &mut send,
                                    &WireMsg::Welcome {
                                        protocol_version: PROTOCOL_VERSION,
                                        ok: false,
                                        mode: current_mode,
                                        title: title.clone(),
                                        reason: Some("unexpected message before welcome".into()),
                                    },
                                )
                                .await;
                                return;
                            }
                        }
                    }
                };
                if !accepted {
                    pending_guard.remove_now();
                    let current_mode = *default_mode_ref.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = write_frame(
                        &mut send,
                        &WireMsg::Welcome {
                            protocol_version: PROTOCOL_VERSION,
                            ok: false,
                            mode: current_mode,
                            title,
                            reason: Some("rejected by host".into()),
                        },
                    )
                    .await;
                    return;
                }

                // Atomically re-check identity/collision and register the peer
                // before sending Welcome so no TOCTOU race can admit duplicates.
                #[allow(clippy::type_complexity)]
                let register_result: Result<
                    (
                        PeerInfo,
                        ShareMode,
                        mpsc::UnboundedReceiver<ShareMode>,
                        oneshot::Receiver<()>,
                    ),
                    (&'static str, ShareMode),
                > = {
                    let default_guard = default_mode_ref.lock().unwrap_or_else(|e| e.into_inner());
                    let current_mode = *default_guard;
                    let mut list = peer_list.lock().unwrap_or_else(|e| e.into_inner());
                    if matches_host_identity(
                        &display_name,
                        &hello_github,
                        &host_nickname,
                        &host_github,
                    ) {
                        Err(("cannot use host identity", current_mode))
                    } else if peer_collision(&display_name, &hello_github, &list) {
                        Err(("already connected", current_mode))
                    } else {
                        let info = PeerInfo {
                            id: Uuid::new_v4(),
                            nickname: display_name.clone(),
                            github_username: hello_github.clone(),
                            mode: current_mode,
                        };
                        let (mode_tx, mode_rx) = mpsc::unbounded_channel();
                        peer_mode_txs
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(info.id, mode_tx);
                        let (kick_tx, kick_rx) = oneshot::channel();
                        kick_txs
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(info.id, kick_tx);
                        peers.fetch_add(1, Ordering::Relaxed);
                        list.push(info.clone());
                        Ok((info, current_mode, mode_rx, kick_rx))
                    }
                };
                let (peer_info, current_mode, mut mode_rx, kick_rx) = match register_result {
                    Ok(res) => res,
                    Err((reason, current_mode)) => {
                        let _ = write_frame(
                            &mut send,
                            &WireMsg::Welcome {
                                protocol_version: PROTOCOL_VERSION,
                                ok: false,
                                mode: current_mode,
                                title,
                                reason: Some(reason.into()),
                            },
                        )
                        .await;
                        return;
                    }
                };
                if *shutdown_rx_task.borrow() {
                    return;
                }
                task_guard.active = false;
                let _peer_guard = PeerGuard {
                    id: peer_info.id,
                    task_id,
                    peer_tasks: peer_tasks.clone(),
                    peers: peers.clone(),
                    peer_list: peer_list.clone(),
                    peer_mode_txs: peer_mode_txs.clone(),
                    kick_txs: kick_txs.clone(),
                    room_tx: room_tx.clone(),
                    host_nickname: host_nickname.clone(),
                    host_github: host_github.clone(),
                    ctx: ctx.clone(),
                };
                pending_guard.remove_now();

                let (kicked_tx, mut kicked_rx_recv) = watch::channel(false);
                let mut kicked_rx_send = kicked_rx_recv.clone();
                let mut shutdown_rx_send = shutdown_rx_task.clone();
                let kick_bridge = tokio::spawn(async move {
                    if kick_rx.await.is_ok() {
                        let _ = kicked_tx.send(true);
                    }
                });
                let mut kick_abort = AbortOnDrop::new(kick_bridge.abort_handle());

                if write_frame(
                    &mut send,
                    &WireMsg::Welcome {
                        protocol_version: PROTOCOL_VERSION,
                        ok: true,
                        mode: current_mode,
                        title,
                        reason: None,
                    },
                )
                .await
                .is_err()
                {
                    return;
                }

                // Subscribe BEFORE reading term_size and cloning the ring snapshot so there is zero gap or duplication.
                let (mut rx, mut room_rx, snapshot) = {
                    let guard = ring.lock().unwrap_or_else(|e| e.into_inner());
                    let rx = guard.output_tx.subscribe();
                    let room_rx = room_tx.subscribe();
                    let snapshot = guard.buf.clone();
                    (rx, room_rx, snapshot)
                };
                let (cur_cols, cur_rows) = *term_size.lock().unwrap_or_else(|e| e.into_inner());

                // Send host's authoritative terminal dimensions before the snapshot.
                if write_frame(
                    &mut send,
                    &WireMsg::Resize {
                        cols: cur_cols,
                        rows: cur_rows,
                    },
                )
                .await
                .is_err()
                {
                    return;
                }

                // Send recent terminal output so the guest sees current screen state.
                if !snapshot.is_empty()
                    && write_frame(&mut send, &WireMsg::Data(snapshot))
                        .await
                        .is_err()
                {
                    return;
                }

                let _ = room_tx.send(build_room_state_msg(
                    &host_nickname,
                    &host_github,
                    &peer_list,
                ));
                ctx.request_repaint();

                let ring_for_send = ring.clone();
                let send_task = tokio::spawn(async move {
                    loop {
                        tokio::select! {
                            _ = wait_kicked(&mut kicked_rx_send) => break,
                            _ = wait_shutdown(&mut shutdown_rx_send) => break,
                            chunk = rx.recv() => {
                                match chunk {
                                    Ok(data) => {
                                        if write_frame(&mut send, &WireMsg::Data(data)).await.is_err() {
                                            break;
                                        }
                                    }
                                    Err(broadcast::error::RecvError::Lagged(n)) => {
                                        tracing::warn!(
                                            "multiplayer peer lagged by {n} messages; resending ring snapshot"
                                        );
                                        let snapshot = ring_for_send
                                            .lock()
                                            .unwrap_or_else(|e| e.into_inner())
                                            .buf
                                            .clone();
                                        if !snapshot.is_empty()
                                            && write_frame(&mut send, &WireMsg::Data(snapshot))
                                                .await
                                                .is_err()
                                        {
                                            break;
                                        }
                                    }
                                    Err(broadcast::error::RecvError::Closed) => break,
                                }
                            }
                            msg = room_rx.recv() => {
                                match msg {
                                    Ok(room_msg) => {
                                        if write_frame(&mut send, &room_msg).await.is_err() {
                                            break;
                                        }
                                    }
                                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                                    Err(broadcast::error::RecvError::Closed) => break,
                                }
                            }
                            mode_update = mode_rx.recv() => {
                                match mode_update {
                                    Some(new_mode) => {
                                        if write_frame(&mut send, &WireMsg::ModeChanged { mode: new_mode }).await.is_err() {
                                            break;
                                        }
                                    }
                                    None => break,
                                }
                            }
                        }
                    }
                    let _ = write_frame(&mut send, &WireMsg::Close).await;
                });
                let mut send_abort = AbortOnDrop::new(send_task.abort_handle());

                let mut kicked = false;
                let mut shutting_down = false;
                loop {
                    let msg = tokio::select! {
                        _ = wait_kicked(&mut kicked_rx_recv) => {
                            kicked = true;
                            break;
                        }
                        _ = wait_shutdown(&mut shutdown_rx_task) => {
                            shutting_down = true;
                            break;
                        }
                        res = read_frame(&mut recv) => {
                            match res {
                                Ok(Some(msg)) => msg,
                                Ok(None) | Err(_) => break,
                            }
                        }
                    };
                    let is_rw = peer_list
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .iter()
                        .find(|p| p.id == peer_info.id)
                        .is_some_and(|p| p.mode == ShareMode::Rw);
                    match msg {
                        WireMsg::Data(bytes) if is_rw => {
                            let _ = cmd_tx.send(SshCommand::Data(bytes));
                        }
                        // Host is authoritative for PTY dimensions; ignore guest Resize frames.
                        WireMsg::Resize { .. } => {}
                        WireMsg::Close => break,
                        _ => {}
                    }
                }

                if kicked || shutting_down {
                    let wait_dur = if shutting_down {
                        Duration::from_millis(200)
                    } else {
                        Duration::from_secs(2)
                    };
                    let _ = tokio::time::timeout(wait_dur, send_task).await;
                }
                send_abort.abort_now();
                kick_abort.abort_now();
                drop(_peer_guard);
            });
            tasks_guard.insert(task_id, task_handle.abort_handle());
            drop(tasks_guard);
        }
    });

    Ok(ShareHost {
        share_url,
        ticket: ticket_for_host,
        mode,
        default_mode,
        ring,
        room_tx,
        term_size,
        peer_count,
        peers,
        peer_mode_txs,
        kick_txs,
        peer_tasks,
        shutdown_tx,
        closing,
        host_nickname,
        host_github,
        endpoint: endpoint_for_host,
        rt: tokio::runtime::Handle::current(),
        abort_handle: handle.abort_handle(),
    })
}

async fn run_guest_loop<R, W>(
    mut recv: R,
    mut send: W,
    cmd_rx: &mut mpsc::UnboundedReceiver<SshCommand>,
    evt_tx: &mpsc::Sender<SshEvent>,
    room_state: &Arc<Mutex<Option<RoomState>>>,
    welcome_mode: ShareMode,
    ctx: &egui::Context,
) where
    R: AsyncReadExt + Unpin,
    W: AsyncWriteExt + Unpin,
{
    let mut reader = FrameReader::new();
    let mut emit_closed = false;
    loop {
        tokio::select! {
            frame = reader.read_frame(&mut recv) => {
                match frame {
                    Ok(Some(msg)) => match msg {
                        WireMsg::Data(bytes) => {
                            if evt_tx.send(SshEvent::Output(bytes)).await.is_err() {
                                break;
                            }
                            ctx.request_repaint();
                        }
                        WireMsg::Resize { cols, rows } => {
                            if let Some((cols, rows)) = validate_resize(cols, rows) {
                                let mut guard =
                                    room_state.lock().unwrap_or_else(|e| e.into_inner());
                                match guard.as_mut() {
                                    Some(rs) => rs.host_term_size = Some((cols, rows)),
                                    None => {
                                        *guard = Some(RoomState {
                                            host_nickname: String::new(),
                                            host_github: None,
                                            peers: Vec::new(),
                                            my_mode: welcome_mode,
                                            host_term_size: Some((cols, rows)),
                                        });
                                    }
                                }
                                drop(guard);
                                ctx.request_repaint();
                            }
                        }
                        WireMsg::RoomState {
                            host_nickname,
                            host_github,
                            peers,
                        } => {
                            let mut guard =
                                room_state.lock().unwrap_or_else(|e| e.into_inner());
                            let my_mode = guard
                                .as_ref()
                                .map(|rs| rs.my_mode)
                                .unwrap_or(welcome_mode);
                            let host_term_size =
                                guard.as_ref().and_then(|rs| rs.host_term_size);
                            *guard = Some(RoomState {
                                host_nickname,
                                host_github,
                                peers,
                                my_mode,
                                host_term_size,
                            });
                            drop(guard);
                            ctx.request_repaint();
                        }
                        WireMsg::ModeChanged { mode } => {
                            let mut guard =
                                room_state.lock().unwrap_or_else(|e| e.into_inner());
                            if let Some(rs) = guard.as_mut() {
                                rs.my_mode = mode;
                            } else {
                                *guard = Some(RoomState {
                                    host_nickname: String::new(),
                                    host_github: None,
                                    peers: Vec::new(),
                                    my_mode: mode,
                                    host_term_size: None,
                                });
                            }
                            drop(guard);
                            ctx.request_repaint();
                        }
                        WireMsg::Close => {
                            emit_closed = true;
                            break;
                        }
                        _ => {}
                    },
                    Ok(None) | Err(_) => {
                        emit_closed = true;
                        break;
                    }
                }
            }
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(SshCommand::Data(bytes)) => {
                        let is_rw = room_state
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .as_ref()
                            .is_some_and(|rs| rs.my_mode == ShareMode::Rw);
                        if !is_rw {
                            continue;
                        }
                        if write_frame(&mut send, &WireMsg::Data(bytes)).await.is_err() {
                            emit_closed = true;
                            break;
                        }
                    }
                    // Host is authoritative for PTY dimensions; never send guest Resize upstream.
                    Some(SshCommand::Resize { .. }) => continue,
                    Some(SshCommand::Close) | None => {
                        let _ = tokio::time::timeout(
                            Duration::from_millis(300),
                            write_frame(&mut send, &WireMsg::Close),
                        )
                        .await;
                        break;
                    }
                }
            }
        }
    }
    if emit_closed {
        let _ = evt_tx.send(SshEvent::Closed).await;
        ctx.request_repaint();
    }
}

/// Spawns a guest `SshSession` backed by an iroh P2P connection instead of SSH.
#[allow(clippy::type_complexity)]
pub fn spawn_guest_session(
    rt: &tokio::runtime::Handle,
    ctx: egui::Context,
    ticket_str: String,
    nickname: String,
    github_username: Option<String>,
) -> Result<(String, SshSession, Arc<Mutex<Option<RoomState>>>)> {
    let ticket = ShareTicket::decode(&ticket_str)?;
    let title = ticket.title.clone();
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<SshCommand>();
    let (evt_tx, evt_rx) = mpsc::channel::<SshEvent>(256);
    let room_state: Arc<Mutex<Option<RoomState>>> = Arc::new(Mutex::new(None));
    let room_state_task = room_state.clone();

    let handle = rt.spawn(async move {
        let endpoint = tokio::select! {
            _ = wait_close_cmd(&mut cmd_rx) => return,
            res = Endpoint::bind(presets::N0) => match res {
                Ok(e) => e,
                Err(e) => {
                    let _ = evt_tx
                        .send(SshEvent::Error(format!("iroh bind failed: {e:#}")))
                        .await;
                    ctx.request_repaint();
                    return;
                }
            },
        };

        let conn = tokio::select! {
            _ = wait_close_cmd(&mut cmd_rx) => {
                let _ = tokio::time::timeout(Duration::from_secs(2), endpoint.close()).await;
                return;
            }
            res = endpoint.connect(ticket.addr, MULTIPLAYER_ALPN) => match res {
                Ok(c) => c,
                Err(e) => {
                    let _ = evt_tx
                        .send(SshEvent::Error(format!("connect failed: {e:#}")))
                        .await;
                    ctx.request_repaint();
                    endpoint.close().await;
                    return;
                }
            },
        };

        let (mut send, mut recv) = tokio::select! {
            _ = wait_close_cmd(&mut cmd_rx) => {
                let _ = tokio::time::timeout(Duration::from_secs(2), endpoint.close()).await;
                return;
            }
            res = conn.open_bi() => match res {
                Ok(s) => s,
                Err(e) => {
                    let _ = evt_tx
                        .send(SshEvent::Error(format!("open stream failed: {e:#}")))
                        .await;
                    ctx.request_repaint();
                    endpoint.close().await;
                    return;
                }
            },
        };

        let hello = WireMsg::Hello {
            protocol_version: PROTOCOL_VERSION,
            secret: ticket.secret,
            title: ticket.title,
            nickname,
            github_username,
        };
        let hello_res = tokio::select! {
            _ = wait_close_cmd(&mut cmd_rx) => {
                let _ = tokio::time::timeout(Duration::from_secs(2), endpoint.close()).await;
                return;
            }
            res = write_frame(&mut send, &hello) => res,
        };
        if hello_res.is_err() {
            let _ = evt_tx
                .send(SshEvent::Error("failed to send hello".into()))
                .await;
            ctx.request_repaint();
            endpoint.close().await;
            return;
        }

        let welcome_res = tokio::select! {
            _ = wait_close_cmd(&mut cmd_rx) => {
                let _ = tokio::time::timeout(
                    Duration::from_millis(300),
                    write_frame(&mut send, &WireMsg::Close),
                )
                .await;
                let _ = tokio::time::timeout(Duration::from_secs(2), endpoint.close()).await;
                return;
            }
            res = read_frame(&mut recv) => res,
        };
        let welcome_mode = match welcome_res {
            Ok(Some(WireMsg::Welcome { ok: true, mode, .. })) => {
                *room_state_task.lock().unwrap_or_else(|e| e.into_inner()) = Some(RoomState {
                    host_nickname: String::new(),
                    host_github: None,
                    peers: Vec::new(),
                    my_mode: mode,
                    host_term_size: None,
                });
                let _ = evt_tx.send(SshEvent::Connected).await;
                ctx.request_repaint();
                mode
            }
            Ok(Some(WireMsg::Welcome {
                ok: false, reason, ..
            })) => {
                let _ = evt_tx
                    .send(SshEvent::Error(
                        reason.unwrap_or_else(|| "rejected by host".into()),
                    ))
                    .await;
                ctx.request_repaint();
                let _ = tokio::time::timeout(Duration::from_secs(2), endpoint.close()).await;
                return;
            }
            _ => {
                let _ = evt_tx
                    .send(SshEvent::Error("invalid welcome from host".into()))
                    .await;
                ctx.request_repaint();
                let _ = tokio::time::timeout(Duration::from_secs(2), endpoint.close()).await;
                return;
            }
        };

        run_guest_loop(
            recv,
            send,
            &mut cmd_rx,
            &evt_tx,
            &room_state_task,
            welcome_mode,
            &ctx,
        )
        .await;
        let _ = tokio::time::timeout(Duration::from_secs(2), endpoint.close()).await;
    });

    Ok((
        title,
        SshSession {
            cmd_tx,
            evt_rx,
            abort_handle: handle.abort_handle(),
        },
        room_state,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_msg_roundtrip() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let (mut a, mut b) = tokio::io::duplex(4096);
            let samples = vec![
                WireMsg::Hello {
                    protocol_version: PROTOCOL_VERSION,
                    secret: "abc123".into(),
                    title: "prod-server".into(),
                    nickname: "Alice".into(),
                    github_username: Some("octocat".into()),
                },
                WireMsg::Welcome {
                    protocol_version: PROTOCOL_VERSION,
                    ok: true,
                    mode: ShareMode::Rw,
                    title: "prod-server".into(),
                    reason: None,
                },
                WireMsg::Data(b"ls -la\r\n".to_vec()),
                WireMsg::Resize {
                    cols: 120,
                    rows: 36,
                },
                WireMsg::ModeChanged {
                    mode: ShareMode::Rw,
                },
                WireMsg::ModeChanged {
                    mode: ShareMode::Ro,
                },
                WireMsg::Close,
            ];
            for msg in samples {
                write_frame(&mut a, &msg).await.unwrap();
                let decoded = read_frame(&mut b).await.unwrap().unwrap();
                assert_eq!(decoded, msg);
            }
        });
    }

    #[test]
    fn room_peer_legacy_json_defaults() {
        let legacy = r#"{"nickname":"Alice","github_username":"octocat"}"#;
        let peer: RoomPeer = serde_json::from_str(legacy).expect("deserialize legacy RoomPeer");
        assert_eq!(peer.id, Uuid::nil());
        assert_eq!(peer.nickname, "Alice");
        assert_eq!(peer.github_username.as_deref(), Some("octocat"));
        assert_eq!(peer.mode, ShareMode::Ro);
    }

    #[test]
    fn mode_changed_wire_roundtrip() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let (mut a, mut b) = tokio::io::duplex(256);
            for mode in [ShareMode::Ro, ShareMode::Rw] {
                let msg = WireMsg::ModeChanged { mode };
                write_frame(&mut a, &msg).await.unwrap();
                let decoded = read_frame(&mut b).await.unwrap().unwrap();
                assert_eq!(decoded, msg);
            }
        });
    }

    #[test]
    fn binary_data_frame_wire_size() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let data = b"hello binary terminal \x1b[32mgreen\x1b[0m\r\n".to_vec();
            let mut wire = Vec::new();
            write_frame(&mut wire, &WireMsg::Data(data.clone()))
                .await
                .unwrap();

            assert_eq!(wire.len(), 5 + data.len());
            let len = u32::from_le_bytes(wire[..4].try_into().unwrap()) as usize;
            assert_eq!(len, 1 + data.len());
            assert_eq!(wire[4], FRAME_TAG_DATA);
            assert_eq!(&wire[5..], data.as_slice());

            let mut cursor = std::io::Cursor::new(wire);
            let decoded = read_frame(&mut cursor).await.unwrap().unwrap();
            assert_eq!(decoded, WireMsg::Data(data));
        });
    }

    #[test]
    fn read_frame_rejects_unknown_tag_and_zero_length() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            // Zero-length frame
            let zero_frame = 0u32.to_le_bytes().to_vec();
            let mut cursor = std::io::Cursor::new(zero_frame);
            let err = read_frame(&mut cursor).await.unwrap_err();
            assert!(err.to_string().contains("zero length"), "got: {err:#}");

            // Unknown tag frame
            let mut unknown_frame = Vec::new();
            unknown_frame.extend_from_slice(&2u32.to_le_bytes());
            unknown_frame.push(0xFF);
            unknown_frame.push(0x00);
            let mut cursor = std::io::Cursor::new(unknown_frame);
            let err = read_frame(&mut cursor).await.unwrap_err();
            assert!(
                err.to_string().contains("unknown wire frame tag"),
                "got: {err:#}"
            );
        });
    }

    #[test]
    fn legacy_hello_and_welcome_default_protocol_version() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let legacy_hello = br#"{"Hello":{"secret":"s","title":"t"}}"#;
            let legacy_welcome =
                br#"{"Welcome":{"ok":true,"mode":"rw","title":"t","reason":null}}"#;

            let mut wire = Vec::new();
            wire.extend_from_slice(&((1 + legacy_hello.len()) as u32).to_le_bytes());
            wire.push(FRAME_TAG_JSON);
            wire.extend_from_slice(legacy_hello);
            wire.extend_from_slice(&((1 + legacy_welcome.len()) as u32).to_le_bytes());
            wire.push(FRAME_TAG_JSON);
            wire.extend_from_slice(legacy_welcome);

            let mut cursor = std::io::Cursor::new(wire);
            match read_frame(&mut cursor).await.unwrap().unwrap() {
                WireMsg::Hello {
                    protocol_version,
                    secret,
                    title,
                    nickname,
                    github_username,
                } => {
                    assert_eq!(protocol_version, PROTOCOL_VERSION);
                    assert_eq!(secret, "s");
                    assert_eq!(title, "t");
                    assert_eq!(nickname, "");
                    assert_eq!(github_username, None);
                }
                other => panic!("expected Hello, got {other:?}"),
            }

            match read_frame(&mut cursor).await.unwrap().unwrap() {
                WireMsg::Welcome {
                    protocol_version,
                    ok,
                    mode,
                    title,
                    reason,
                } => {
                    assert_eq!(protocol_version, PROTOCOL_VERSION);
                    assert!(ok);
                    assert_eq!(mode, ShareMode::Rw);
                    assert_eq!(title, "t");
                    assert_eq!(reason, None);
                }
                other => panic!("expected Welcome, got {other:?}"),
            }
        });
    }

    #[test]
    fn parse_join_uri_variants() {
        assert_eq!(
            parse_join_uri("rustmius://join#ticket=XYZ&title=demo&mode=rw"),
            Some("XYZ".to_string())
        );
        assert_eq!(
            parse_join_uri("https://rustmius.cleboost.com/share/#t=ABC123&mode=ro"),
            Some("ABC123".to_string())
        );
        assert_eq!(
            parse_join_uri("https://rustmius.cleboost.com/share/#ticket=TICKET_1"),
            Some("TICKET_1".to_string())
        );
        assert_eq!(
            parse_join_uri("rustmius://join#flag&ticket=AFTER_FLAG&mode=ro"),
            Some("AFTER_FLAG".to_string())
        );
        assert_eq!(
            parse_join_uri("RUSTMIUS://JOIN#ticket=MixedCase123"),
            Some("MixedCase123".to_string())
        );
        assert_eq!(
            parse_join_uri("HTTPS://RUSTMIUS.CLEBOOST.COM/SHARE/#ticket=WebCase"),
            Some("WebCase".to_string())
        );
        assert_eq!(
            parse_join_uri("https://evil.example/share/#ticket=XYZ"),
            None
        );
        assert_eq!(
            parse_join_uri("http://rustmius.cleboost.com/share/#ticket=XYZ"),
            None
        );
        assert_eq!(
            parse_join_uri("https://rustmius.cleboost.com/share.evil/#ticket=XYZ"),
            None
        );
        assert_eq!(parse_join_uri("https://rustmius.cleboost.com/share/"), None);
        assert_eq!(parse_join_uri("rustmius://join#title=only"), None);
    }

    #[test]
    fn ring_buffer_caps_at_limit() {
        let mut buf = Vec::new();
        let chunk = vec![b'a'; RING_BUFFER_MAX_BYTES + 128];
        push_ring(&mut buf, &chunk);
        push_ring(&mut buf, b"TAIL");
        assert_eq!(buf.len(), RING_BUFFER_MAX_BYTES);
        assert!(buf.ends_with(b"TAIL"));
    }

    #[test]
    fn ring_buffer_preserves_utf8_boundaries() {
        // 2-byte 'é' boundary
        let mut buf = Vec::new();
        let pattern_2 = "é".repeat(40); // 80 bytes
        push_ring_capped(&mut buf, pattern_2.as_bytes(), 11);
        let s = std::str::from_utf8(&buf).expect("valid UTF-8 after 2-byte trim");
        assert_eq!(s, "ééééé");
        assert!(buf.len() <= 11);

        // 4-byte '🦀' boundary across several caps
        for cap in 1..=20 {
            let mut b = Vec::new();
            let pattern_4 = "🦀é🦀".repeat(5);
            push_ring_capped(&mut b, pattern_4.as_bytes(), cap);
            std::str::from_utf8(&b).expect("valid UTF-8 after 4-byte trim");
            assert!(b.len() <= cap);
        }

        // ANSI CSI sequence should not be split at the start
        let mut ansi_buf = Vec::new();
        push_ring_capped(&mut ansi_buf, b"abcdef\x1b[32mhello", 8);
        assert_eq!(&ansi_buf, b"hello");

        // Cut landing right on '[' after ESC
        let mut esc_buf = Vec::new();
        push_ring_capped(&mut esc_buf, b"abcdef\x1b[31mworld", 9);
        assert_eq!(&esc_buf, b"world");

        // Cut landing directly on ESC preserves the complete sequence
        let mut full_esc_buf = Vec::new();
        push_ring_capped(&mut full_esc_buf, b"abcdef\x1b[32mhello", 10);
        assert_eq!(&full_esc_buf, b"\x1b[32mhello");
    }

    #[test]
    fn host_impersonation_and_anonymous_guest_numbering() {
        let make_peer = |nickname: &str, github: Option<&str>| PeerInfo {
            id: Uuid::new_v4(),
            nickname: nickname.to_string(),
            github_username: github.map(str::to_string),
            mode: ShareMode::Ro,
        };

        let host_nick = "Alice";
        let host_gh = Some("octocat".to_string());

        // Host impersonation by nickname (case-insensitive)
        assert!(matches_host_identity("alice", &None, host_nick, &host_gh));
        assert!(matches_host_identity("ALICE", &None, host_nick, &host_gh));
        // Host impersonation by GitHub username (case-insensitive)
        assert!(matches_host_identity(
            "Bob",
            &Some("OctoCat".to_string()),
            host_nick,
            &host_gh
        ));
        // Distinct guest is allowed
        assert!(!matches_host_identity(
            "Bob",
            &Some("bobgh".to_string()),
            host_nick,
            &host_gh
        ));
        // Empty host nickname does not falsely match
        assert!(!matches_host_identity("Guest", &None, "", &None));

        // Anonymous guest auto-numbering: "Guest", "Guest 2", "Guest 3"
        let mut peers = Vec::new();
        let g1 = resolve_guest_nickname("", host_nick, &peers);
        assert_eq!(g1, "Guest");
        peers.push(make_peer(&g1, None));

        let g2 = resolve_guest_nickname("   ", host_nick, &peers);
        assert_eq!(g2, "Guest 2");
        peers.push(make_peer(&g2, None));

        let g3 = resolve_guest_nickname("", host_nick, &peers);
        assert_eq!(g3, "Guest 3");
        peers.push(make_peer(&g3, None));

        // If host is named "Guest", first anonymous guest skips to "Guest 2"
        assert_eq!(resolve_guest_nickname("", "Guest", &[]), "Guest 2");

        // Named guest preserves trimmed nickname
        assert_eq!(resolve_guest_nickname("  Bob  ", host_nick, &peers), "Bob");

        // Peer collision check (case-insensitive nick and GitHub)
        peers.push(make_peer("Charlie", Some("charliegh")));
        assert!(peer_collision("charlie", &None, &peers));
        assert!(peer_collision(
            "Other",
            &Some("CHARLIEGH".to_string()),
            &peers
        ));
        assert!(!peer_collision("Dave", &Some("davegh".to_string()), &peers));
    }

    #[test]
    fn constant_time_eq_handles_matches_mismatches_and_lengths() {
        assert!(constant_time_eq("", ""));
        assert!(constant_time_eq("secret123", "secret123"));
        assert!(!constant_time_eq("secret123", "secret124"));
        assert!(!constant_time_eq("secret123", "secret12"));
        assert!(!constant_time_eq("secret12", "secret123"));
        assert!(!constant_time_eq("", "a"));
        assert!(!constant_time_eq("a", ""));
    }

    #[test]
    fn sanitize_nickname_trims_strips_controls_caps_and_defaults() {
        assert_eq!(sanitize_nickname("  Alice  "), "Alice");
        assert_eq!(sanitize_nickname("\x07\x1b[31mAlice\n\t\r"), "[31mAlice");
        assert_eq!(sanitize_nickname(""), "Guest");
        assert_eq!(sanitize_nickname("   \t\n\x00  "), "Guest");
        let long = "a".repeat(80);
        assert_eq!(sanitize_nickname(&long).len(), 64);
        assert_eq!(
            sanitize_nickname(&format!("{} b", "a".repeat(63))),
            "a".repeat(63)
        );
    }

    #[test]
    fn sanitize_github_username_validates_and_normalizes() {
        assert_eq!(sanitize_github_username("octocat"), Some("octocat".into()));
        assert_eq!(
            sanitize_github_username("  @Cleboost-123  "),
            Some("Cleboost-123".into())
        );
        assert_eq!(sanitize_github_username("a"), Some("a".into()));
        assert_eq!(sanitize_github_username("a-b-c"), Some("a-b-c".into()));
        let max = "a".repeat(39);
        assert_eq!(sanitize_github_username(&max), Some(max));

        assert_eq!(sanitize_github_username(""), None);
        assert_eq!(sanitize_github_username("   "), None);
        assert_eq!(sanitize_github_username("@"), None);
        assert_eq!(sanitize_github_username("-octocat"), None);
        assert_eq!(sanitize_github_username("octocat-"), None);
        assert_eq!(sanitize_github_username("octo--cat"), None);
        assert_eq!(sanitize_github_username("octo cat"), None);
        assert_eq!(sanitize_github_username("octo/cat"), None);
        assert_eq!(sanitize_github_username("octo.cat"), None);
        assert_eq!(sanitize_github_username("octo?x=1"), None);
        assert_eq!(sanitize_github_username("octo_cat"), None);
        assert_eq!(sanitize_github_username(&"a".repeat(40)), None);
        assert_eq!(sanitize_github_username(" @ octocat"), None);

        assert_eq!(
            github_avatar_url("  @octocat "),
            "https://github.com/octocat.png?size=64"
        );
        assert_eq!(github_avatar_url("bad/user?x=1"), "");
    }

    #[test]
    fn set_default_mode_updates_share_url_and_preserves_peer_modes() {
        let secret_key = iroh::SecretKey::from_bytes(&[7u8; 32]);
        let mut ticket = ShareTicket {
            addr: EndpointAddr::from(secret_key.public()),
            secret: "test-secret".into(),
            title: "prod-shell".into(),
            mode: ShareMode::Rw,
        };
        let mut share_url = ticket.to_share_url().unwrap();
        let default_mode = Mutex::new(ShareMode::Rw);
        let peer_ro_id = Uuid::new_v4();
        let peer_rw_id = Uuid::new_v4();
        let peers = [
            PeerInfo {
                id: peer_ro_id,
                nickname: "Alice".into(),
                github_username: None,
                mode: ShareMode::Ro,
            },
            PeerInfo {
                id: peer_rw_id,
                nickname: "Bob".into(),
                github_username: None,
                mode: ShareMode::Rw,
            },
        ];

        assert!(share_url.ends_with("&mode=rw"));
        let decoded_rw = ShareTicket::decode(&parse_join_uri(&share_url).unwrap()).unwrap();
        assert_eq!(decoded_rw.mode, ShareMode::Rw);

        apply_default_mode(&mut ticket, &default_mode, &mut share_url, ShareMode::Ro);

        assert_eq!(
            *default_mode.lock().unwrap_or_else(|e| e.into_inner()),
            ShareMode::Ro
        );
        assert!(share_url.ends_with("&mode=ro"));
        let decoded_ro = ShareTicket::decode(&parse_join_uri(&share_url).unwrap()).unwrap();
        assert_eq!(decoded_ro.mode, ShareMode::Ro);
        assert_eq!(decoded_ro.secret, "test-secret");
        assert_eq!(decoded_ro.title, "prod-shell");

        // Existing peers keep their individual modes unchanged.
        assert_eq!(
            peers.iter().find(|p| p.id == peer_ro_id).unwrap().mode,
            ShareMode::Ro
        );
        assert_eq!(
            peers.iter().find(|p| p.id == peer_rw_id).unwrap().mode,
            ShareMode::Rw
        );
    }

    #[test]
    fn kick_peer_triggers_only_targeted_peer() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let kick_txs: KickMap = Arc::new(Mutex::new(HashMap::new()));
            let p1 = Uuid::new_v4();
            let p2 = Uuid::new_v4();
            let (tx1, mut rx1) = oneshot::channel();
            let (tx2, mut rx2) = oneshot::channel();
            {
                let mut map = kick_txs.lock().unwrap();
                map.insert(p1, tx1);
                map.insert(p2, tx2);
            }

            assert!(trigger_kick(&kick_txs, p1));
            assert!(rx1.try_recv().is_ok());
            assert!(matches!(
                rx2.try_recv(),
                Err(oneshot::error::TryRecvError::Empty)
            ));
            assert!(!kick_txs.lock().unwrap().contains_key(&p1));
            assert!(kick_txs.lock().unwrap().contains_key(&p2));

            // Kicking an already-removed or unknown peer is a safe no-op.
            assert!(!trigger_kick(&kick_txs, p1));
            assert!(!trigger_kick(&kick_txs, Uuid::new_v4()));
            assert!(matches!(
                rx2.try_recv(),
                Err(oneshot::error::TryRecvError::Empty)
            ));
        });
    }

    #[test]
    fn validate_and_clamp_resize_bounds() {
        // Valid exact bounds and typical size
        assert_eq!(
            validate_resize(MIN_TERM_COLS, MIN_TERM_ROWS),
            Some((MIN_TERM_COLS, MIN_TERM_ROWS))
        );
        assert_eq!(
            validate_resize(MAX_TERM_COLS, MAX_TERM_ROWS),
            Some((MAX_TERM_COLS, MAX_TERM_ROWS))
        );
        assert_eq!(validate_resize(80, 24), Some((80, 24)));

        // Zero
        assert_eq!(validate_resize(0, 24), None);
        assert_eq!(validate_resize(80, 0), None);
        assert_eq!(validate_resize(0, 0), None);

        // Below min
        assert_eq!(validate_resize(MIN_TERM_COLS - 1, 24), None);
        assert_eq!(validate_resize(80, MIN_TERM_ROWS - 1), None);

        // Above max
        assert_eq!(validate_resize(MAX_TERM_COLS + 1, 24), None);
        assert_eq!(validate_resize(80, MAX_TERM_ROWS + 1), None);

        // u32::MAX
        assert_eq!(validate_resize(u32::MAX, 24), None);
        assert_eq!(validate_resize(80, u32::MAX), None);
        assert_eq!(validate_resize(u32::MAX, u32::MAX), None);

        // clamp_resize
        assert_eq!(clamp_resize(0, 0), (MIN_TERM_COLS, MIN_TERM_ROWS));
        assert_eq!(
            clamp_resize(u32::MAX, u32::MAX),
            (MAX_TERM_COLS, MAX_TERM_ROWS)
        );
        assert_eq!(clamp_resize(120, 40), (120, 40));
    }

    #[tokio::test]
    async fn peer_tasks_abort_and_clear_all_tracked_handles() {
        let peer_tasks: PeerTaskMap = Arc::new(Mutex::new(HashMap::new()));
        let t1 = tokio::spawn(std::future::pending::<()>());
        let t2 = tokio::spawn(std::future::pending::<()>());
        let id1 = Uuid::new_v4();
        let id2 = Uuid::new_v4();
        {
            let mut map = peer_tasks.lock().unwrap();
            map.insert(id1, t1.abort_handle());
            map.insert(id2, t2.abort_handle());
        }

        assert_eq!(abort_peer_tasks(&peer_tasks), 2);
        assert!(peer_tasks.lock().unwrap().is_empty());
        assert!(t1.await.unwrap_err().is_cancelled());
        assert!(t2.await.unwrap_err().is_cancelled());
    }

    #[tokio::test]
    async fn abort_on_drop_aborts_child_task() {
        let child = tokio::spawn(std::future::pending::<()>());
        let guard = AbortOnDrop::new(child.abort_handle());
        drop(guard);
        assert!(child.await.unwrap_err().is_cancelled());
    }

    #[tokio::test]
    async fn peer_guard_drop_removes_task_handle_and_peer_state() {
        let peer_tasks: PeerTaskMap = Arc::new(Mutex::new(HashMap::new()));
        let task = tokio::spawn(std::future::pending::<()>());
        let task_id = Uuid::new_v4();
        let peer_id = Uuid::new_v4();
        peer_tasks
            .lock()
            .unwrap()
            .insert(task_id, task.abort_handle());
        let peers = Arc::new(AtomicUsize::new(1));
        let peer_list = Arc::new(Mutex::new(vec![PeerInfo {
            id: peer_id,
            nickname: "Alice".into(),
            github_username: None,
            mode: ShareMode::Rw,
        }]));
        let peer_mode_txs = Arc::new(Mutex::new(HashMap::new()));
        let (mode_tx, _mode_rx) = mpsc::unbounded_channel();
        peer_mode_txs.lock().unwrap().insert(peer_id, mode_tx);
        let kick_txs: KickMap = Arc::new(Mutex::new(HashMap::new()));
        let (kick_tx, _kick_rx) = oneshot::channel();
        kick_txs.lock().unwrap().insert(peer_id, kick_tx);
        let (room_tx, _room_rx) = broadcast::channel(4);

        let guard = PeerGuard {
            id: peer_id,
            task_id,
            peer_tasks: peer_tasks.clone(),
            peers: peers.clone(),
            peer_list: peer_list.clone(),
            peer_mode_txs: peer_mode_txs.clone(),
            kick_txs: kick_txs.clone(),
            room_tx,
            host_nickname: "Host".into(),
            host_github: None,
            ctx: egui::Context::default(),
        };
        drop(guard);

        assert!(!peer_tasks.lock().unwrap().contains_key(&task_id));
        assert_eq!(peers.load(Ordering::Relaxed), 0);
        assert!(peer_list.lock().unwrap().is_empty());
        assert!(!peer_mode_txs.lock().unwrap().contains_key(&peer_id));
        assert!(!kick_txs.lock().unwrap().contains_key(&peer_id));
        task.abort();
    }

    #[tokio::test]
    async fn guest_loop_exits_on_host_close_and_emits_closed() {
        let (guest_io, mut host_io) = tokio::io::duplex(4096);
        let (guest_recv, guest_send) = tokio::io::split(guest_io);
        let (_cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
        let (evt_tx, mut evt_rx) = mpsc::channel(16);
        let room_state = Arc::new(Mutex::new(None));
        let ctx = egui::Context::default();

        write_frame(&mut host_io, &WireMsg::Data(b"hello".to_vec()))
            .await
            .unwrap();
        write_frame(&mut host_io, &WireMsg::Close).await.unwrap();

        tokio::time::timeout(
            Duration::from_secs(2),
            run_guest_loop(
                guest_recv,
                guest_send,
                &mut cmd_rx,
                &evt_tx,
                &room_state,
                ShareMode::Rw,
                &ctx,
            ),
        )
        .await
        .expect("guest loop must exit immediately on WireMsg::Close");

        match evt_rx.recv().await {
            Some(SshEvent::Output(bytes)) => assert_eq!(bytes, b"hello"),
            other => panic!("expected Output, got {other:?}"),
        }
        assert!(matches!(evt_rx.recv().await, Some(SshEvent::Closed)));
    }

    #[tokio::test]
    async fn guest_loop_exits_on_eof_and_emits_closed() {
        let (guest_io, host_io) = tokio::io::duplex(1024);
        let (guest_recv, guest_send) = tokio::io::split(guest_io);
        let (_cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
        let (evt_tx, mut evt_rx) = mpsc::channel(16);
        let room_state = Arc::new(Mutex::new(None));
        let ctx = egui::Context::default();
        drop(host_io);

        tokio::time::timeout(
            Duration::from_secs(2),
            run_guest_loop(
                guest_recv,
                guest_send,
                &mut cmd_rx,
                &evt_tx,
                &room_state,
                ShareMode::Ro,
                &ctx,
            ),
        )
        .await
        .expect("guest loop must exit immediately on EOF");

        assert!(matches!(evt_rx.recv().await, Some(SshEvent::Closed)));
    }

    #[tokio::test]
    async fn guest_loop_exits_on_close_cmd_and_drop_sending_wire_close() {
        for send_explicit_close in [true, false] {
            let (guest_io, mut host_io) = tokio::io::duplex(1024);
            let (guest_recv, guest_send) = tokio::io::split(guest_io);
            let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
            let (evt_tx, _evt_rx) = mpsc::channel(16);
            let room_state = Arc::new(Mutex::new(None));
            let ctx = egui::Context::default();

            if send_explicit_close {
                cmd_tx.send(SshCommand::Close).unwrap();
            } else {
                drop(cmd_tx);
            }

            tokio::time::timeout(
                Duration::from_secs(2),
                run_guest_loop(
                    guest_recv,
                    guest_send,
                    &mut cmd_rx,
                    &evt_tx,
                    &room_state,
                    ShareMode::Ro,
                    &ctx,
                ),
            )
            .await
            .expect("guest loop must exit on Close/drop");

            let msg = read_frame(&mut host_io).await.unwrap();
            assert_eq!(msg, Some(WireMsg::Close));
        }
    }

    #[tokio::test]
    async fn frame_reader_is_cancel_safe_across_partial_reads() {
        let (mut reader_io, mut writer_io) = tokio::io::duplex(1024);
        let msg = WireMsg::Data(b"chunked-terminal-output".to_vec());
        let mut wire = Vec::new();
        write_frame(&mut wire, &msg).await.unwrap();

        let (tick_tx, mut tick_rx) = mpsc::unbounded_channel::<()>();
        let writer = tokio::spawn(async move {
            for b in wire {
                writer_io.write_all(&[b]).await.unwrap();
                writer_io.flush().await.unwrap();
                let _ = tick_tx.send(());
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        });

        let mut reader = FrameReader::new();
        let mut ticks = 0usize;
        let decoded = loop {
            tokio::select! {
                _ = tick_rx.recv() => {
                    ticks += 1;
                }
                res = reader.read_frame(&mut reader_io) => {
                    break res.unwrap().unwrap();
                }
            }
        };
        writer.await.unwrap();
        assert_eq!(decoded, msg);
        assert!(ticks > 0);
    }

    #[tokio::test]
    async fn wait_close_cmd_ignores_data_and_exits_on_close_or_drop() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        tx.send(SshCommand::Data(b"abc".to_vec())).unwrap();
        tx.send(SshCommand::Resize { cols: 80, rows: 24 }).unwrap();
        tx.send(SshCommand::Close).unwrap();
        tokio::time::timeout(Duration::from_secs(1), wait_close_cmd(&mut rx))
            .await
            .expect("must exit on Close");

        let (tx2, mut rx2) = mpsc::unbounded_channel();
        tx2.send(SshCommand::Data(b"xyz".to_vec())).unwrap();
        drop(tx2);
        tokio::time::timeout(Duration::from_secs(1), wait_close_cmd(&mut rx2))
            .await
            .expect("must exit on drop");
    }
}
