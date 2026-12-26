//! Local filesystem operations for SFTP browser panels.

use super::{FileEntry, format_perms, parse_id_name_map};
use anyhow::Result;
use chrono::{DateTime, Local};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub fn default_local_dir() -> PathBuf {
    directories::UserDirs::new()
        .map(|u| u.home_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("/"))
}

#[cfg(unix)]
fn cached_local_id_maps() -> &'static (HashMap<u32, String>, HashMap<u32, String>) {
    static MAPS: std::sync::OnceLock<(HashMap<u32, String>, HashMap<u32, String>)> =
        std::sync::OnceLock::new();
    MAPS.get_or_init(|| {
        (
            std::fs::read_to_string("/etc/passwd")
                .ok()
                .map(|s| parse_id_name_map(&s))
                .unwrap_or_default(),
            std::fs::read_to_string("/etc/group")
                .ok()
                .map(|s| parse_id_name_map(&s))
                .unwrap_or_default(),
        )
    })
}

pub fn list_local_dir(path: &Path) -> Result<Vec<FileEntry>> {
    let rd = std::fs::read_dir(path)?;
    #[cfg(unix)]
    let (users, groups) = cached_local_id_maps();
    #[cfg(not(unix))]
    let empty: (HashMap<u32, String>, HashMap<u32, String>) = (HashMap::new(), HashMap::new());
    #[cfg(not(unix))]
    let (users, groups) = (&empty.0, &empty.1);

    let mut entries = Vec::new();
    for item in rd {
        let Ok(entry) = item else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let meta = match entry.file_type() {
            Ok(ft) if ft.is_symlink() => {
                let p = entry.path();
                p.metadata().or_else(|_| p.symlink_metadata())
            }
            _ => entry.metadata(),
        };
        let (is_dir, size, modified, perms, owner, group) = match meta {
            Ok(m) => {
                let is_dir = m.is_dir();
                let size = if is_dir { None } else { Some(m.len()) };
                let modified = m.modified().ok().map(DateTime::<Local>::from);
                let perms = local_perms(&m, is_dir);
                let (owner, group) = local_owner_group(&m, users, groups);
                (is_dir, size, modified, perms, owner, group)
            }
            Err(_) => (false, None, None, "--".to_string(), None, None),
        };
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

pub fn local_create_dir(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path)?;
    Ok(())
}

pub fn local_rename(old_path: &Path, new_path: &Path) -> Result<()> {
    std::fs::rename(old_path, new_path)?;
    Ok(())
}

pub fn local_delete(path: &Path, is_dir: bool) -> Result<()> {
    if is_dir {
        std::fs::remove_dir_all(path)?;
    } else {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

pub fn local_copy(src: &Path, dst: &Path, is_dir: bool) -> Result<()> {
    if is_dir {
        std::fs::create_dir_all(dst)?;
        for entry in std::fs::read_dir(src)? {
            let entry = entry?;
            let child_src = entry.path();
            let child_dst = dst.join(entry.file_name());
            let child_is_dir = entry
                .file_type()
                .map(|ft| ft.is_dir())
                .unwrap_or_else(|_| child_src.is_dir());
            if child_is_dir {
                local_copy(&child_src, &child_dst, true)?;
            } else {
                std::fs::copy(&child_src, &child_dst)?;
            }
        }
    } else {
        std::fs::copy(src, dst)?;
    }
    Ok(())
}

#[cfg(unix)]
pub fn local_chmod(path: &Path, mode: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let perms = std::fs::Permissions::from_mode(mode);
    std::fs::set_permissions(path, perms)?;
    Ok(())
}

#[cfg(not(unix))]
pub fn local_chmod(_path: &Path, _mode: u32) -> Result<()> {
    anyhow::bail!("chmod is only supported on Unix")
}

#[cfg(unix)]
fn local_perms(meta: &std::fs::Metadata, is_dir: bool) -> String {
    use std::os::unix::fs::PermissionsExt;
    format_perms(meta.permissions().mode(), is_dir)
}

#[cfg(unix)]
fn local_owner_group(
    meta: &std::fs::Metadata,
    users: &HashMap<u32, String>,
    groups: &HashMap<u32, String>,
) -> (Option<String>, Option<String>) {
    use std::os::unix::fs::MetadataExt;
    let uid = meta.uid();
    let gid = meta.gid();
    let user = users.get(&uid).cloned().unwrap_or_else(|| uid.to_string());
    let group = groups.get(&gid).cloned().unwrap_or_else(|| gid.to_string());
    (Some(user), Some(group))
}

#[cfg(not(unix))]
fn local_perms(_meta: &std::fs::Metadata, _is_dir: bool) -> String {
    "--".to_string()
}

#[cfg(not(unix))]
fn local_owner_group(
    _meta: &std::fs::Metadata,
    _users: &HashMap<u32, String>,
    _groups: &HashMap<u32, String>,
) -> (Option<String>, Option<String>) {
    (None, None)
}
