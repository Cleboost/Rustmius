//! Port forwarding over SSH: local (`-L`), remote (`-R`) and dynamic SOCKS5 (`-D`).

use crate::core::ssh::{Connection, SshEvent, connect_authenticated};
use crate::repaint::Repaint;
use crate::storage::forward::{ForwardKind, ForwardRule};
use crate::storage::jump::ConnectTarget;
use crate::storage::known_hosts::KnownHostEntry;
use anyhow::{Context, Result, bail};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;

const SOCKS_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const LIVENESS_INTERVAL: Duration = Duration::from_secs(1);

/// A running rule. Dropping it stops the forward and closes its connections.
pub struct ForwardHandle {
    /// `SshEvent::Connected` means the port is open and ready.
    pub evt_rx: mpsc::Receiver<SshEvent>,
    _stop: oneshot::Sender<()>,
}

pub fn spawn_forward(
    rt: &tokio::runtime::Handle,
    target: Result<ConnectTarget>,
    rule: ForwardRule,
    vault_known_hosts: Vec<KnownHostEntry>,
    ctx: Repaint,
) -> ForwardHandle {
    let (evt_tx, evt_rx) = mpsc::channel(16);
    let (stop, stopped) = oneshot::channel();
    rt.spawn(async move {
        if let Err(e) = run(target, rule, vault_known_hosts, stopped, &evt_tx, &ctx).await {
            let _ = evt_tx.send(SshEvent::Error(format!("{e:#}"))).await;
        }
        let _ = evt_tx.send(SshEvent::Closed).await;
        ctx.request_repaint();
    });
    ForwardHandle {
        evt_rx,
        _stop: stop,
    }
}

async fn run(
    target: Result<ConnectTarget>,
    rule: ForwardRule,
    vault_known_hosts: Vec<KnownHostEntry>,
    mut stopped: oneshot::Receiver<()>,
    evt_tx: &mpsc::Sender<SshEvent>,
    ctx: &Repaint,
) -> Result<()> {
    let target = target?;
    // Bind first: a busy port should fail before the user is asked for credentials.
    let listener = match rule.kind {
        ForwardKind::Remote => None,
        _ => Some(
            TcpListener::bind((rule.bind_host.as_str(), rule.bind_port))
                .await
                .with_context(|| {
                    format!("Cannot listen on {}:{}", rule.bind_host, rule.bind_port)
                })?,
        ),
    };
    let session = tokio::select! {
        session = connect_authenticated(&target, vault_known_hosts, evt_tx, ctx) => session?,
        _ = &mut stopped => return Ok(()),
    };
    if rule.kind == ForwardKind::Remote {
        let _ = session
            .forward_to
            .set((rule.target_host.clone(), rule.target_port));
        session
            .tcpip_forward(rule.bind_host.as_str(), u32::from(rule.bind_port))
            .await
            .with_context(|| {
                format!(
                    "The server refused to listen on {}:{}",
                    rule.bind_host, rule.bind_port
                )
            })?;
    }
    let _ = evt_tx.send(SshEvent::Connected).await;
    ctx.request_repaint();

    let result = tokio::select! {
        result = serve(&session, listener, &rule) => result,
        _ = &mut stopped => Ok(()),
    };
    let _ = session
        .disconnect(russh::Disconnect::ByApplication, "", "en")
        .await;
    result
}

async fn serve(
    session: &Connection,
    listener: Option<TcpListener>,
    rule: &ForwardRule,
) -> Result<()> {
    let mut connections = JoinSet::new();
    let mut liveness = tokio::time::interval(LIVENESS_INTERVAL);
    let accept = async || match &listener {
        Some(listener) => listener.accept().await,
        None => std::future::pending().await,
    };
    loop {
        tokio::select! {
            accepted = accept() => {
                let (mut tcp, peer) = match accepted {
                    Ok(accepted) => accepted,
                    // Usually out of file descriptors: give existing connections time to finish.
                    Err(e) => {
                        tracing::warn!("Forward accept failed: {e}");
                        tokio::time::sleep(Duration::from_millis(200)).await;
                        continue;
                    }
                };
                let opener = session.opener();
                let fixed = (rule.kind == ForwardKind::Local)
                    .then(|| (rule.target_host.clone(), rule.target_port));
                connections.spawn(async move {
                    let is_socks = fixed.is_none();
                    let (host, port) = match fixed {
                        Some(target) => target,
                        None => match tokio::time::timeout(
                            SOCKS_HANDSHAKE_TIMEOUT,
                            socks5_request(&mut tcp),
                        )
                        .await
                        {
                            Ok(Ok(target)) => target,
                            _ => return,
                        },
                    };
                    let opened = opener
                        .channel_open_direct_tcpip(
                            host,
                            u32::from(port),
                            peer.ip().to_string(),
                            u32::from(peer.port()),
                        )
                        .await;
                    if is_socks && socks5_reply(&mut tcp, opened.is_ok()).await.is_err() {
                        return;
                    }
                    if let Ok(channel) = opened {
                        let mut stream = channel.into_stream();
                        let _ = tokio::io::copy_bidirectional(&mut tcp, &mut stream).await;
                    }
                });
            }
            Some(_) = connections.join_next() => {}
            _ = liveness.tick() => {
                if session.is_closed() {
                    bail!("The SSH connection was lost");
                }
            }
        }
    }
}

/// Connects a server-initiated channel to its destination on this computer.
pub(crate) async fn dial(host: &str, port: u16) -> std::io::Result<TcpStream> {
    tokio::time::timeout(Duration::from_secs(15), TcpStream::connect((host, port)))
        .await
        .map_err(|_| std::io::ErrorKind::TimedOut)?
}

/// Reads a SOCKS5 greeting and `CONNECT` request (RFC 1928), returning the destination.
async fn socks5_request<S: AsyncRead + AsyncWrite + Unpin>(s: &mut S) -> Result<(String, u16)> {
    if s.read_u8().await? != 5 {
        bail!("Not a SOCKS5 client");
    }
    let mut methods = vec![0; usize::from(s.read_u8().await?)];
    s.read_exact(&mut methods).await?;
    if !methods.contains(&0) {
        s.write_all(&[5, 0xff]).await?;
        bail!("Client requires SOCKS authentication");
    }
    s.write_all(&[5, 0]).await?;

    let mut head = [0; 4];
    s.read_exact(&mut head).await?;
    let host = match head[3] {
        1 => {
            let mut ip = [0; 4];
            s.read_exact(&mut ip).await?;
            std::net::Ipv4Addr::from(ip).to_string()
        }
        3 => {
            let mut name = vec![0; usize::from(s.read_u8().await?)];
            s.read_exact(&mut name).await?;
            String::from_utf8(name)?
        }
        4 => {
            let mut ip = [0; 16];
            s.read_exact(&mut ip).await?;
            std::net::Ipv6Addr::from(ip).to_string()
        }
        _ => {
            s.write_all(&[5, 8, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
            bail!("Unsupported SOCKS address type");
        }
    };
    let port = s.read_u16().await?;
    if head[0] != 5 || head[1] != 1 {
        s.write_all(&[5, 7, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
        bail!("Only SOCKS5 CONNECT is supported");
    }
    Ok((host, port))
}

async fn socks5_reply<S: AsyncWrite + Unpin>(s: &mut S, connected: bool) -> std::io::Result<()> {
    let code = if connected { 0 } else { 5 };
    s.write_all(&[5, code, 0, 1, 0, 0, 0, 0, 0, 0]).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::ssh::{HostKeyDecision, test_server};
    use crate::storage::jump::Hop;
    use uuid::Uuid;

    async fn echo_server() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut tcp, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let (mut r, mut w) = tcp.split();
                    let _ = tokio::io::copy(&mut r, &mut w).await;
                });
            }
        });
        port
    }

    async fn free_port() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        listener.local_addr().unwrap().port()
    }

    /// Starts a rule against a test server and waits until it is ready or has failed.
    async fn start(kind: ForwardKind, bind_port: u16, target_port: u16) -> Result<ForwardHandle> {
        let (host, _) = test_server::start("server").await;
        let rule = ForwardRule {
            id: Uuid::new_v4(),
            label: String::new(),
            host_id: host.id,
            kind,
            bind_host: "127.0.0.1".into(),
            bind_port,
            target_host: "127.0.0.1".into(),
            target_port,
            updated_at: chrono::Utc::now(),
        };
        let target = ConnectTarget {
            jumps: Vec::new(),
            hop: Hop {
                host,
                keys: Vec::new(),
            },
        };
        let rt = tokio::runtime::Handle::current();
        let mut handle = spawn_forward(&rt, Ok(target), rule, Vec::new(), Default::default());
        while let Some(evt) = handle.evt_rx.recv().await {
            match evt {
                SshEvent::HostKeyVerification(_, reply) => {
                    let tx = reply.lock().unwrap().take().unwrap();
                    let _ = tx.send(HostKeyDecision::AllowOnce);
                }
                SshEvent::Connected => return Ok(handle),
                SshEvent::Error(e) => bail!(e),
                _ => {}
            }
        }
        bail!("closed")
    }

    async fn assert_echo(tcp: &mut TcpStream) {
        tcp.write_all(b"ping").await.unwrap();
        let mut buf = [0; 4];
        tcp.read_exact(&mut buf).await.unwrap();
        assert_eq!(&buf, b"ping");
    }

    async fn assert_closes(tcp: &mut TcpStream) {
        let read = tokio::time::timeout(Duration::from_secs(5), tcp.read(&mut [0; 1])).await;
        assert!(matches!(read.expect("still open"), Ok(0) | Err(_)));
    }

    #[tokio::test]
    async fn local_forward_carries_data_and_stops_when_dropped() {
        let port = free_port().await;
        let handle = start(ForwardKind::Local, port, echo_server().await)
            .await
            .unwrap();
        let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        assert_echo(&mut tcp).await;

        drop(handle);
        assert_closes(&mut tcp).await;
        assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
    }

    #[tokio::test]
    async fn remote_forward_carries_data_and_stops_when_dropped() {
        let port = free_port().await;
        let handle = start(ForwardKind::Remote, port, echo_server().await)
            .await
            .unwrap();
        let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        assert_echo(&mut tcp).await;
        drop(handle);
        assert_closes(&mut tcp).await;
    }

    #[tokio::test]
    async fn dynamic_forward_speaks_socks5() {
        let port = free_port().await;
        let echo = echo_server().await;
        let _handle = start(ForwardKind::Dynamic, port, 0).await.unwrap();
        for (dest, code) in [(echo, 0), (free_port().await, 5)] {
            let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            tcp.write_all(&[5, 1, 0]).await.unwrap();
            let mut greeting = [0; 2];
            tcp.read_exact(&mut greeting).await.unwrap();
            assert_eq!(greeting, [5, 0]);
            let mut request = vec![5, 1, 0, 3, 9];
            request.extend_from_slice(b"127.0.0.1");
            request.extend_from_slice(&dest.to_be_bytes());
            tcp.write_all(&request).await.unwrap();
            let mut reply = [0; 10];
            tcp.read_exact(&mut reply).await.unwrap();
            assert_eq!(reply[1], code);
            if code == 0 {
                assert_echo(&mut tcp).await;
            }
        }
    }

    #[tokio::test]
    async fn socks5_rejects_unsupported_requests() {
        for (input, reply) in [
            (vec![5, 1, 2], vec![5, 0xff]),
            (
                vec![5, 1, 0, 5, 2, 0, 1, 1, 2, 3, 4, 0, 80],
                vec![5, 0, 5, 7, 0, 1, 0, 0, 0, 0, 0, 0],
            ),
        ] {
            let (mut client, mut server) = tokio::io::duplex(64);
            client.write_all(&input).await.unwrap();
            assert!(socks5_request(&mut server).await.is_err());
            drop(server);
            let mut got = Vec::new();
            client.read_to_end(&mut got).await.unwrap();
            assert_eq!(got, reply);
        }
    }

    #[tokio::test]
    async fn busy_port_is_reported() {
        let taken = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = taken.local_addr().unwrap().port();
        let err = start(ForwardKind::Local, port, 1).await.err().unwrap();
        assert!(err.to_string().contains("Cannot listen"));
    }
}
