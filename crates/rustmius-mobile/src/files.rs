//! Remote files over SFTP. Transfers go through private temporary files owned by the app.

use crate::MobileError;
use crate::prompt::{self, Pending, Prompt, SaveHostKey};
use crate::session::SessionState;
use rustmius_core::core::sftp::remote::cancel_transfer;
use rustmius_core::core::sftp::{
    SftpCommand, SftpEvent, SftpHandle, SortColumn, format_size, sort_entries,
};
use rustmius_core::core::ssh::SshEvent;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RemoteFile {
    pub name: String,
    pub is_dir: bool,
    /// Size and permissions, ready to show.
    pub details: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Transfer {
    pub name: String,
    pub done: u64,
    pub total: u64,
    pub upload: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FilesView {
    pub state: SessionState,
    pub path: String,
    pub files: Vec<RemoteFile>,
    /// A command is still running.
    pub busy: bool,
    pub transfer: Option<Transfer>,
}

/// A finished download, waiting in a temporary file for the app to move it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Downloaded {
    pub temp_path: String,
    pub name: String,
}

struct Inner {
    sftp: SftpHandle,
    view: FilesView,
    transfer_id: Option<u64>,
    /// Remote name of the file being transferred; the temporary one means nothing to the user.
    transfer_name: String,
    cancelled: bool,
    /// Temporary file of the download in progress, removed if it fails.
    downloading: Option<PathBuf>,
    ready: Option<Downloaded>,
    error: Option<String>,
    pending: Option<Pending>,
}

#[derive(uniffi::Object)]
pub struct Files {
    inner: Mutex<Inner>,
    save_host_key: SaveHostKey,
}

fn join(dir: &str, name: &str) -> String {
    format!("{}/{name}", dir.trim_end_matches('/'))
}

fn valid_name(name: &str) -> crate::Result<&str> {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\0']) {
        return Err(MobileError::Failed {
            reason: "That name is not valid".into(),
        });
    }
    Ok(name)
}

impl Inner {
    fn drain(&mut self) {
        while self.pending.is_none()
            && let Ok(event) = self.sftp.evt_rx.try_recv()
        {
            self.apply(event);
        }
    }

    fn apply(&mut self, event: SftpEvent) {
        match event {
            SftpEvent::Ssh(event) => match Pending::from_event(event) {
                Ok(pending) => self.pending = Some(pending),
                Err(event) => match *event {
                    SshEvent::Connected => self.view.state = SessionState::Connected,
                    SshEvent::Error(e) => self.closed(Some(e)),
                    SshEvent::Closed => self.closed(None),
                    _ => {}
                },
            },
            SftpEvent::Listing { path, mut entries } => {
                sort_entries(&mut entries, SortColumn::Name, true);
                self.view.path = path;
                self.view.files = entries
                    .into_iter()
                    .filter(|e| e.name != "." && e.name != "..")
                    .map(|e| RemoteFile {
                        details: if e.is_dir {
                            e.perms
                        } else {
                            format!("{} · {}", format_size(e.size, false), e.perms)
                        },
                        name: e.name,
                        is_dir: e.is_dir,
                    })
                    .collect();
                self.view.busy = false;
            }
            SftpEvent::ListError { err, .. } => {
                self.error = Some(err);
                self.view.busy = false;
            }
            SftpEvent::TransferProgress {
                id,
                transferred,
                total,
                is_upload,
                ..
            } => {
                self.transfer_id = Some(id);
                self.view.transfer = Some(Transfer {
                    name: self.transfer_name.clone(),
                    done: transferred,
                    total,
                    upload: is_upload,
                });
            }
            SftpEvent::TransferDone(_) => self.transfer_over(),
            SftpEvent::RelayReady {
                temp_path,
                target_name,
                ..
            } => {
                self.transfer_over();
                self.view.busy = false;
                // The core also reports a cancelled download, whose file is incomplete.
                if self.cancelled {
                    self.discard_download();
                    return;
                }
                self.downloading = None;
                self.ready = Some(Downloaded {
                    temp_path: temp_path.to_string_lossy().into_owned(),
                    name: target_name,
                });
            }
            SftpEvent::OpError(e) => {
                self.transfer_over();
                self.discard_download();
                self.error = Some(e);
                self.view.busy = false;
            }
            SftpEvent::Log(_)
            | SftpEvent::Home(_)
            | SftpEvent::LocalRefreshNeeded
            | SftpEvent::OpenLocalFile(_) => {}
        }
    }

    fn transfer_over(&mut self) {
        self.transfer_id = None;
        self.view.transfer = None;
    }

    fn discard_download(&mut self) {
        if let Some(path) = self.downloading.take() {
            let _ = std::fs::remove_file(path);
        }
    }

    fn closed(&mut self, error: Option<String>) {
        self.transfer_over();
        self.discard_download();
        self.view.busy = false;
        if !matches!(self.view.state, SessionState::Closed { .. }) {
            self.view.state = SessionState::Closed { error };
        }
    }

    fn run(&mut self, command: SftpCommand) {
        self.cancelled = false;
        self.view.busy = self.sftp.cmd_tx.send(command).is_ok();
    }
}

impl Files {
    pub(crate) fn new(sftp: SftpHandle, save_host_key: SaveHostKey) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Inner {
                sftp,
                view: FilesView {
                    state: SessionState::Connecting,
                    path: String::new(),
                    files: Vec::new(),
                    busy: true,
                    transfer: None,
                },
                transfer_id: None,
                transfer_name: String::new(),
                cancelled: false,
                downloading: None,
                ready: None,
                error: None,
                pending: None,
            }),
            save_host_key,
        })
    }

    fn sync(&self) -> MutexGuard<'_, Inner> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.drain();
        inner
    }
}

#[uniffi::export]
impl Files {
    pub fn view(&self) -> FilesView {
        self.sync().view.clone()
    }

    /// The last failure, reported once.
    pub fn take_error(&self) -> Option<String> {
        self.sync().error.take()
    }

    /// A finished download, reported once. The caller owns, and must delete, the temporary file.
    pub fn take_download(&self) -> Option<Downloaded> {
        self.sync().ready.take()
    }

    pub fn prompt(&self) -> Option<Prompt> {
        Some(self.sync().pending.as_ref()?.describe())
    }

    pub fn answer_host_key(&self, trust: bool) -> crate::Result<()> {
        let pending = self.sync().pending.take();
        prompt::answer_host_key(pending, trust, &self.save_host_key)
    }

    pub fn answer_credential(&self, secret: Option<String>) {
        let pending = self.sync().pending.take();
        prompt::answer_credential(pending, secret);
    }

    pub fn refresh(&self) {
        let mut inner = self.sync();
        let path = inner.view.path.clone();
        inner.run(SftpCommand::ListDir(path));
    }

    /// Opens a folder of the current one.
    pub fn enter(&self, name: String) {
        let mut inner = self.sync();
        let path = join(&inner.view.path, &name);
        inner.run(SftpCommand::ListDir(path));
    }

    /// Returns `false` at the root.
    pub fn up(&self) -> bool {
        let mut inner = self.sync();
        let path = inner.view.path.trim_end_matches('/');
        let Some((parent, _)) = path.rsplit_once('/') else {
            return false;
        };
        let parent = if parent.is_empty() { "/" } else { parent }.to_string();
        inner.run(SftpCommand::ListDir(parent));
        true
    }

    pub fn create_folder(&self, name: String) -> crate::Result<()> {
        let name = valid_name(&name)?;
        let mut inner = self.sync();
        let dir = inner.view.path.clone();
        inner.run(SftpCommand::CreateDir {
            path: join(&dir, name),
            refresh_dir: dir,
        });
        Ok(())
    }

    pub fn rename(&self, from: String, to: String) -> crate::Result<()> {
        let to = valid_name(&to)?;
        let mut inner = self.sync();
        let dir = inner.view.path.clone();
        inner.run(SftpCommand::Rename {
            old_path: join(&dir, &from),
            new_path: join(&dir, to),
            refresh_dir: dir,
        });
        Ok(())
    }

    /// Folders are deleted with everything inside.
    pub fn delete(&self, name: String, is_dir: bool) {
        let mut inner = self.sync();
        let dir = inner.view.path.clone();
        inner.run(SftpCommand::Delete {
            items: vec![(join(&dir, &name), is_dir)],
            refresh_dir: dir,
        });
    }

    /// Uploads `temp_path` to the current folder, then deletes it. Fails if `name` exists there.
    pub fn upload(&self, temp_path: String, name: String) -> crate::Result<()> {
        let mut inner = self.sync();
        let name = valid_name(&name).and_then(|name| {
            if inner.view.files.iter().any(|f| f.name == name) {
                return Err(MobileError::Failed {
                    reason: format!("{name} already exists in this folder"),
                });
            }
            Ok(name)
        });
        let name = match name {
            Ok(name) => name,
            Err(e) => {
                let _ = std::fs::remove_file(temp_path);
                return Err(e);
            }
        };
        let dir = inner.view.path.clone();
        inner.transfer_name = name.to_string();
        inner.run(SftpCommand::Upload {
            local_path: temp_path.into(),
            remote_path: join(&dir, name),
            is_dir: false,
            refresh_dir: dir,
            cleanup_local: true,
        });
        Ok(())
    }

    /// Downloads a file to `temp_path`; `take_download` tells when it is ready.
    pub fn download(&self, name: String, temp_path: String) {
        let mut inner = self.sync();
        let temp_path = PathBuf::from(temp_path);
        inner.downloading = Some(temp_path.clone());
        inner.transfer_name = name.clone();
        let remote_path = join(&inner.view.path, &name);
        inner.run(SftpCommand::DownloadForRelay {
            remote_path,
            temp_path,
            is_dir: false,
            target_name: name,
        });
    }

    /// A cancelled upload leaves an incomplete file on the server.
    pub fn cancel_transfer(&self) {
        let mut inner = self.sync();
        if let Some(id) = inner.transfer_id {
            inner.cancelled = true;
            cancel_transfer(id);
        }
    }

    pub fn disconnect(&self) {
        let mut inner = self.sync();
        inner.pending = None;
        let _ = inner.sftp.cmd_tx.send(SftpCommand::Close);
        // A transfer would otherwise keep running until it ends.
        if inner.view.busy {
            inner.sftp.abort();
        }
        inner.closed(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_leave_the_folder() {
        for bad in ["", " ", ".", "..", "a/b", "/etc", "a\0"] {
            assert!(valid_name(bad).is_err(), "{bad:?}");
        }
        assert_eq!(valid_name(" notes.txt ").unwrap(), "notes.txt");
        assert_eq!(join("/", "a"), "/a");
        assert_eq!(join("/home/me", "a"), "/home/me/a");
    }
}
