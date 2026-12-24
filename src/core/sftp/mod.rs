//! SFTP core module: shared types, formatting, local filesystem, and remote SFTP sessions.

pub mod local;
pub mod remote;

pub use local::{
    default_local_dir, list_local_dir, local_chmod, local_copy, local_create_dir, local_delete,
    local_rename,
};
pub use remote::{SftpCommand, SftpEvent, SftpHandle, spawn_sftp_session};

use chrono::{DateTime, Local};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: Option<u64>,
    pub modified: Option<DateTime<Local>>,
    pub perms: String,
    pub owner: Option<String>,
    pub group: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    DateModified,
    Size,
    Kind,
}

pub(crate) fn parse_id_name_map(content: &str) -> HashMap<u32, String> {
    let mut map = HashMap::new();
    for line in content.lines() {
        let mut parts = line.split(':');
        let Some(name) = parts.next() else {
            continue;
        };
        let Some(_pw) = parts.next() else {
            continue;
        };
        let Some(id_str) = parts.next() else {
            continue;
        };
        if let Ok(id) = id_str.parse::<u32>() {
            map.insert(id, name.to_string());
        }
    }
    map
}

/// Formats POSIX mode bits as a 10-char permission string like `drwxr-xr-x`.
pub fn format_perms(mode: u32, is_dir: bool) -> String {
    let ftype = match mode & 0o170000 {
        0o040000 => 'd',
        0o120000 => 'l',
        _ if is_dir => 'd',
        _ => '-',
    };
    let bit = |mask: u32, ch: char| if mode & mask != 0 { ch } else { '-' };
    let mut s = String::with_capacity(10);
    s.push(ftype);
    s.push(bit(0o400, 'r'));
    s.push(bit(0o200, 'w'));
    s.push(bit(0o100, 'x'));
    s.push(bit(0o040, 'r'));
    s.push(bit(0o020, 'w'));
    s.push(bit(0o010, 'x'));
    s.push(bit(0o004, 'r'));
    s.push(bit(0o002, 'w'));
    s.push(bit(0o001, 'x'));
    s
}

pub fn format_size(size: Option<u64>, is_dir: bool) -> String {
    if is_dir {
        return "--".to_string();
    }
    let Some(bytes) = size else {
        return "--".to_string();
    };
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{b:.2} Bytes")
    } else if b < MB {
        format!("{:.2} KB", b / KB)
    } else if b < GB {
        format!("{:.2} MB", b / MB)
    } else if b < TB {
        format!("{:.2} GB", b / GB)
    } else {
        format!("{:.2} TB", b / TB)
    }
}

pub fn format_modified(dt: Option<DateTime<Local>>) -> String {
    match dt {
        Some(t) => t.format("%-m/%-d/%Y, %-I:%M %p").to_string(),
        None => "--".to_string(),
    }
}

pub fn entry_kind<'a>(name: &'a str, is_dir: bool, folder_label: &'a str) -> &'a str {
    if is_dir {
        return folder_label;
    }
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| !e.is_empty())
        .unwrap_or("--")
}

fn cmp_ignore_case(a: &str, b: &str) -> Ordering {
    if a.is_ascii() && b.is_ascii() {
        return a
            .bytes()
            .map(|c| c.to_ascii_lowercase())
            .cmp(b.bytes().map(|c| c.to_ascii_lowercase()));
    }
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
}

pub fn sort_entries(entries: &mut [FileEntry], col: SortColumn, asc: bool) {
    entries.sort_by(|a, b| {
        match (a.is_dir, b.is_dir) {
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            _ => {}
        }

        let ord = match col {
            SortColumn::Name => cmp_ignore_case(&a.name, &b.name),
            SortColumn::DateModified => a.modified.cmp(&b.modified),
            SortColumn::Size => a.size.unwrap_or(0).cmp(&b.size.unwrap_or(0)),
            SortColumn::Kind => {
                let ka = entry_kind(&a.name, a.is_dir, "folder");
                let kb = entry_kind(&b.name, b.is_dir, "folder");
                cmp_ignore_case(ka, kb)
            }
        };

        let ord = if asc { ord } else { ord.reverse() };
        if col == SortColumn::Name {
            ord
        } else {
            ord.then_with(|| cmp_ignore_case(&a.name, &b.name))
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn formats_unix_permissions_correctly() {
        assert_eq!(format_perms(0o040755, true), "drwxr-xr-x");
        assert_eq!(format_perms(0o100644, false), "-rw-r--r--");
        assert_eq!(format_perms(0o120777, false), "lrwxrwxrwx");
        assert_eq!(format_perms(0o700, true), "drwx------");
    }

    #[test]
    fn formats_sizes_matching_termius_units() {
        assert_eq!(format_size(Some(486), false), "486.00 Bytes");
        assert_eq!(format_size(Some(1536), false), "1.50 KB");
        assert_eq!(format_size(Some(2 * 1024 * 1024), false), "2.00 MB");
        assert_eq!(format_size(Some(100), true), "--");
        assert_eq!(format_size(None, false), "--");
    }

    #[test]
    fn sorts_with_folders_first() {
        let t1 = Local.with_ymd_and_hms(2026, 12, 6, 17, 2, 0).unwrap();
        let t2 = Local.with_ymd_and_hms(2026, 12, 5, 10, 0, 0).unwrap();
        let mut items = vec![
            FileEntry {
                name: "zeta.txt".into(),
                is_dir: false,
                size: Some(10),
                modified: Some(t2),
                perms: "-rw-r--r--".into(),
                owner: None,
                group: None,
            },
            FileEntry {
                name: "alpha".into(),
                is_dir: true,
                size: None,
                modified: Some(t1),
                perms: "drwxr-xr-x".into(),
                owner: None,
                group: None,
            },
            FileEntry {
                name: "beta.json".into(),
                is_dir: false,
                size: Some(486),
                modified: Some(t1),
                perms: "-rw-r--r--".into(),
                owner: None,
                group: None,
            },
            FileEntry {
                name: "docs".into(),
                is_dir: true,
                size: None,
                modified: Some(t2),
                perms: "drwxr-xr-x".into(),
                owner: None,
                group: None,
            },
        ];

        sort_entries(&mut items, SortColumn::Name, true);
        let names: Vec<&str> = items.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["alpha", "docs", "beta.json", "zeta.txt"]);

        sort_entries(&mut items, SortColumn::Size, false);
        let names_desc: Vec<&str> = items.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names_desc, vec!["alpha", "docs", "beta.json", "zeta.txt"]);
    }
}
