//! Remote SFTP session runner, directory listing, and recursive transfers.

use super::local::local_delete;
use super::{FileEntry, format_perms, parse_id_name_map};
use crate::core::ssh::{
    SshEvent, connect_authenticated, detect_remote_os_on_channel, should_detect_remote_os,
};
use crate::storage::Host;
use crate::storage::known_hosts::KnownHostEntry;
use anyhow::Result;
use chrono::{DateTime, Local};
use russh::Disconnect;
use russh_sftp::client::SftpSession;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

static NEXT_TRANSFER_ID: AtomicU64 = AtomicU64::new(1);
static CANCELLED_TRANSFER_ID: AtomicU64 = AtomicU64::new(0);

fn next_transfer_id() -> u64 {
    NEXT_TRANSFER_ID.fetch_add(1, Ordering::Relaxed)
}

pub fn cancel_transfer(id: u64) {
    CANCELLED_TRANSFER_ID.store(id, Ordering::Relaxed);
}

const SFTP_EVENT_CHANNEL_CAPACITY: usize = 128;

#[derive(Debug)]
pub enum SftpCommand {
    ListDir(String),
    CreateDir {
        path: String,
        refresh_dir: String,
    },
    Rename {
        old_path: String,
        new_path: String,
        refresh_dir: String,
    },
    Delete {
        items: Vec<(String, bool)>,
        refresh_dir: String,
    },
    Chmod {
        path: String,
        mode: u32,
        refresh_dir: String,
    },
    Upload {
        local_path: PathBuf,
        remote_path: String,
        is_dir: bool,
        refresh_dir: String,
        cleanup_local: bool,
    },
    Download {
        remote_path: String,
        local_path: PathBuf,
        is_dir: bool,
    },
    DownloadForRelay {
        remote_path: String,
        temp_path: PathBuf,
        is_dir: bool,
        target_name: String,
    },
    DownloadAndOpen {
        remote_path: String,
        temp_path: PathBuf,
    },
    Close,
}

#[derive(Debug)]
pub enum SftpEvent {
    Ssh(SshEvent),
    Log(String),
    Home(String),
    Listing {
        path: String,
        entries: Vec<FileEntry>,
    },
    ListError {
        path: String,
        err: String,
    },
    LocalRefreshNeeded,
    RelayReady {
        temp_path: PathBuf,
        target_name: String,
        is_dir: bool,
    },
    OpenLocalFile(PathBuf),
    TransferProgress {
        id: u64,
        file_name: String,
        transferred: u64,
        total: u64,
        is_upload: bool,
    },
    TransferDone(u64),
    OpError(String),
}

pub struct SftpHandle {
    pub cmd_tx: mpsc::UnboundedSender<SftpCommand>,
    pub evt_rx: mpsc::Receiver<SftpEvent>,
    abort_handle: tokio::task::AbortHandle,
}

impl SftpHandle {
    pub fn abort(&self) {
        self.abort_handle.abort();
    }
}

pub fn spawn_sftp_session(
    rt: &tokio::runtime::Handle,
    host: Host,
    vault_known_hosts: Vec<KnownHostEntry>,
    keychain_key: Option<crate::storage::keychain::SshKeyEntry>,
    ctx: egui::Context,
) -> SftpHandle {
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (evt_tx, evt_rx) = mpsc::channel(SFTP_EVENT_CHANNEL_CAPACITY);

    let join_handle = rt.spawn(async move {
        if let Err(err) = run_sftp(
            host,
            vault_known_hosts,
            keychain_key,
            cmd_rx,
            evt_tx.clone(),
            ctx.clone(),
        )
        .await
        {
            let _ = evt_tx
                .send(SftpEvent::Ssh(SshEvent::Error(format!("{err:#}"))))
                .await;
            ctx.request_repaint();
        }
        let _ = evt_tx.send(SftpEvent::Ssh(SshEvent::Closed)).await;
        ctx.request_repaint();
    });

    SftpHandle {
        cmd_tx,
        evt_rx,
        abort_handle: join_handle.abort_handle(),
    }
}

async fn run_sftp(
    host: Host,
    vault_known_hosts: Vec<KnownHostEntry>,
    keychain_key: Option<crate::storage::keychain::SshKeyEntry>,
    mut cmd_rx: mpsc::UnboundedReceiver<SftpCommand>,
    evt_tx: mpsc::Sender<SftpEvent>,
    ctx: egui::Context,
) -> Result<()> {
    let (ssh_tx, mut ssh_rx) = mpsc::channel(64);
    let fwd_tx = evt_tx.clone();
    let fwd_ctx = ctx.clone();
    let fwd_handle = tokio::spawn(async move {
        while let Some(ev) = ssh_rx.recv().await {
            if fwd_tx.send(SftpEvent::Ssh(ev)).await.is_err() {
                break;
            }
            fwd_ctx.request_repaint();
        }
    });

    let _ = evt_tx
        .send(SftpEvent::Log("Authenticating SSH session...".to_string()))
        .await;
    ctx.request_repaint();

    let session_res = connect_authenticated(
        &host,
        vault_known_hosts,
        keychain_key.as_ref(),
        &ssh_tx,
        &ctx,
    )
    .await;
    drop(ssh_tx);
    fwd_handle.abort();
    let session = session_res?;
    let cached_os = host.os;
    drop(host);
    drop(keychain_key);

    let _ = evt_tx
        .send(SftpEvent::Log(
            "SSH authenticated, opening SFTP channel...".to_string(),
        ))
        .await;
    ctx.request_repaint();

    let step_timeout = std::time::Duration::from_secs(15);
    let ch = tokio::time::timeout(step_timeout, session.channel_open_session())
        .await
        .map_err(|_| anyhow::anyhow!("Timed out opening SSH channel for SFTP"))??;

    let _ = evt_tx
        .send(SftpEvent::Log("Requesting SFTP subsystem...".to_string()))
        .await;
    ctx.request_repaint();

    tokio::time::timeout(step_timeout, ch.request_subsystem(true, "sftp"))
        .await
        .map_err(|_| anyhow::anyhow!("Timed out requesting SFTP subsystem"))??;

    let _ = evt_tx
        .send(SftpEvent::Log("Initializing SFTP protocol...".to_string()))
        .await;
    ctx.request_repaint();

    let sftp = Arc::new(
        tokio::time::timeout(step_timeout, SftpSession::new(ch.into_stream()))
            .await
            .map_err(|_| anyhow::anyhow!("Timed out initializing SFTP session"))?
            .map_err(|e| anyhow::anyhow!("SFTP initialization failed: {e}"))?,
    );

    let _ = evt_tx.send(SftpEvent::Ssh(SshEvent::Connected)).await;
    ctx.request_repaint();

    if should_detect_remote_os(cached_os)
        && let Ok(os_ch) = session.channel_open_session().await
    {
        let os_tx = evt_tx.clone();
        let os_ctx = ctx.clone();
        tokio::spawn(async move {
            if let Some(os) = detect_remote_os_on_channel(os_ch).await {
                let _ = os_tx.send(SftpEvent::Ssh(SshEvent::OsDetected(os))).await;
                os_ctx.request_repaint();
            }
        });
    }

    let (home_res, passwd_res, group_res) = tokio::join!(
        sftp.canonicalize("."),
        sftp.read("/etc/passwd"),
        sftp.read("/etc/group"),
    );
    let home = home_res.unwrap_or_else(|_| "/".to_string());
    let _ = evt_tx.send(SftpEvent::Home(home.clone())).await;
    ctx.request_repaint();

    let remote_users = passwd_res
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .map(|s| parse_id_name_map(&s))
        .unwrap_or_default();
    let remote_groups = group_res
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .map(|s| parse_id_name_map(&s))
        .unwrap_or_default();

    send_remote_listing(&sftp, home, &remote_users, &remote_groups, &evt_tx, &ctx).await;

    while let Some(cmd) = cmd_rx.recv().await {
        match cmd {
            SftpCommand::ListDir(path) => {
                send_remote_listing(&sftp, path, &remote_users, &remote_groups, &evt_tx, &ctx)
                    .await;
            }
            SftpCommand::CreateDir { path, refresh_dir } => {
                if let Err(e) = sftp.create_dir(&path).await {
                    let _ = evt_tx.send(SftpEvent::OpError(format!("{e}"))).await;
                }
                send_remote_listing(
                    &sftp,
                    refresh_dir,
                    &remote_users,
                    &remote_groups,
                    &evt_tx,
                    &ctx,
                )
                .await;
            }
            SftpCommand::Rename {
                old_path,
                new_path,
                refresh_dir,
            } => {
                if let Err(e) = sftp.rename(&old_path, &new_path).await {
                    let _ = evt_tx.send(SftpEvent::OpError(format!("{e}"))).await;
                }
                send_remote_listing(
                    &sftp,
                    refresh_dir,
                    &remote_users,
                    &remote_groups,
                    &evt_tx,
                    &ctx,
                )
                .await;
            }
            SftpCommand::Delete { items, refresh_dir } => {
                let mut first_err: Option<String> = None;
                for (path, is_dir) in items {
                    let res = if is_dir {
                        remove_remote_dir_recursive(&sftp, &path).await
                    } else {
                        sftp.remove_file(&path)
                            .await
                            .map_err(|e| anyhow::anyhow!("{e}"))
                    };
                    if let Err(e) = res
                        && first_err.is_none()
                    {
                        first_err = Some(format!("{e}"));
                    }
                }
                send_remote_listing(
                    &sftp,
                    refresh_dir,
                    &remote_users,
                    &remote_groups,
                    &evt_tx,
                    &ctx,
                )
                .await;
                if let Some(err) = first_err {
                    let _ = evt_tx.send(SftpEvent::OpError(err)).await;
                    ctx.request_repaint();
                }
            }
            SftpCommand::Chmod {
                path,
                mode,
                refresh_dir,
            } => {
                let mut meta = russh_sftp::protocol::FileAttributes::empty();
                meta.permissions = Some(mode);
                if let Err(e) = sftp.set_metadata(&path, meta).await {
                    let _ = evt_tx.send(SftpEvent::OpError(format!("{e}"))).await;
                }
                send_remote_listing(
                    &sftp,
                    refresh_dir,
                    &remote_users,
                    &remote_groups,
                    &evt_tx,
                    &ctx,
                )
                .await;
            }
            SftpCommand::Upload {
                local_path,
                remote_path,
                is_dir,
                refresh_dir,
                cleanup_local,
            } => {
                let res = if is_dir {
                    upload_dir_recursive(&sftp, &local_path, &remote_path, &evt_tx, &ctx).await
                } else {
                    upload_file(&sftp, &local_path, &remote_path, &evt_tx, &ctx).await
                };
                if cleanup_local {
                    let _ = local_delete(&local_path, is_dir);
                }
                if let Err(e) = res {
                    let _ = evt_tx.send(SftpEvent::OpError(format!("{e}"))).await;
                }
                send_remote_listing(
                    &sftp,
                    refresh_dir,
                    &remote_users,
                    &remote_groups,
                    &evt_tx,
                    &ctx,
                )
                .await;
            }
            SftpCommand::Download {
                remote_path,
                local_path,
                is_dir,
            } => {
                let res = if is_dir {
                    download_dir_recursive(&sftp, &remote_path, &local_path, &evt_tx, &ctx).await
                } else {
                    download_file(&sftp, &remote_path, &local_path, &evt_tx, &ctx).await
                };
                if let Err(e) = res {
                    let _ = evt_tx.send(SftpEvent::OpError(format!("{e}"))).await;
                } else {
                    let _ = evt_tx.send(SftpEvent::LocalRefreshNeeded).await;
                }
                ctx.request_repaint();
            }
            SftpCommand::DownloadForRelay {
                remote_path,
                temp_path,
                is_dir,
                target_name,
            } => {
                let res = if is_dir {
                    download_dir_recursive(&sftp, &remote_path, &temp_path, &evt_tx, &ctx).await
                } else {
                    download_file(&sftp, &remote_path, &temp_path, &evt_tx, &ctx).await
                };
                if let Err(e) = res {
                    let _ = evt_tx.send(SftpEvent::OpError(format!("{e}"))).await;
                } else {
                    let _ = evt_tx
                        .send(SftpEvent::RelayReady {
                            temp_path,
                            target_name,
                            is_dir,
                        })
                        .await;
                }
                ctx.request_repaint();
            }
            SftpCommand::DownloadAndOpen {
                remote_path,
                temp_path,
            } => {
                if let Some(parent) = temp_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Err(e) = download_file(&sftp, &remote_path, &temp_path, &evt_tx, &ctx).await
                {
                    let _ = evt_tx.send(SftpEvent::OpError(format!("{e}"))).await;
                } else {
                    let _ = evt_tx.send(SftpEvent::OpenLocalFile(temp_path)).await;
                }
                ctx.request_repaint();
            }
            SftpCommand::Close => {
                let _ = sftp.close().await;
                let _ = session
                    .disconnect(Disconnect::ByApplication, "", "en")
                    .await;
                break;
            }
        }
    }

    Ok(())
}

async fn send_remote_listing(
    sftp: &Arc<SftpSession>,
    path: String,
    users: &HashMap<u32, String>,
    groups: &HashMap<u32, String>,
    evt_tx: &mpsc::Sender<SftpEvent>,
    ctx: &egui::Context,
) {
    match list_remote_dir(sftp, &path, users, groups).await {
        Ok(entries) => {
            let _ = evt_tx.send(SftpEvent::Listing { path, entries }).await;
        }
        Err(err) => {
            let _ = evt_tx
                .send(SftpEvent::ListError {
                    path,
                    err: format!("{err:#}"),
                })
                .await;
        }
    }
    ctx.request_repaint();
}

const SFTP_PIPELINE_CONCURRENCY: usize = 16;

async fn list_remote_dir(
    sftp: &Arc<SftpSession>,
    path: &str,
    users: &HashMap<u32, String>,
    groups: &HashMap<u32, String>,
) -> Result<Vec<FileEntry>> {
    let dir = sftp
        .read_dir(path)
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut raw_entries: Vec<(String, String, russh_sftp::protocol::FileAttributes, bool)> =
        Vec::new();
    let mut symlinks: Vec<(usize, String)> = Vec::new();
    for entry in dir {
        let name = entry.file_name();
        let full_path = entry.path();
        let meta = entry.metadata();
        let is_symlink = meta.is_symlink();
        if is_symlink {
            symlinks.push((raw_entries.len(), full_path.clone()));
        }
        raw_entries.push((name, full_path, meta, is_symlink));
    }

    // Pipeline symlink `metadata()` lookups with bounded concurrency instead of N+1 sequential RTTs.
    let mut resolved: HashMap<usize, russh_sftp::protocol::FileAttributes> =
        HashMap::with_capacity(symlinks.len());
    if !symlinks.is_empty() {
        let mut join_set = tokio::task::JoinSet::new();
        let mut iter = symlinks.into_iter();
        for _ in 0..SFTP_PIPELINE_CONCURRENCY {
            if let Some((idx, link_path)) = iter.next() {
                let sftp_c = Arc::clone(sftp);
                join_set.spawn(async move { (idx, sftp_c.metadata(link_path).await.ok()) });
            }
        }
        while let Some(res) = join_set.join_next().await {
            if let Ok((idx, Some(meta))) = res {
                resolved.insert(idx, meta);
            }
            if let Some((idx, link_path)) = iter.next() {
                let sftp_c = Arc::clone(sftp);
                join_set.spawn(async move { (idx, sftp_c.metadata(link_path).await.ok()) });
            }
        }
    }

    let mut entries = Vec::with_capacity(raw_entries.len());
    for (idx, (name, _full_path, meta, is_symlink)) in raw_entries.into_iter().enumerate() {
        let (is_dir, effective_meta) = if is_symlink {
            if let Some(target_meta) = resolved.remove(&idx) {
                (target_meta.is_dir(), target_meta)
            } else {
                (false, meta)
            }
        } else {
            (meta.is_dir(), meta)
        };
        let mode = effective_meta.permissions.unwrap_or(0);
        let perms = if effective_meta.permissions.is_some() {
            format_perms(mode, is_dir)
        } else {
            "--".to_string()
        };
        let size = if is_dir { None } else { effective_meta.size };
        let modified = effective_meta.modified().ok().map(DateTime::<Local>::from);
        let owner = effective_meta.user.clone().or_else(|| {
            effective_meta
                .uid
                .map(|u| users.get(&u).cloned().unwrap_or_else(|| u.to_string()))
        });
        let group = effective_meta.group.clone().or_else(|| {
            effective_meta
                .gid
                .map(|g| groups.get(&g).cloned().unwrap_or_else(|| g.to_string()))
        });

        entries.push(FileEntry {
            name,
            is_dir,
            size,
            modified,
            perms,
            owner,
            group,
        });
    }
    Ok(entries)
}

async fn remove_remote_dir_recursive(sftp: &Arc<SftpSession>, path: &str) -> Result<()> {
    let entries = sftp
        .read_dir(path)
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut subdirs = Vec::new();
    let mut files = Vec::new();
    for entry in entries {
        let child_path = entry.path();
        if entry.file_type().is_dir() {
            subdirs.push(child_path);
        } else {
            files.push(child_path);
        }
    }
    if !files.is_empty() {
        let mut join_set = tokio::task::JoinSet::new();
        let mut iter = files.into_iter();
        for _ in 0..SFTP_PIPELINE_CONCURRENCY {
            if let Some(f) = iter.next() {
                let sftp_c = Arc::clone(sftp);
                join_set.spawn(async move {
                    sftp_c
                        .remove_file(&f)
                        .await
                        .map_err(|e| anyhow::anyhow!("{e}"))
                });
            }
        }
        while let Some(res) = join_set.join_next().await {
            res.map_err(|e| anyhow::anyhow!("{e}"))??;
            if let Some(f) = iter.next() {
                let sftp_c = Arc::clone(sftp);
                join_set.spawn(async move {
                    sftp_c
                        .remove_file(&f)
                        .await
                        .map_err(|e| anyhow::anyhow!("{e}"))
                });
            }
        }
    }
    for sub in subdirs {
        Box::pin(remove_remote_dir_recursive(sftp, &sub)).await?;
    }
    sftp.remove_dir(path)
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))
}

async fn upload_file(
    sftp: &SftpSession,
    local_path: &Path,
    remote_path: &str,
    evt_tx: &mpsc::Sender<SftpEvent>,
    ctx: &egui::Context,
) -> Result<()> {
    let total = std::fs::metadata(local_path)?.len();
    let file_name = local_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| remote_path.to_string());
    let id = next_transfer_id();
    let mut src = std::fs::File::open(local_path)?;
    let mut dst = sftp
        .create(remote_path)
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;

    let mut buf = vec![0u8; 128 * 1024];
    let mut transferred = 0u64;
    let progress_interval = std::time::Duration::from_millis(50);
    let mut last_report_at = std::time::Instant::now() - progress_interval;

    loop {
        if CANCELLED_TRANSFER_ID.load(Ordering::Relaxed) == id {
            let _ = dst.close().await;
            let _ = evt_tx.send(SftpEvent::TransferDone(id)).await;
            ctx.request_repaint();
            return Ok(());
        }
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        dst.write_all(&buf[..n]).await?;
        transferred += n as u64;
        if last_report_at.elapsed() >= progress_interval || transferred >= total {
            last_report_at = std::time::Instant::now();
            let _ = evt_tx
                .send(SftpEvent::TransferProgress {
                    id,
                    file_name: file_name.clone(),
                    transferred,
                    total,
                    is_upload: true,
                })
                .await;
            ctx.request_repaint();
        }
    }
    dst.close().await?;
    let _ = evt_tx.send(SftpEvent::TransferDone(id)).await;
    ctx.request_repaint();
    Ok(())
}

async fn upload_dir_recursive(
    sftp: &SftpSession,
    local_dir: &Path,
    remote_dir: &str,
    evt_tx: &mpsc::Sender<SftpEvent>,
    ctx: &egui::Context,
) -> Result<()> {
    let _ = sftp.create_dir(remote_dir).await;
    for entry in std::fs::read_dir(local_dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let child_local = entry.path();
        let child_remote = format!("{}/{}", remote_dir.trim_end_matches('/'), name);
        let meta = std::fs::metadata(&child_local)?;
        if meta.is_dir() {
            Box::pin(upload_dir_recursive(
                sftp,
                &child_local,
                &child_remote,
                evt_tx,
                ctx,
            ))
            .await?;
        } else {
            upload_file(sftp, &child_local, &child_remote, evt_tx, ctx).await?;
        }
    }
    Ok(())
}

async fn download_file(
    sftp: &SftpSession,
    remote_path: &str,
    local_path: &Path,
    evt_tx: &mpsc::Sender<SftpEvent>,
    ctx: &egui::Context,
) -> Result<()> {
    let total = sftp
        .metadata(remote_path)
        .await
        .ok()
        .and_then(|m| m.size)
        .unwrap_or(0);
    let file_name = local_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| remote_path.to_string());
    let id = next_transfer_id();
    let mut src = sftp
        .open(remote_path)
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut dst = std::fs::File::create(local_path)?;

    let mut buf = vec![0u8; 128 * 1024];
    let mut transferred = 0u64;
    let progress_interval = std::time::Duration::from_millis(50);
    let mut last_report_at = std::time::Instant::now() - progress_interval;

    loop {
        if CANCELLED_TRANSFER_ID.load(Ordering::Relaxed) == id {
            let _ = src.close().await;
            let _ = evt_tx.send(SftpEvent::TransferDone(id)).await;
            ctx.request_repaint();
            return Ok(());
        }
        let n = src.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        dst.write_all(&buf[..n])?;
        transferred += n as u64;
        if last_report_at.elapsed() >= progress_interval || (total > 0 && transferred >= total) {
            last_report_at = std::time::Instant::now();
            let _ = evt_tx
                .send(SftpEvent::TransferProgress {
                    id,
                    file_name: file_name.clone(),
                    transferred,
                    total: total.max(transferred),
                    is_upload: false,
                })
                .await;
            ctx.request_repaint();
        }
    }
    src.close().await?;
    let _ = evt_tx.send(SftpEvent::TransferDone(id)).await;
    ctx.request_repaint();
    Ok(())
}

async fn download_dir_recursive(
    sftp: &SftpSession,
    remote_dir: &str,
    local_dir: &Path,
    evt_tx: &mpsc::Sender<SftpEvent>,
    ctx: &egui::Context,
) -> Result<()> {
    std::fs::create_dir_all(local_dir)?;
    let entries = sftp
        .read_dir(remote_dir)
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    for entry in entries {
        let name = entry.file_name();
        let child_remote = entry.path();
        let child_local = local_dir.join(&name);
        if entry.file_type().is_dir() {
            Box::pin(download_dir_recursive(
                sftp,
                &child_remote,
                &child_local,
                evt_tx,
                ctx,
            ))
            .await?;
        } else {
            download_file(sftp, &child_remote, &child_local, evt_tx, ctx).await?;
        }
    }
    Ok(())
}
