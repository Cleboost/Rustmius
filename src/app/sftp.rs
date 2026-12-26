use super::RustmiusApp;
use super::modals::{PendingCredential, PendingHostKey};
use crate::core::sftp::{
    FileEntry, SftpCommand, SftpEvent, SftpHandle, list_local_dir, local_chmod, local_copy,
    local_create_dir, local_delete, local_rename, spawn_sftp_session,
};
use crate::core::ssh::SshEvent;
use crate::storage::jump::resolve_target;
use crate::storage::{Host, HostSource, OsKind};
use crate::ui::views::sftp::{
    PaneSide, PaneStatus, PanelState, ReuploadChoice, SftpDialog, SftpUiState, SftpViewAction,
    join_path, parent_path,
};
use chrono::Utc;
use std::path::PathBuf;
use uuid::Uuid;

fn open_with_os(path: &std::path::Path) {
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(path).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", ""])
        .arg(path)
        .spawn();
}

const SFTP_LEFT_TAB_ID: Uuid = Uuid::from_u128(1);
const SFTP_RIGHT_TAB_ID: Uuid = Uuid::from_u128(2);

pub(super) fn sftp_tab_id(side: PaneSide) -> Uuid {
    match side {
        PaneSide::Left => SFTP_LEFT_TAB_ID,
        PaneSide::Right => SFTP_RIGHT_TAB_ID,
    }
}

pub(super) struct SftpPaneState {
    pub(super) panel: PanelState,
    pub(super) status: PaneStatus,
    pub(super) handle: Option<SftpHandle>,
    pub(super) host: Option<Host>,
    pub(super) os: OsKind,
    pub(super) source: HostSource,
    pub(super) title: String,
    pub(super) hostname: String,
    pub(super) port: u16,
    pub(super) show_logs: bool,
    pub(super) logs: Vec<String>,
}

impl SftpPaneState {
    fn new_empty() -> Self {
        Self {
            panel: PanelState::new("/".to_string()),
            status: PaneStatus::NoHost,
            handle: None,
            host: None,
            os: OsKind::Unknown,
            source: HostSource::Manual,
            title: String::new(),
            hostname: String::new(),
            port: 22,
            show_logs: false,
            logs: Vec::new(),
        }
    }

    fn new_local() -> Self {
        let mut s = Self::new_empty();
        s.open_local();
        s
    }

    fn open_local(&mut self) {
        let mut panel = PanelState::new_local();
        let initial_path = panel.path.clone();
        match list_local_dir(std::path::Path::new(&initial_path)) {
            Ok(entries) => panel.set_entries(entries),
            Err(err) => panel.error = Some(err.to_string()),
        }
        self.panel = panel;
        self.status = PaneStatus::Local;
        self.host = None;
        self.show_logs = false;
        self.logs.clear();
    }
}

struct WatchedOpenFile {
    side: PaneSide,
    file_name: String,
    remote_path: String,
    remote_dir: String,
    local_path: PathBuf,
    last_modified: Option<std::time::SystemTime>,
    always_upload: bool,
    prompted_modified: Option<std::time::SystemTime>,
}

pub(super) struct SftpTabState {
    pub(super) left: SftpPaneState,
    pub(super) right: SftpPaneState,
    pub(super) ui_state: SftpUiState,
    watched_files: Vec<WatchedOpenFile>,
    last_watch_check: std::time::Instant,
}

impl SftpTabState {
    pub(super) fn new() -> Self {
        Self {
            left: SftpPaneState::new_local(),
            right: SftpPaneState::new_empty(),
            ui_state: SftpUiState::default(),
            watched_files: Vec::new(),
            last_watch_check: std::time::Instant::now(),
        }
    }

    pub(super) fn pane(&self, side: PaneSide) -> &SftpPaneState {
        match side {
            PaneSide::Left => &self.left,
            PaneSide::Right => &self.right,
        }
    }

    pub(super) fn pane_mut(&mut self, side: PaneSide) -> &mut SftpPaneState {
        match side {
            PaneSide::Left => &mut self.left,
            PaneSide::Right => &mut self.right,
        }
    }
}

impl RustmiusApp {
    fn load_local_sftp_dir(&mut self, side: PaneSide, path: &str) {
        let pane = self.sftp.pane_mut(side);
        pane.panel.loading = false;
        match list_local_dir(std::path::Path::new(path)) {
            Ok(entries) => {
                pane.panel.path = path.to_string();
                pane.panel.set_entries(entries);
            }
            Err(err) => {
                pane.panel.error = Some(err.to_string());
            }
        }
    }

    pub(super) fn open_host_in_sftp(&mut self, host: Host, ctx: &egui::Context) {
        self.active = super::ActiveTab::Sftp;
        if self.sftp.left.status == PaneStatus::NoHost {
            self.sftp.left.open_local();
        }
        let already_connected = self
            .sftp
            .right
            .host
            .as_ref()
            .is_some_and(|h| h.id == host.id)
            && matches!(
                self.sftp.right.status,
                PaneStatus::Connected | PaneStatus::Connecting
            );
        if !already_connected {
            self.connect_sftp_host(PaneSide::Right, host, ctx);
        }
    }

    fn connect_sftp_host(&mut self, side: PaneSide, host: Host, ctx: &egui::Context) {
        self.close_sftp_pane(side);
        let initial_log = format!(
            "Connecting SFTP to {}@{}:{}...",
            host.username, host.hostname, host.port
        );
        let target = resolve_target(&self.vault, &self.ghost_hosts, &host);
        let handle = spawn_sftp_session(
            self.rt.handle(),
            target,
            self.vault.known_hosts.clone(),
            super::repaint(ctx),
        );
        let pane = self.sftp.pane_mut(side);
        pane.os = host.os;
        pane.source = host.source.clone();
        pane.title = host.label.clone();
        pane.hostname = host.hostname.clone();
        pane.port = host.port;
        pane.show_logs = false;
        pane.logs = vec![initial_log];
        pane.panel = PanelState::new("/".to_string());
        pane.status = PaneStatus::Connecting;
        pane.host = Some(host);
        pane.handle = Some(handle);
    }

    fn close_sftp_pane(&mut self, side: PaneSide) {
        let tab_id = sftp_tab_id(side);
        self.pending_host_keys.retain(|p| p.tab_id != tab_id);
        self.pending_credentials.retain(|c| c.tab_id != tab_id);
        let pane = self.sftp.pane_mut(side);
        if let Some(handle) = pane.handle.take() {
            if pane.status == PaneStatus::Connected {
                let _ = handle.cmd_tx.send(SftpCommand::Close);
            } else {
                handle.abort();
            }
        }
        pane.status = PaneStatus::NoHost;
        pane.panel = PanelState::new("/".to_string());
        pane.show_logs = false;
        pane.logs.clear();
    }

    fn drain_sftp_pane_events(&mut self, side: PaneSide, ctx: &egui::Context) {
        let tab_id = sftp_tab_id(side);
        let mut os_update: Option<(Uuid, OsKind)> = None;
        let mut clear_handle = false;
        let mut refresh_other_local = false;
        let mut relays: Vec<(PathBuf, String, bool)> = Vec::new();
        let mut open_files: Vec<PathBuf> = Vec::new();
        let mut transfer_updates: Vec<crate::ui::views::sftp::SftpTransfer> = Vec::new();
        let mut transfer_done: Vec<u64> = Vec::new();

        {
            let pane = self.sftp.pane_mut(side);
            if let Some(handle) = &mut pane.handle {
                while let Ok(evt) = handle.evt_rx.try_recv() {
                    match evt {
                        SftpEvent::Ssh(ssh_evt) => match ssh_evt {
                            SshEvent::Connected => {
                                pane.status = PaneStatus::Connected;
                                pane.logs.push("SFTP session established.".to_string());
                            }
                            SshEvent::OsDetected(os) => {
                                pane.os = os;
                                pane.logs.push(format!("Detected OS: {os:?}"));
                                if let Some(host) = &pane.host {
                                    os_update = Some((host.id, os));
                                }
                            }
                            SshEvent::Error(err) => {
                                pane.logs.push(format!("Error: {err}"));
                                pane.status = PaneStatus::Error(err);
                            }
                            SshEvent::Closed => {
                                pane.logs.push("SFTP session closed.".to_string());
                                if !matches!(pane.status, PaneStatus::Error(_)) {
                                    pane.status = PaneStatus::NoHost;
                                }
                                clear_handle = true;
                            }
                            SshEvent::HostKeyVerification(prompt, reply) => {
                                self.pending_host_keys.push_back(PendingHostKey {
                                    tab_id,
                                    prompt,
                                    reply,
                                });
                            }
                            SshEvent::CredentialPrompt(prompt, reply) => {
                                self.pending_credentials.push_back(PendingCredential {
                                    tab_id,
                                    prompt,
                                    input: String::new(),
                                    show_secret: false,
                                    reply,
                                });
                            }
                            SshEvent::Output(_) | SshEvent::ExitStatus(_) => {}
                        },
                        SftpEvent::Log(msg) => {
                            pane.logs.push(msg);
                        }
                        SftpEvent::Home(home) => {
                            let show_hidden = pane.panel.show_hidden;
                            pane.panel = PanelState::new(home);
                            pane.panel.show_hidden = show_hidden;
                            pane.panel.loading = true;
                        }
                        SftpEvent::Listing { path, entries } => {
                            if path == pane.panel.path {
                                pane.panel.set_entries(entries);
                            }
                        }
                        SftpEvent::ListError { path, err } => {
                            if path == pane.panel.path {
                                pane.panel.loading = false;
                                pane.panel.error = Some(err);
                            }
                        }
                        SftpEvent::LocalRefreshNeeded => {
                            refresh_other_local = true;
                        }
                        SftpEvent::RelayReady {
                            temp_path,
                            target_name,
                            is_dir,
                        } => {
                            relays.push((temp_path, target_name, is_dir));
                        }
                        SftpEvent::OpenLocalFile(path) => {
                            open_files.push(path);
                        }
                        SftpEvent::TransferProgress {
                            id,
                            file_name,
                            transferred,
                            total,
                            is_upload,
                        } => {
                            transfer_updates.push(crate::ui::views::sftp::SftpTransfer {
                                id,
                                file_name,
                                transferred,
                                total,
                                is_upload,
                            });
                        }
                        SftpEvent::TransferDone(id) => {
                            transfer_done.push(id);
                        }
                        SftpEvent::OpError(err) => {
                            pane.panel.error = Some(err);
                        }
                    }
                }
            }
            if clear_handle {
                pane.handle = None;
            }
        }

        for upd in transfer_updates {
            if let Some(t) = self
                .sftp
                .ui_state
                .transfers
                .iter_mut()
                .find(|t| t.id == upd.id)
            {
                t.transferred = upd.transferred;
                t.total = upd.total;
            } else {
                self.sftp.ui_state.transfers.push(upd);
            }
        }
        for id in transfer_done {
            self.sftp.ui_state.transfers.retain(|t| t.id != id);
        }

        for path in open_files {
            if let Some(w) = self
                .sftp
                .watched_files
                .iter_mut()
                .find(|w| w.local_path == path)
            {
                w.last_modified = std::fs::metadata(&path)
                    .ok()
                    .and_then(|m| m.modified().ok());
                w.prompted_modified = None;
            }
            open_with_os(&path);
        }

        let other = side.opposite();
        if refresh_other_local && self.sftp.pane(other).status == PaneStatus::Local {
            let p = self.sftp.pane(other).panel.path.clone();
            self.load_local_sftp_dir(other, &p);
        }

        for (temp_path, target_name, is_dir) in relays {
            let other_pane = self.sftp.pane(other);
            if let Some(handle) = &other_pane.handle {
                let remote_dir = other_pane.panel.path.clone();
                let remote_path = join_path(&remote_dir, &target_name);
                let _ = handle.cmd_tx.send(SftpCommand::Upload {
                    local_path: temp_path,
                    remote_path,
                    is_dir,
                    refresh_dir: remote_dir,
                    cleanup_local: true,
                });
            } else {
                let _ = local_delete(&temp_path, is_dir);
            }
        }

        if let Some((host_id, os)) = os_update
            && let Some(h) = self.vault.hosts.iter_mut().find(|h| h.id == host_id)
            && h.os != os
        {
            h.os = os;
            h.updated_at = Utc::now();
            self.persist_vault(Some(ctx));
        }
    }

    pub(super) fn drain_sftp_events(&mut self, ctx: &egui::Context) {
        self.drain_sftp_pane_events(PaneSide::Left, ctx);
        self.drain_sftp_pane_events(PaneSide::Right, ctx);
        self.poll_watched_open_files();
    }

    fn poll_watched_open_files(&mut self) {
        if self.sftp.watched_files.is_empty()
            || self.sftp.last_watch_check.elapsed() < std::time::Duration::from_millis(800)
        {
            return;
        }
        self.sftp.last_watch_check = std::time::Instant::now();
        let mut auto_uploads: Vec<(PaneSide, PathBuf, String, String)> = Vec::new();
        let mut prompt_target: Option<(String, PathBuf)> = None;

        for w in &mut self.sftp.watched_files {
            let Ok(meta) = std::fs::metadata(&w.local_path) else {
                continue;
            };
            let Ok(mtime) = meta.modified() else {
                continue;
            };
            if w.last_modified.is_some_and(|prev| mtime > prev) {
                if w.always_upload {
                    w.last_modified = Some(mtime);
                    w.prompted_modified = None;
                    auto_uploads.push((
                        w.side,
                        w.local_path.clone(),
                        w.remote_path.clone(),
                        w.remote_dir.clone(),
                    ));
                } else if w.prompted_modified != Some(mtime) && self.sftp.ui_state.dialog.is_none()
                {
                    w.prompted_modified = Some(mtime);
                    prompt_target = Some((w.file_name.clone(), w.local_path.clone()));
                }
            }
        }

        for (side, local_path, remote_path, refresh_dir) in auto_uploads {
            if let Some(handle) = &self.sftp.pane(side).handle {
                let _ = handle.cmd_tx.send(SftpCommand::Upload {
                    local_path,
                    remote_path,
                    is_dir: false,
                    refresh_dir,
                    cleanup_local: false,
                });
            }
        }

        if let Some((file_name, local_path)) = prompt_target {
            self.sftp.ui_state.dialog = Some(SftpDialog::ReuploadConfirm {
                file_name,
                local_path,
            });
        }
    }

    fn copy_between_sftp_panes(&mut self, from: PaneSide, entry: FileEntry, target_name: String) {
        let to = from.opposite();
        let from_status = self.sftp.pane(from).status.clone();
        let to_status = self.sftp.pane(to).status.clone();
        let from_dir = self.sftp.pane(from).panel.path.clone();
        let to_dir = self.sftp.pane(to).panel.path.clone();

        match (from_status, to_status) {
            (PaneStatus::Local, PaneStatus::Local) => {
                let src = std::path::Path::new(&from_dir).join(&entry.name);
                let dst = std::path::Path::new(&to_dir).join(&target_name);
                if let Err(e) = local_copy(&src, &dst, entry.is_dir) {
                    self.sftp.pane_mut(to).panel.error = Some(e.to_string());
                } else {
                    self.load_local_sftp_dir(to, &to_dir);
                }
            }
            (PaneStatus::Local, PaneStatus::Connected) => {
                if let Some(handle) = &self.sftp.pane(to).handle {
                    let local_path = std::path::Path::new(&from_dir).join(&entry.name);
                    let remote_path = join_path(&to_dir, &target_name);
                    let _ = handle.cmd_tx.send(SftpCommand::Upload {
                        local_path,
                        remote_path,
                        is_dir: entry.is_dir,
                        refresh_dir: to_dir,
                        cleanup_local: false,
                    });
                }
            }
            (PaneStatus::Connected, PaneStatus::Local) => {
                if let Some(handle) = &self.sftp.pane(from).handle {
                    let remote_path = join_path(&from_dir, &entry.name);
                    let local_path = std::path::Path::new(&to_dir).join(&target_name);
                    let _ = handle.cmd_tx.send(SftpCommand::Download {
                        remote_path,
                        local_path,
                        is_dir: entry.is_dir,
                    });
                }
            }
            (PaneStatus::Connected, PaneStatus::Connected) => {
                if let Some(handle) = &self.sftp.pane(from).handle {
                    let remote_path = join_path(&from_dir, &entry.name);
                    let temp_path =
                        std::env::temp_dir().join(format!("rustmius_relay_{}", Uuid::new_v4()));
                    let _ = handle.cmd_tx.send(SftpCommand::DownloadForRelay {
                        remote_path,
                        temp_path,
                        is_dir: entry.is_dir,
                        target_name,
                    });
                }
            }
            _ => {}
        }
    }

    pub(super) fn handle_sftp_action(&mut self, sftp_action: SftpViewAction, ctx: &egui::Context) {
        match sftp_action {
            SftpViewAction::Navigate { side, path } => {
                if self.sftp.pane(side).status == PaneStatus::Local {
                    self.load_local_sftp_dir(side, &path);
                } else if let Some(handle) = &self.sftp.pane(side).handle {
                    let tx = handle.cmd_tx.clone();
                    self.sftp.pane_mut(side).panel.loading = true;
                    let _ = tx.send(SftpCommand::ListDir(path));
                }
            }
            SftpViewAction::Refresh(side) => {
                let p = self.sftp.pane(side).panel.path.clone();
                if self.sftp.pane(side).status == PaneStatus::Local {
                    self.load_local_sftp_dir(side, &p);
                } else if let Some(handle) = &self.sftp.pane(side).handle {
                    let tx = handle.cmd_tx.clone();
                    self.sftp.pane_mut(side).panel.loading = true;
                    let _ = tx.send(SftpCommand::ListDir(p));
                }
            }
            SftpViewAction::OpenTerminal(side) => {
                if let Some(host) = self.sftp.pane(side).host.clone() {
                    if let Some(existing) = self.tabs.iter().find(|t| {
                        t.state.is_connected()
                            && t.reconnect_to.as_ref().is_some_and(|h| h.id == host.id)
                    }) {
                        self.active = super::ActiveTab::Session(existing.id);
                    } else {
                        self.connect_host(host, ctx);
                    }
                }
            }
            SftpViewAction::SelectLocal(side) => {
                self.close_sftp_pane(side);
                self.sftp.pane_mut(side).open_local();
            }
            SftpViewAction::SelectHost { side, host } => {
                self.connect_sftp_host(side, host, ctx);
            }
            SftpViewAction::RetryHost(side) => {
                if let Some(host) = self.sftp.pane(side).host.clone() {
                    self.connect_sftp_host(side, host, ctx);
                }
            }
            SftpViewAction::ClosePane(side) => self.close_sftp_pane(side),
            SftpViewAction::ToggleLogs(side) => {
                let pane = self.sftp.pane_mut(side);
                pane.show_logs = !pane.show_logs;
            }
            SftpViewAction::CreateDir {
                side,
                parent_path: dir,
                name,
            } => {
                if self.sftp.pane(side).status == PaneStatus::Local {
                    let target = std::path::Path::new(&dir).join(&name);
                    if let Err(e) = local_create_dir(&target) {
                        self.sftp.pane_mut(side).panel.error = Some(e.to_string());
                    } else {
                        self.load_local_sftp_dir(side, &dir);
                    }
                } else if let Some(handle) = &self.sftp.pane(side).handle {
                    let target = join_path(&dir, &name);
                    let _ = handle.cmd_tx.send(SftpCommand::CreateDir {
                        path: target,
                        refresh_dir: dir,
                    });
                }
            }
            SftpViewAction::Rename {
                side,
                old_path,
                new_name,
            } => {
                let parent = parent_path(&old_path).unwrap_or_else(|| "/".to_string());
                let new_path = join_path(&parent, &new_name);
                if self.sftp.pane(side).status == PaneStatus::Local {
                    if let Err(e) = local_rename(
                        std::path::Path::new(&old_path),
                        std::path::Path::new(&new_path),
                    ) {
                        self.sftp.pane_mut(side).panel.error = Some(e.to_string());
                    } else {
                        let p = self.sftp.pane(side).panel.path.clone();
                        self.load_local_sftp_dir(side, &p);
                    }
                } else if let Some(handle) = &self.sftp.pane(side).handle {
                    let refresh_dir = self.sftp.pane(side).panel.path.clone();
                    let _ = handle.cmd_tx.send(SftpCommand::Rename {
                        old_path,
                        new_path,
                        refresh_dir,
                    });
                }
            }
            SftpViewAction::Delete { side, items } => {
                if self.sftp.pane(side).status == PaneStatus::Local {
                    let mut first_err: Option<String> = None;
                    for item in &items {
                        if let Err(e) = local_delete(std::path::Path::new(&item.path), item.is_dir)
                            && first_err.is_none()
                        {
                            first_err = Some(e.to_string());
                        }
                    }
                    let p = self.sftp.pane(side).panel.path.clone();
                    self.load_local_sftp_dir(side, &p);
                    if let Some(err) = first_err {
                        self.sftp.pane_mut(side).panel.error = Some(err);
                    }
                } else if let Some(handle) = &self.sftp.pane(side).handle {
                    let refresh_dir = self.sftp.pane(side).panel.path.clone();
                    let _ = handle.cmd_tx.send(SftpCommand::Delete {
                        items: items.into_iter().map(|i| (i.path, i.is_dir)).collect(),
                        refresh_dir,
                    });
                }
            }
            SftpViewAction::Chmod { side, path, mode } => {
                if self.sftp.pane(side).status == PaneStatus::Local {
                    if let Err(e) = local_chmod(std::path::Path::new(&path), mode) {
                        self.sftp.pane_mut(side).panel.error = Some(e.to_string());
                    } else {
                        let p = self.sftp.pane(side).panel.path.clone();
                        self.load_local_sftp_dir(side, &p);
                    }
                } else if let Some(handle) = &self.sftp.pane(side).handle {
                    let refresh_dir = self.sftp.pane(side).panel.path.clone();
                    let _ = handle.cmd_tx.send(SftpCommand::Chmod {
                        path,
                        mode,
                        refresh_dir,
                    });
                }
            }
            SftpViewAction::CopyToTarget { from, entries } => {
                let to = from.opposite();
                let mut first_conflict: Option<FileEntry> = None;
                for entry in entries {
                    let exists = self
                        .sftp
                        .pane(to)
                        .panel
                        .entries
                        .iter()
                        .any(|e| e.name == entry.name);
                    if exists {
                        if first_conflict.is_none() {
                            first_conflict = Some(entry);
                        }
                    } else {
                        let target_name = entry.name.clone();
                        self.copy_between_sftp_panes(from, entry, target_name);
                    }
                }
                if let Some(entry) = first_conflict {
                    self.sftp.ui_state.dialog = Some(SftpDialog::FileExists { from, entry });
                }
            }
            SftpViewAction::CopyWithTargetName {
                from,
                entry,
                target_name,
            } => {
                self.copy_between_sftp_panes(from, entry, target_name);
            }
            SftpViewAction::OpenWith { side, entry } => {
                let pane = self.sftp.pane(side);
                if pane.status == PaneStatus::Local {
                    let path = std::path::Path::new(&pane.panel.path).join(&entry.name);
                    open_with_os(&path);
                } else if let Some(handle) = &pane.handle {
                    let remote_dir = pane.panel.path.clone();
                    let remote_path = join_path(&remote_dir, &entry.name);
                    let temp_path = std::env::temp_dir().join("rustmius_open").join(format!(
                        "{}_{}",
                        Uuid::new_v4(),
                        entry.name
                    ));
                    let tx = handle.cmd_tx.clone();
                    self.sftp.watched_files.push(WatchedOpenFile {
                        side,
                        file_name: entry.name.clone(),
                        remote_path: remote_path.clone(),
                        remote_dir,
                        local_path: temp_path.clone(),
                        last_modified: None,
                        always_upload: false,
                        prompted_modified: None,
                    });
                    let _ = tx.send(SftpCommand::DownloadAndOpen {
                        remote_path,
                        temp_path,
                    });
                }
            }
            SftpViewAction::ReuploadDecision { local_path, choice } => {
                let mtime = std::fs::metadata(&local_path)
                    .ok()
                    .and_then(|m| m.modified().ok());
                let mut upload_info = None;
                if let Some(w) = self
                    .sftp
                    .watched_files
                    .iter_mut()
                    .find(|w| w.local_path == local_path)
                {
                    if let Some(t) = mtime {
                        w.last_modified = Some(t);
                    }
                    w.prompted_modified = None;
                    match choice {
                        ReuploadChoice::Cancel => {}
                        ReuploadChoice::UploadOnce => {
                            upload_info = Some((
                                w.side,
                                w.local_path.clone(),
                                w.remote_path.clone(),
                                w.remote_dir.clone(),
                            ));
                        }
                        ReuploadChoice::AlwaysUpload => {
                            w.always_upload = true;
                            upload_info = Some((
                                w.side,
                                w.local_path.clone(),
                                w.remote_path.clone(),
                                w.remote_dir.clone(),
                            ));
                        }
                    }
                }
                if let Some((side, lpath, rpath, rdir)) = upload_info
                    && let Some(handle) = &self.sftp.pane(side).handle
                {
                    let _ = handle.cmd_tx.send(SftpCommand::Upload {
                        local_path: lpath,
                        remote_path: rpath,
                        is_dir: false,
                        refresh_dir: rdir,
                        cleanup_local: false,
                    });
                }
            }
            SftpViewAction::None => {}
        }
    }
}
