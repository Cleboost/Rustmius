//! State types and path/permission helpers for the two-panel SFTP UI.

use crate::core::sftp::{FileEntry, SortColumn, default_local_dir, sort_entries};
use crate::storage::{Host, HostSource, OsKind};
use egui::{Color32, Pos2, Rect};
use std::collections::HashSet;
use std::path::PathBuf;

pub(super) const FOLDER_BLUE: Color32 = Color32::from_rgb(0x4A, 0xA8, 0xEA);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneSide {
    Left,
    Right,
}

impl PaneSide {
    pub fn opposite(self) -> Self {
        match self {
            PaneSide::Left => PaneSide::Right,
            PaneSide::Right => PaneSide::Left,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PanelState {
    pub path: String,
    pub history_back: Vec<String>,
    pub history_fwd: Vec<String>,
    pub entries: Vec<FileEntry>,
    pub sort: (SortColumn, bool),
    pub selected: Option<String>,
    pub selected_items: HashSet<String>,
    pub show_hidden: bool,
    pub filter_open: bool,
    pub filter_query: String,
    pub loading: bool,
    pub error: Option<String>,
}

impl PanelState {
    pub fn new(initial_path: String) -> Self {
        Self {
            path: initial_path,
            history_back: Vec::new(),
            history_fwd: Vec::new(),
            entries: Vec::new(),
            sort: (SortColumn::Name, true),
            selected: None,
            selected_items: HashSet::new(),
            show_hidden: false,
            filter_open: false,
            filter_query: String::new(),
            loading: false,
            error: None,
        }
    }

    pub fn new_local() -> Self {
        Self::new(default_local_dir().to_string_lossy().into_owned())
    }

    pub fn navigate(&mut self, new_path: String) {
        if new_path == self.path {
            return;
        }
        let prev = std::mem::replace(&mut self.path, new_path);
        self.history_back.push(prev);
        self.history_fwd.clear();
        self.selected = None;
        self.selected_items.clear();
        self.error = None;
    }

    pub fn back(&mut self) -> Option<String> {
        let prev = self.history_back.pop()?;
        let cur = std::mem::replace(&mut self.path, prev.clone());
        self.history_fwd.push(cur);
        self.selected = None;
        self.selected_items.clear();
        self.error = None;
        Some(prev)
    }

    pub fn forward(&mut self) -> Option<String> {
        let next = self.history_fwd.pop()?;
        let cur = std::mem::replace(&mut self.path, next.clone());
        self.history_back.push(cur);
        self.selected = None;
        self.selected_items.clear();
        self.error = None;
        Some(next)
    }

    pub fn up(&mut self) -> Option<String> {
        let parent = parent_path(&self.path)?;
        self.navigate(parent.clone());
        Some(parent)
    }

    pub fn set_entries(&mut self, mut entries: Vec<FileEntry>) {
        sort_entries(&mut entries, self.sort.0, self.sort.1);
        self.selected_items
            .retain(|name| entries.iter().any(|e| &e.name == name));
        if let Some(sel) = &self.selected
            && sel != ".."
            && !entries.iter().any(|e| &e.name == sel)
        {
            self.selected = self.selected_items.iter().next().cloned();
        }
        self.entries = entries;
        self.loading = false;
        self.error = None;
    }

    pub fn toggle_sort(&mut self, col: SortColumn) {
        if self.sort.0 == col {
            self.sort.1 = !self.sort.1;
        } else {
            self.sort = (col, true);
        }
        sort_entries(&mut self.entries, self.sort.0, self.sort.1);
    }

    pub fn visible_entry_indices(&self) -> Vec<usize> {
        let q = self.filter_query.trim().to_ascii_lowercase();
        let qb = q.as_bytes();
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| self.show_hidden || !e.name.starts_with('.'))
            .filter(|(_, e)| {
                if qb.is_empty() {
                    return true;
                }
                if e.name.is_ascii() && q.is_ascii() {
                    let hb = e.name.as_bytes();
                    hb.len() >= qb.len()
                        && hb
                            .windows(qb.len())
                            .any(|w| w.iter().zip(qb).all(|(a, b)| a.to_ascii_lowercase() == *b))
                } else {
                    e.name.to_ascii_lowercase().contains(&q)
                }
            })
            .map(|(idx, _)| idx)
            .collect()
    }

    pub fn single_selected_entry(&self) -> Option<FileEntry> {
        if self.selected_items.len() > 1 {
            return None;
        }
        if self.selected_items.len() == 1
            && let Some(name) = self.selected_items.iter().next()
        {
            return self.entries.iter().find(|e| &e.name == name).cloned();
        }
        if let Some(name) = &self.selected
            && name != ".."
        {
            return self.entries.iter().find(|e| &e.name == name).cloned();
        }
        None
    }

    pub fn selected_entries(&self) -> Vec<FileEntry> {
        let mut out: Vec<FileEntry> = self
            .entries
            .iter()
            .filter(|e| self.selected_items.contains(&e.name))
            .cloned()
            .collect();
        if out.is_empty()
            && let Some(single) = self.single_selected_entry()
        {
            out.push(single);
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaneStatus {
    NoHost,
    Local,
    Connecting,
    Connected,
    Error(String),
}

impl PaneStatus {
    pub fn is_browsable(&self) -> bool {
        matches!(self, PaneStatus::Local | PaneStatus::Connected)
    }
}

pub struct PaneViewInfo<'a> {
    pub status: &'a PaneStatus,
    pub title: &'a str,
    pub hostname: &'a str,
    pub port: u16,
    pub os: OsKind,
    pub source: &'a HostSource,
    pub show_logs: bool,
    pub logs: &'a [String],
}

#[derive(Debug, Clone)]
pub struct SftpContextMenu {
    pub side: PaneSide,
    pub pos: Pos2,
    pub target: Option<FileEntry>,
    pub just_opened: bool,
}

#[derive(Debug, Clone)]
pub struct SftpActionsMenu {
    pub side: PaneSide,
    pub anchor: Rect,
    pub just_opened: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteItem {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone)]
pub enum SftpDialog {
    NewFolder {
        side: PaneSide,
        parent_path: String,
        name: String,
    },
    Rename {
        side: PaneSide,
        old_path: String,
        new_name: String,
    },
    DeleteConfirm {
        side: PaneSide,
        items: Vec<DeleteItem>,
    },
    EditPermissions {
        side: PaneSide,
        path: String,
        parent_path: String,
        mode_bits: u32,
        owner: String,
        group: String,
    },
    FileExists {
        from: PaneSide,
        entry: FileEntry,
    },
    ReuploadConfirm {
        file_name: String,
        local_path: PathBuf,
    },
}

#[derive(Debug, Clone)]
pub struct SftpDragState {
    pub from: PaneSide,
    pub entries: Vec<FileEntry>,
}

#[derive(Debug, Clone)]
pub struct SftpTransfer {
    pub id: u64,
    pub file_name: String,
    pub transferred: u64,
    pub total: u64,
    pub is_upload: bool,
}

#[derive(Debug, Default, Clone)]
pub struct SftpUiState {
    pub context_menu: Option<SftpContextMenu>,
    pub actions_menu: Option<SftpActionsMenu>,
    pub dialog: Option<SftpDialog>,
    pub dragging: Option<SftpDragState>,
    pub transfers: Vec<SftpTransfer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReuploadChoice {
    Cancel,
    UploadOnce,
    AlwaysUpload,
}

pub enum SftpViewAction {
    None,
    Navigate {
        side: PaneSide,
        path: String,
    },
    Refresh(PaneSide),
    SelectLocal(PaneSide),
    SelectHost {
        side: PaneSide,
        host: Host,
    },
    RetryHost(PaneSide),
    ClosePane(PaneSide),
    ToggleLogs(PaneSide),
    CreateDir {
        side: PaneSide,
        parent_path: String,
        name: String,
    },
    Rename {
        side: PaneSide,
        old_path: String,
        new_name: String,
    },
    Delete {
        side: PaneSide,
        items: Vec<DeleteItem>,
    },
    Chmod {
        side: PaneSide,
        path: String,
        mode: u32,
    },
    CopyToTarget {
        from: PaneSide,
        entries: Vec<FileEntry>,
    },
    CopyWithTargetName {
        from: PaneSide,
        entry: FileEntry,
        target_name: String,
    },
    OpenWith {
        side: PaneSide,
        entry: FileEntry,
    },
    ReuploadDecision {
        local_path: PathBuf,
        choice: ReuploadChoice,
    },
}

pub(super) fn parse_perms_mode(perms: &str, is_dir: bool) -> u32 {
    let bytes = perms.as_bytes();
    if bytes.len() < 10 {
        return if is_dir { 0o755 } else { 0o644 };
    }
    let mut mode = 0u32;
    let flags = [
        (1, b'r', 0o400),
        (2, b'w', 0o200),
        (3, b'x', 0o100),
        (4, b'r', 0o040),
        (5, b'w', 0o020),
        (6, b'x', 0o010),
        (7, b'r', 0o004),
        (8, b'w', 0o002),
        (9, b'x', 0o001),
    ];
    for (idx, expected, bit) in flags {
        if bytes[idx] == expected {
            mode |= bit;
        }
    }
    mode
}

pub(super) fn unique_duplicate_name(name: &str, existing: &[FileEntry]) -> String {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, Some(e)),
        _ => (name, None),
    };
    for i in 1..1000 {
        let candidate = match ext {
            Some(e) => format!("{stem} ({i}).{e}"),
            None => format!("{stem} ({i})"),
        };
        if !existing.iter().any(|e| e.name == candidate) {
            return candidate;
        }
    }
    format!("{name}_copy")
}

pub fn join_path(base: &str, child: &str) -> String {
    if base == "/" {
        format!("/{child}")
    } else {
        let trimmed = base.trim_end_matches('/');
        format!("{trimmed}/{child}")
    }
}

pub fn parent_path(path: &str) -> Option<String> {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    match trimmed.rfind('/') {
        Some(0) => Some("/".to_string()),
        Some(idx) => Some(trimmed[..idx].to_string()),
        None => None,
    }
}

pub fn breadcrumb_segments(path: &str) -> Vec<(String, String)> {
    if path == "/" || path.is_empty() {
        return vec![("/".to_string(), "/".to_string())];
    }
    let mut out = Vec::new();
    let mut acc = String::new();
    for part in path.split('/').filter(|p| !p.is_empty()) {
        acc.push('/');
        acc.push_str(part);
        out.push((part.to_string(), acc.clone()));
    }
    if out.is_empty() {
        out.push(("/".to_string(), "/".to_string()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_helpers_handle_posix_paths() {
        assert_eq!(join_path("/", "home"), "/home");
        assert_eq!(join_path("/home/cleboost", "Code"), "/home/cleboost/Code");
        assert_eq!(join_path("/home/cleboost/", "Code"), "/home/cleboost/Code");

        assert_eq!(parent_path("/"), None);
        assert_eq!(parent_path("/home"), Some("/".to_string()));
        assert_eq!(parent_path("/home/cleboost"), Some("/home".to_string()));
        assert_eq!(parent_path("/home/cleboost/"), Some("/home".to_string()));

        assert_eq!(
            breadcrumb_segments("/home/cleboost"),
            vec![
                ("home".to_string(), "/home".to_string()),
                ("cleboost".to_string(), "/home/cleboost".to_string())
            ]
        );
        assert_eq!(
            breadcrumb_segments("/"),
            vec![("/".to_string(), "/".to_string())]
        );
    }

    fn dummy_entry(name: &str, is_dir: bool) -> FileEntry {
        FileEntry {
            name: name.to_string(),
            is_dir,
            size: if is_dir { None } else { Some(128) },
            modified: None,
            perms: if is_dir {
                "drwxr-xr-x".to_string()
            } else {
                "-rw-r--r--".to_string()
            },
            owner: None,
            group: None,
        }
    }

    #[test]
    fn panel_state_multi_selection_and_pruning() {
        let mut panel = PanelState::new("/tmp".to_string());
        panel.set_entries(vec![
            dummy_entry("a.txt", false),
            dummy_entry("b.txt", false),
            dummy_entry("c.txt", false),
        ]);

        panel.selected = Some("b.txt".to_string());
        panel.selected_items.insert("a.txt".to_string());
        panel.selected_items.insert("b.txt".to_string());

        assert!(panel.single_selected_entry().is_none());
        let sel_names: Vec<String> = panel
            .selected_entries()
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert_eq!(sel_names, vec!["a.txt".to_string(), "b.txt".to_string()]);

        // Updating entries after deleting a.txt and b.txt prunes stale selection.
        panel.set_entries(vec![dummy_entry("c.txt", false)]);
        assert!(panel.selected_items.is_empty());
        assert!(panel.selected.is_none());
        assert!(panel.single_selected_entry().is_none());
        assert!(panel.selected_entries().is_empty());
    }
}
