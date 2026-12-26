#[cfg(any(unix, windows, test))]
use std::io::{BufRead, Read};
use std::sync::mpsc::Sender;

#[cfg(any(unix, windows, test))]
const MAX_IPC_LINE_BYTES: usize = 65536;

/// Reads a single newline-delimited UTF-8 line capped at `max_bytes`.
#[cfg(any(unix, windows, test))]
fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    max_bytes: usize,
) -> std::io::Result<Option<String>> {
    let mut buf = Vec::new();
    let limit = (max_bytes as u64).saturating_add(1);
    let n = reader.by_ref().take(limit).read_until(b'\n', &mut buf)?;
    if n == 0 {
        return Ok(None);
    }
    if buf.len() > max_bytes || (n as u64 == limit && buf.last() != Some(&b'\n')) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "IPC line exceeds maximum length",
        ));
    }
    let line = String::from_utf8(buf).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "IPC line is not valid UTF-8",
        )
    })?;
    Ok(Some(line))
}

#[cfg(any(windows, test))]
fn verify_token_line<'a>(line: &'a str, expected_token: &str) -> Option<&'a str> {
    let trimmed = line.trim();
    let (token, uri) = trimmed.split_once(' ')?;
    let a = token.as_bytes();
    let b = expected_token.as_bytes();
    if a.len() != b.len() {
        return None;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    if diff != 0 {
        return None;
    }
    let uri = uri.trim();
    if uri.is_empty() {
        return None;
    }
    Some(uri)
}

#[cfg(unix)]
mod imp {
    use super::*;
    use std::io::{BufReader, Write};
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    fn current_uid() -> Option<u32> {
        #[cfg(target_os = "linux")]
        if let Ok(meta) = std::fs::metadata("/proc/self") {
            return Some(meta.uid());
        }
        if let Ok(val) = std::env::var("UID")
            && let Ok(uid) = val.trim().parse::<u32>()
        {
            return Some(uid);
        }
        let output = std::process::Command::new("id").arg("-u").output().ok()?;
        if !output.status.success() {
            return None;
        }
        std::str::from_utf8(&output.stdout)
            .ok()?
            .trim()
            .parse::<u32>()
            .ok()
    }

    fn verify_private_dir(dir: &Path, expected_uid: Option<u32>) -> bool {
        let Ok(meta) = std::fs::symlink_metadata(dir) else {
            return false;
        };
        if !meta.file_type().is_dir() {
            tracing::warn!("IPC directory {dir:?} is not a real directory");
            return false;
        }
        if let Some(uid) = expected_uid
            && meta.uid() != uid
        {
            tracing::warn!(
                "IPC directory {dir:?} is owned by uid {} instead of {uid}",
                meta.uid()
            );
            return false;
        }
        if meta.permissions().mode() & 0o077 != 0 {
            tracing::warn!(
                "IPC directory {dir:?} has overly permissive mode {:o}",
                meta.permissions().mode() & 0o777
            );
            return false;
        }
        true
    }

    fn ensure_private_dir(dir: &Path, expected_uid: Option<u32>) -> bool {
        if let Ok(meta) = std::fs::symlink_metadata(dir) {
            if !meta.file_type().is_dir() {
                tracing::warn!("IPC directory {dir:?} is not a real directory");
                return false;
            }
            if let Some(uid) = expected_uid
                && meta.uid() != uid
            {
                tracing::warn!(
                    "IPC directory {dir:?} is owned by uid {} instead of {uid}",
                    meta.uid()
                );
                return false;
            }
            if meta.permissions().mode() & 0o077 != 0
                && let Err(e) =
                    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            {
                tracing::warn!("failed to restrict permissions on IPC directory {dir:?}: {e}");
                return false;
            }
            return true;
        }
        if let Some(parent) = dir.parent()
            && !parent.as_os_str().is_empty()
            && let Err(e) = std::fs::create_dir_all(parent)
        {
            tracing::warn!("failed to create parent directory {parent:?}: {e}");
            return false;
        }
        if let Err(e) = std::fs::DirBuilder::new().mode(0o700).create(dir) {
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                tracing::warn!("failed to create IPC directory {dir:?}: {e}");
                return false;
            }
        } else {
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        }
        verify_private_dir(dir, expected_uid)
    }

    fn fallback_user_label(uid: Option<u32>) -> String {
        if let Some(uid) = uid {
            return uid.to_string();
        }
        std::env::var("USER")
            .ok()
            .map(|u| {
                u.chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                    .collect::<String>()
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "unknown".to_string())
    }

    fn resolve_socket_path(create_dir: bool) -> Option<PathBuf> {
        if let Some(xdg) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(xdg).join("rustmius-ipc.sock"));
        }
        let uid = current_uid();
        let label = fallback_user_label(uid);
        let dir = std::env::temp_dir().join(format!("rustmius-{label}"));
        let ok = if create_dir {
            ensure_private_dir(&dir, uid)
        } else {
            verify_private_dir(&dir, uid)
        };
        if !ok {
            return None;
        }
        // Short name: macOS caps socket paths at 103 bytes and its temp dir already takes about 50.
        Some(dir.join("ipc.sock"))
    }

    pub fn socket_path() -> Option<PathBuf> {
        resolve_socket_path(false)
    }

    fn handle_stream(
        stream: UnixStream,
        tx: &Sender<String>,
        on_uri: &(impl Fn() + Send + 'static),
    ) -> bool {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let mut reader = BufReader::new(stream);
        loop {
            match read_bounded_line(&mut reader, MAX_IPC_LINE_BYTES) {
                Ok(Some(line)) => {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        if tx.send(trimmed.to_owned()).is_err() {
                            return false;
                        }
                        on_uri();
                    }
                }
                Ok(None) => return true,
                Err(e) => {
                    if e.kind() == std::io::ErrorKind::InvalidData {
                        tracing::warn!("rejected malformed or oversized IPC message: {e}");
                    }
                    return true;
                }
            }
        }
    }

    pub(super) fn start_listener_at(
        path: PathBuf,
        tx: Sender<String>,
        on_uri: impl Fn() + Send + 'static,
    ) -> bool {
        if UnixStream::connect(&path).is_ok() {
            tracing::warn!(
                "another Rustmius instance is already listening on {path:?}; skipping IPC bind"
            );
            return false;
        }
        if let Err(e) = std::fs::remove_file(&path)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!("failed to remove stale IPC socket {path:?}: {e}");
        }
        let listener = match UnixListener::bind(&path) {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!("failed to bind IPC socket {path:?}: {e}");
                return false;
            }
        };
        if let Err(e) = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)) {
            tracing::warn!("failed to set 0o600 permissions on IPC socket {path:?}: {e}");
        }
        std::thread::spawn(move || {
            for incoming in listener.incoming() {
                let Ok(stream) = incoming else {
                    continue;
                };
                if !handle_stream(stream, &tx, &on_uri) {
                    return;
                }
            }
        });
        true
    }

    pub fn try_forward_uri(uri: &str) -> bool {
        let Some(path) = socket_path() else {
            return false;
        };
        let Ok(mut stream) = UnixStream::connect(&path) else {
            return false;
        };
        let line = format!("{uri}\n");
        stream.write_all(line.as_bytes()).is_ok()
    }

    pub fn start_listener(tx: Sender<String>, on_uri: impl Fn() + Send + 'static) {
        let Some(path) = resolve_socket_path(true) else {
            tracing::warn!("unable to resolve secure IPC socket path");
            return;
        };
        let _ = start_listener_at(path, tx, on_uri);
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use directories::ProjectDirs;
    use serde::{Deserialize, Serialize};
    use std::io::{BufReader, Write};
    use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
    use std::path::{Path, PathBuf};
    use std::time::Duration;
    use uuid::Uuid;

    #[derive(Serialize, Deserialize)]
    struct IpcEndpoint {
        port: u16,
        token: String,
    }

    fn ipc_file_path() -> Option<PathBuf> {
        let dirs = ProjectDirs::from("com", "cleboost", "rustmius")?;
        Some(dirs.data_dir().join("ipc.json"))
    }

    fn read_endpoint(path: &Path) -> Option<IpcEndpoint> {
        let bytes = std::fs::read(path).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    fn loopback_addr(port: u16) -> SocketAddr {
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port)
    }

    pub fn try_forward_uri(uri: &str) -> bool {
        let Some(path) = ipc_file_path() else {
            return false;
        };
        let Some(ep) = read_endpoint(&path) else {
            return false;
        };
        let Ok(mut stream) =
            TcpStream::connect_timeout(&loopback_addr(ep.port), Duration::from_millis(500))
        else {
            return false;
        };
        let line = format!("{} {uri}\n", ep.token);
        stream.write_all(line.as_bytes()).is_ok() && stream.flush().is_ok()
    }

    pub fn start_listener(tx: Sender<String>, on_uri: impl Fn() + Send + 'static) {
        let Some(path) = ipc_file_path() else {
            tracing::warn!("failed to determine Windows IPC endpoint path");
            return;
        };
        if let Some(existing) = read_endpoint(&path)
            && TcpStream::connect_timeout(&loopback_addr(existing.port), Duration::from_millis(200))
                .is_ok()
        {
            tracing::warn!(
                "another Rustmius instance is already listening on 127.0.0.1:{}; skipping IPC bind",
                existing.port
            );
            return;
        }
        let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!("failed to bind loopback IPC listener: {e}");
                return;
            }
        };
        let port = match listener.local_addr() {
            Ok(addr) => addr.port(),
            Err(e) => {
                tracing::warn!("failed to read loopback IPC port: {e}");
                return;
            }
        };
        let token = Uuid::new_v4().to_string();
        if let Some(parent) = path.parent()
            && let Err(e) = std::fs::create_dir_all(parent)
        {
            tracing::warn!("failed to create IPC data directory {parent:?}: {e}");
            return;
        }
        let ep = IpcEndpoint {
            port,
            token: token.clone(),
        };
        let json = match serde_json::to_vec(&ep) {
            Ok(j) => j,
            Err(e) => {
                tracing::warn!("failed to serialize IPC endpoint: {e}");
                return;
            }
        };
        if let Err(e) = std::fs::write(&path, json) {
            tracing::warn!("failed to write IPC endpoint file {path:?}: {e}");
            return;
        }

        std::thread::spawn(move || {
            for incoming in listener.incoming() {
                let Ok(stream) = incoming else {
                    continue;
                };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut reader = BufReader::new(stream);
                loop {
                    match read_bounded_line(&mut reader, MAX_IPC_LINE_BYTES) {
                        Ok(Some(line)) => {
                            let Some(uri) = verify_token_line(&line, &token) else {
                                tracing::warn!("rejected IPC message with invalid auth token");
                                break;
                            };
                            if tx.send(uri.to_owned()).is_err() {
                                if read_endpoint(&path).is_some_and(|e| e.token == token) {
                                    let _ = std::fs::remove_file(&path);
                                }
                                return;
                            }
                            on_uri();
                        }
                        Ok(None) => break,
                        Err(e) => {
                            if e.kind() == std::io::ErrorKind::InvalidData {
                                tracing::warn!("rejected malformed or oversized IPC message: {e}");
                            }
                            break;
                        }
                    }
                }
            }
        });
    }
}

#[cfg(not(any(unix, windows)))]
mod imp {
    use super::*;

    pub fn try_forward_uri(_uri: &str) -> bool {
        false
    }

    pub fn start_listener(_tx: Sender<String>, _on_uri: impl Fn() + Send + 'static) {}
}

pub use imp::{start_listener, try_forward_uri};

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn read_bounded_line_enforces_limit() {
        let mut ok_reader = Cursor::new(b"rustmius://join#ticket=ABC\n".to_vec());
        assert_eq!(
            read_bounded_line(&mut ok_reader, MAX_IPC_LINE_BYTES).unwrap(),
            Some("rustmius://join#ticket=ABC\n".to_string())
        );

        let mut eof_reader = Cursor::new(b"no-newline".to_vec());
        assert_eq!(
            read_bounded_line(&mut eof_reader, 16).unwrap(),
            Some("no-newline".to_string())
        );

        let mut exact = vec![b'a'; MAX_IPC_LINE_BYTES - 1];
        exact.push(b'\n');
        let mut exact_reader = Cursor::new(exact);
        assert_eq!(
            read_bounded_line(&mut exact_reader, MAX_IPC_LINE_BYTES)
                .unwrap()
                .unwrap()
                .len(),
            MAX_IPC_LINE_BYTES
        );

        let mut too_long = vec![b'a'; MAX_IPC_LINE_BYTES + 1];
        too_long.push(b'\n');
        let mut too_long_reader = Cursor::new(too_long);
        assert_eq!(
            read_bounded_line(&mut too_long_reader, MAX_IPC_LINE_BYTES)
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::InvalidData
        );

        let no_nl_long = vec![b'x'; MAX_IPC_LINE_BYTES + 10];
        let mut no_nl_reader = Cursor::new(no_nl_long);
        assert_eq!(
            read_bounded_line(&mut no_nl_reader, MAX_IPC_LINE_BYTES)
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn verify_token_line_validates_token() {
        assert_eq!(
            verify_token_line("secret-123 rustmius://join#ticket=OK\n", "secret-123"),
            Some("rustmius://join#ticket=OK")
        );
        assert_eq!(
            verify_token_line("wrong-tok! rustmius://join#ticket=OK\n", "secret-123"),
            None
        );
        assert_eq!(
            verify_token_line("short rustmius://join#ticket=OK\n", "secret-123"),
            None
        );
        assert_eq!(verify_token_line("secret-123   \n", "secret-123"), None);
        assert_eq!(verify_token_line("secret-123\n", "secret-123"), None);
    }

    #[cfg(unix)]
    #[test]
    fn unix_listener_preserves_live_socket_and_caps_lines() {
        use std::io::Write;
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::net::{UnixListener, UnixStream};
        use std::time::Duration;

        let dir = std::env::temp_dir().join(format!("ipc-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let sock_path = dir.join("test.sock");

        // Live socket must NOT be unlinked by start_listener_at.
        let existing = UnixListener::bind(&sock_path).unwrap();
        let (tx1, _rx1) = std::sync::mpsc::channel();
        assert!(!imp::start_listener_at(sock_path.clone(), tx1, || {}));
        assert!(UnixStream::connect(&sock_path).is_ok());
        drop(existing);

        // Stale socket is replaced, secured with 0o600, oversized lines rejected, valid forwarded.
        let (tx2, rx2) = std::sync::mpsc::channel();
        assert!(imp::start_listener_at(sock_path.clone(), tx2, || {}));
        let mode = std::fs::metadata(&sock_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        {
            let mut s = UnixStream::connect(&sock_path).unwrap();
            let oversized = format!("{}\n", "a".repeat(MAX_IPC_LINE_BYTES + 16));
            let _ = s.write_all(oversized.as_bytes());
        }
        {
            let mut s = UnixStream::connect(&sock_path).unwrap();
            s.write_all(b"rustmius://join#ticket=VALID\n").unwrap();
        }

        let received = rx2.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(received, "rustmius://join#ticket=VALID");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
