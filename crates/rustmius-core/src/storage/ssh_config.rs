use super::jump::from_config_value;
use crate::storage::{AuthMethod, Host, HostSource, Vault};
use std::fs;
use std::path::{Path, PathBuf};

pub fn default_ssh_config_path() -> Option<PathBuf> {
    directories::UserDirs::new().map(|u| u.home_dir().join(".ssh").join("config"))
}

fn strip_ssh_comment(raw: &str) -> &str {
    let mut in_quotes = false;
    for (idx, ch) in raw.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            '#' if !in_quotes => return &raw[..idx],
            _ => {}
        }
    }
    raw
}

#[derive(Default)]
struct GlobalDefaults {
    user: Option<String>,
    port: Option<u16>,
    identity: Option<String>,
    jump: Option<String>,
}

struct PendingHost {
    host: Host,
    seen_hostname: bool,
    seen_user: bool,
    seen_port: bool,
    seen_identity: bool,
    seen_jump: bool,
}

impl PendingHost {
    fn new(alias: &str, default_user: &str) -> Self {
        let mut host = Host::new(alias, alias, default_user);
        host.source = HostSource::SshConfig;
        host.ssh_config_alias = Some(alias.to_string());
        Self {
            host,
            seen_hostname: false,
            seen_user: false,
            seen_port: false,
            seen_identity: false,
            seen_jump: false,
        }
    }

    fn fill_from(&mut self, later: PendingHost) {
        if !self.seen_hostname && later.seen_hostname {
            self.host.hostname = later.host.hostname.clone();
            self.seen_hostname = true;
        }
        if !self.seen_user && later.seen_user {
            self.host.username = later.host.username.clone();
            self.seen_user = true;
        }
        if !self.seen_port && later.seen_port {
            self.host.port = later.host.port;
            self.seen_port = true;
        }
        if !self.seen_identity && later.seen_identity {
            self.host.auth = later.host.auth.clone();
            self.seen_identity = true;
        }
        if !self.seen_jump && later.seen_jump {
            self.host.jump = later.host.jump.clone();
            self.seen_jump = true;
        }
    }

    fn apply_defaults(&mut self, defaults: &GlobalDefaults) {
        if !self.seen_user
            && let Some(u) = &defaults.user
        {
            self.host.username = u.clone();
        }
        if !self.seen_port
            && let Some(p) = defaults.port
        {
            self.host.port = p;
        }
        if !self.seen_identity
            && let Some(id) = &defaults.identity
        {
            self.host.auth = AuthMethod::PrivateKey { path: id.clone() };
        }
        if !self.seen_jump
            && let Some(jump) = &defaults.jump
        {
            self.host.jump = from_config_value(jump);
        }
    }
}

fn resolve_include_paths(pattern: &str, base_dir: Option<&Path>) -> Vec<PathBuf> {
    let expanded = if let Some(rest) = pattern.strip_prefix("~/")
        && let Some(dirs) = directories::UserDirs::new()
    {
        dirs.home_dir().join(rest)
    } else {
        let p = PathBuf::from(pattern);
        if p.is_absolute() {
            p
        } else if let Some(base) = base_dir {
            base.join(p)
        } else if let Some(dirs) = directories::UserDirs::new() {
            dirs.home_dir().join(".ssh").join(p)
        } else {
            p
        }
    };

    let Some(file_pat) = expanded.file_name().and_then(|n| n.to_str()) else {
        return Vec::new();
    };
    if !file_pat.contains('*') {
        return if expanded.is_file() {
            vec![expanded]
        } else {
            Vec::new()
        };
    }

    let Some(parent) = expanded.parent() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(parent) else {
        return Vec::new();
    };
    let (prefix, suffix) = file_pat.split_once('*').unwrap_or((file_pat, ""));
    let mut matched: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| name.starts_with(prefix) && name.ends_with(suffix))
        })
        .collect();
    matched.sort();
    matched
}

#[allow(dead_code)]
pub fn parse_ssh_config(content: &str) -> Vec<Host> {
    parse_ssh_config_with_base(content, None, 0)
}

fn parse_ssh_config_with_base(content: &str, base_dir: Option<&Path>, depth: u8) -> Vec<Host> {
    if depth > 8 {
        return Vec::new();
    }

    let mut pending_all: Vec<PendingHost> = Vec::new();
    let mut current: Vec<PendingHost> = Vec::new();
    let mut defaults = GlobalDefaults::default();
    let mut in_wildcard = true;
    let mut in_match = false;

    let flush = |current: &mut Vec<PendingHost>, out: &mut Vec<PendingHost>| {
        for p in current.drain(..) {
            if !p.host.hostname.is_empty() {
                out.push(p);
            }
        }
    };

    for raw_line in content.lines() {
        let line = strip_ssh_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }

        let mut parts = line.splitn(2, |c: char| c.is_whitespace() || c == '=');
        let key = parts.next().unwrap_or("").trim().to_ascii_lowercase();
        let raw_val = parts.next().unwrap_or("").trim();
        let val = raw_val.trim_matches('"');

        if key == "include" {
            flush(&mut current, &mut pending_all);
            for pat in raw_val.split_whitespace() {
                let pat = pat.trim_matches('"');
                for inc_path in resolve_include_paths(pat, base_dir) {
                    if let Ok(inc_content) = fs::read_to_string(&inc_path) {
                        for h in
                            parse_ssh_config_with_base(&inc_content, inc_path.parent(), depth + 1)
                        {
                            let mut ph = PendingHost::new(&h.label, &h.username);
                            ph.host = h;
                            ph.seen_hostname = true;
                            ph.seen_user = true;
                            ph.seen_port = true;
                            ph.seen_jump = ph.host.jump.is_some();
                            ph.seen_identity =
                                matches!(ph.host.auth, AuthMethod::PrivateKey { .. });
                            pending_all.push(ph);
                        }
                    }
                }
            }
            continue;
        }

        if key == "host" {
            flush(&mut current, &mut pending_all);
            in_match = false;
            let tokens: Vec<&str> = raw_val
                .split_whitespace()
                .map(|t| t.trim_matches('"'))
                .collect();
            in_wildcard = tokens.contains(&"*");
            let default_user = whoami_fallback();
            for alias in tokens {
                // Ignore wildcards (`*`, `?`) and negated patterns (`!pattern`)
                if alias.is_empty()
                    || alias.contains('*')
                    || alias.contains('?')
                    || alias.starts_with('!')
                {
                    continue;
                }
                current.push(PendingHost::new(alias, &default_user));
            }
        } else if key == "match" {
            // Conditional Match blocks are not evaluated; flush previous Host so
            // Match directives don't leak into it.
            flush(&mut current, &mut pending_all);
            in_wildcard = false;
            in_match = true;
        } else if in_match {
            continue;
        } else if !current.is_empty() {
            match key.as_str() {
                "hostname" => {
                    for p in &mut current {
                        if !p.seen_hostname {
                            p.host.hostname = val.to_string();
                            p.seen_hostname = true;
                        }
                    }
                }
                "user" => {
                    for p in &mut current {
                        if !p.seen_user {
                            p.host.username = val.to_string();
                            p.seen_user = true;
                        }
                    }
                }
                "port" => {
                    if let Ok(port) = val.parse::<u16>() {
                        for p in &mut current {
                            if !p.seen_port {
                                p.host.port = port;
                                p.seen_port = true;
                            }
                        }
                    }
                }
                "identityfile" => {
                    for p in &mut current {
                        if !p.seen_identity {
                            p.host.auth = AuthMethod::PrivateKey {
                                path: val.to_string(),
                            };
                            p.seen_identity = true;
                        }
                    }
                }
                "proxyjump" => {
                    for p in &mut current {
                        if !p.seen_jump {
                            p.host.jump = from_config_value(val);
                            p.seen_jump = true;
                        }
                    }
                }
                _ => {}
            }
        } else if in_wildcard {
            match key.as_str() {
                "user" if defaults.user.is_none() => defaults.user = Some(val.to_string()),
                "port" if defaults.port.is_none() => defaults.port = val.parse::<u16>().ok(),
                "identityfile" if defaults.identity.is_none() => {
                    defaults.identity = Some(val.to_string());
                }
                "proxyjump" if defaults.jump.is_none() => defaults.jump = Some(val.to_string()),
                _ => {}
            }
        }
    }

    flush(&mut current, &mut pending_all);

    // A host may be split over several blocks; like OpenSSH, the first value of each wins.
    let mut merged: Vec<PendingHost> = Vec::new();
    for p in pending_all {
        match merged.iter_mut().find(|m| m.host.label == p.host.label) {
            Some(first) => first.fill_from(p),
            None => merged.push(p),
        }
    }

    merged
        .into_iter()
        .map(|mut p| {
            p.apply_defaults(&defaults);
            p.host
        })
        .collect()
}

fn whoami_fallback() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "root".to_string())
}

/// Key files that `~/.ssh/config` names for the address or alias of `host`.
pub fn identity_files_for(host: &Host) -> Vec<String> {
    identity_files_in(&find_unimported_ssh_hosts(&Vault::new()), host)
}

fn identity_files_in(config: &[Host], host: &Host) -> Vec<String> {
    let mut files = Vec::new();
    for entry in config {
        let same = entry.hostname.eq_ignore_ascii_case(&host.hostname)
            || entry.label == host.hostname
            || host.ssh_config_alias.as_deref() == Some(entry.label.as_str());
        if same
            && let AuthMethod::PrivateKey { path } = &entry.auth
            && !files.contains(path)
        {
            files.push(path.clone());
        }
    }
    files
}

/// Filters parsed SSH config hosts to those whose alias is not yet in `vault`.
pub fn filter_unimported_hosts(parsed: Vec<Host>, vault: &Vault) -> Vec<Host> {
    parsed
        .into_iter()
        .filter(|host| {
            !vault.hosts.iter().any(|existing| {
                existing.label == host.label
                    || existing.ssh_config_alias.as_deref() == Some(host.label.as_str())
            })
        })
        .collect()
}

/// Returns hosts from `~/.ssh/config` that are not yet in the `Vault`.
pub fn find_unimported_ssh_hosts(vault: &Vault) -> Vec<Host> {
    let Some(path) = default_ssh_config_path() else {
        return Vec::new();
    };
    let Ok(content) = fs::read_to_string(&path) else {
        return Vec::new();
    };

    filter_unimported_hosts(
        parse_ssh_config_with_base(&content, path.parent(), 0),
        vault,
    )
}

/// Imports hosts from `~/.ssh/config` that are not yet in the `Vault`.
/// Returns the number of added hosts.
pub fn import_ssh_config_into_vault(vault: &mut Vault) -> usize {
    let to_add = find_unimported_ssh_hosts(vault);
    let added = to_add.len();
    vault.hosts.extend(to_add);
    added
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proxy_jump_with_defaults_and_none() {
        let hosts = parse_ssh_config(
            "Host a\n ProxyJump bastion,me@b:2222\nHost bastion\n ProxyJump none\nHost c\n Port 23\nHost *\n ProxyJump bastion\n",
        );
        let jump = |label: &str| {
            hosts
                .iter()
                .find(|h| h.label == label)
                .unwrap()
                .jump
                .clone()
        };
        assert_eq!(jump("a"), from_config_value("bastion,me@b:2222"));
        assert_eq!(jump("bastion"), None);
        assert_eq!(jump("c"), from_config_value("bastion"));
    }

    #[test]
    fn finds_the_key_of_a_host_split_over_several_blocks() {
        let config = parse_ssh_config(
            "Host pi\n HostName 10.0.0.5\nHost home\n HostName 10.0.0.5\nHost away\n HostName 100.1.2.3\nHost home away\n User me\n IdentityFile ~/.ssh/home_key\n",
        );
        assert_eq!(config.len(), 3);
        for address in ["10.0.0.5", "100.1.2.3", "home"] {
            let host = Host::new("Raspberry", address, "me");
            assert_eq!(identity_files_in(&config, &host), ["~/.ssh/home_key"]);
        }
        let other = Host::new("Other", "10.0.0.6", "me");
        assert!(identity_files_in(&config, &other).is_empty());
    }

    #[test]
    fn parses_standard_ssh_config() {
        let cfg = r#"
# Global defaults
Host *
    ServerAliveInterval 60

Host prod-api
    HostName 192.168.1.50
    User deploy
    Port 2222
    IdentityFile ~/.ssh/id_ed25519

Host staging
    HostName staging.example.com
    User ubuntu
"#;

        let hosts = parse_ssh_config(cfg);
        assert_eq!(hosts.len(), 2);

        assert_eq!(hosts[0].label, "prod-api");
        assert_eq!(hosts[0].hostname, "192.168.1.50");
        assert_eq!(hosts[0].username, "deploy");
        assert_eq!(hosts[0].port, 2222);
        assert_eq!(
            hosts[0].auth,
            AuthMethod::PrivateKey {
                path: "~/.ssh/id_ed25519".to_string()
            }
        );

        assert_eq!(hosts[1].label, "staging");
        assert_eq!(hosts[1].hostname, "staging.example.com");
        assert_eq!(hosts[1].username, "ubuntu");
        assert_eq!(hosts[1].port, 22);
    }

    #[test]
    fn parses_multi_alias_and_ignores_match_block() {
        let cfg = r#"
Host a b *.ignored !excluded
    HostName 10.0.0.5
    User admin
    Port 2200

Match host 10.0.0.5 exec "true"
    User match_user
    Port 9999
"#;

        let hosts = parse_ssh_config(cfg);
        assert_eq!(hosts.len(), 2);

        assert_eq!(hosts[0].label, "a");
        assert_eq!(hosts[0].hostname, "10.0.0.5");
        assert_eq!(hosts[0].username, "admin");
        assert_eq!(hosts[0].port, 2200);

        assert_eq!(hosts[1].label, "b");
        assert_eq!(hosts[1].hostname, "10.0.0.5");
        assert_eq!(hosts[1].username, "admin");
        assert_eq!(hosts[1].port, 2200);
    }

    #[test]
    fn keeps_distinct_aliases_for_same_hostname_and_port() {
        let cfg = r#"
Host rm-alpine
    HostName 127.0.0.1
    User root
    Port 2222

Host "rm-quoted" rm-multi
    HostName 127.0.0.1
    User root
    Port 2222
"#;

        let parsed = parse_ssh_config(cfg);
        assert_eq!(parsed.len(), 3);

        let mut vault = Vault::default();
        let mut imported = Host::new("rm-alpine", "127.0.0.1", "root");
        imported.port = 2222;
        vault.hosts.push(imported);

        let unimported = filter_unimported_hosts(parsed, &vault);
        let labels: Vec<&str> = unimported.iter().map(|h| h.label.as_str()).collect();
        assert_eq!(labels, vec!["rm-quoted", "rm-multi"]);
    }

    #[test]
    fn applies_wildcard_defaults_and_first_value_wins_and_preserves_quoted_hash() {
        let cfg = r#"
Host *
    User global_user
    Port 2222
    IdentityFile "~/.ssh/id_#1"

Host app
    HostName 10.0.0.10
    IdentityFile ~/.ssh/first_key
    IdentityFile ~/.ssh/second_key

Host db
    HostName 10.0.0.20
"#;

        let hosts = parse_ssh_config(cfg);
        assert_eq!(hosts.len(), 2);

        assert_eq!(hosts[0].label, "app");
        assert_eq!(hosts[0].username, "global_user");
        assert_eq!(hosts[0].port, 2222);
        assert_eq!(
            hosts[0].auth,
            AuthMethod::PrivateKey {
                path: "~/.ssh/first_key".to_string()
            }
        );

        assert_eq!(hosts[1].label, "db");
        assert_eq!(hosts[1].username, "global_user");
        assert_eq!(hosts[1].port, 2222);
        assert_eq!(
            hosts[1].auth,
            AuthMethod::PrivateKey {
                path: "~/.ssh/id_#1".to_string()
            }
        );
    }

    #[test]
    fn does_not_reappear_as_ghost_after_renaming_imported_host() {
        let parsed = parse_ssh_config("Host prod\n    HostName 1.2.3.4\n    User deploy\n");
        let mut vault = Vault::default();
        let mut renamed = parsed[0].clone();
        renamed.label = "Production API".to_string();
        vault.hosts.push(renamed);

        let unimported = filter_unimported_hosts(parsed, &vault);
        assert!(unimported.is_empty());
    }

    #[test]
    fn resolves_include_files() {
        let dir = std::env::temp_dir().join(format!("rustmius_ssh_inc_{}", uuid::Uuid::new_v4()));
        let conf_d = dir.join("conf.d");
        fs::create_dir_all(&conf_d).unwrap();
        fs::write(
            conf_d.join("extra.conf"),
            "Host extra\n    HostName 192.168.50.5\n    User ops\n",
        )
        .unwrap();

        let main_cfg = "Include conf.d/*.conf\nHost main\n    HostName 192.168.50.1\n";
        let hosts = parse_ssh_config_with_base(main_cfg, Some(&dir), 0);
        let _ = fs::remove_dir_all(&dir);

        let labels: Vec<&str> = hosts.iter().map(|h| h.label.as_str()).collect();
        assert_eq!(labels, vec!["extra", "main"]);
    }
}
