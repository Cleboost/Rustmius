//! Resolution of jump hosts (`ProxyJump`) into the ordered chain of hosts to connect through.

use super::keychain::SshKeyEntry;
use super::{AuthMethod, Host, JumpHost, Vault};
use anyhow::{Context, Result, bail};
use uuid::Uuid;

const MAX_JUMPS: usize = 8;

#[derive(Debug, Clone)]
pub struct Hop {
    pub host: Host,
    /// The key the host names or, for automatic login, every saved key.
    pub keys: Vec<SshKeyEntry>,
}

/// A host plus everything needed to reach it. `jumps` is ordered from the first hop outwards.
#[derive(Debug, Clone)]
pub struct ConnectTarget {
    pub jumps: Vec<Hop>,
    pub hop: Hop,
}

struct Resolver<'a> {
    vault: &'a Vault,
    config_hosts: &'a [Host],
    visiting: Vec<Uuid>,
    jumps: Vec<Hop>,
}

/// `config_hosts` are `~/.ssh/config` entries that are not in the vault but may be named as jumps.
pub fn resolve_target(vault: &Vault, config_hosts: &[Host], host: &Host) -> Result<ConnectTarget> {
    let mut resolver = Resolver {
        vault,
        config_hosts,
        visiting: Vec::new(),
        jumps: Vec::new(),
    };
    resolver.visit(host)?;
    Ok(ConnectTarget {
        jumps: resolver.jumps,
        hop: hop(vault, host.clone()),
    })
}

fn hop(vault: &Vault, host: Host) -> Hop {
    let keys = match &host.auth {
        AuthMethod::Keychain { key_id } => {
            let named = vault.keys.iter().find(|k| k.id == *key_id);
            named.cloned().into_iter().collect()
        }
        AuthMethod::Agent => vault.keys.clone(),
        _ => Vec::new(),
    };
    Hop { host, keys }
}

impl Resolver<'_> {
    /// Appends the hops needed to reach `host`, not including `host` itself.
    fn visit(&mut self, host: &Host) -> Result<()> {
        if self.visiting.contains(&host.id) {
            bail!("Jump host loop detected at \"{}\"", host.label);
        }
        self.visiting.push(host.id);
        match &host.jump {
            None => {}
            Some(JumpHost::Saved { host_id }) => {
                let jump = self
                    .vault
                    .hosts
                    .iter()
                    .find(|h| h.id == *host_id)
                    .cloned()
                    .with_context(|| {
                        format!("The jump host of \"{}\" no longer exists", host.label)
                    })?;
                self.visit(&jump)?;
                self.push(jump)?;
            }
            Some(JumpHost::Spec { spec }) => {
                for (i, token) in spec.split(',').map(str::trim).enumerate() {
                    let jump = self.lookup(token, host)?;
                    if self.visiting.contains(&jump.id) {
                        bail!("Jump host loop detected at \"{}\"", jump.label);
                    }
                    // Like OpenSSH, only the first hop's own ProxyJump applies.
                    if i == 0 {
                        self.visit(&jump)?;
                    }
                    self.push(jump)?;
                }
            }
        }
        self.visiting.pop();
        Ok(())
    }

    fn push(&mut self, host: Host) -> Result<()> {
        if self.jumps.len() == MAX_JUMPS {
            bail!("Too many jump hosts (the limit is {MAX_JUMPS})");
        }
        self.jumps.push(hop(self.vault, host));
        Ok(())
    }

    fn lookup(&self, token: &str, target: &Host) -> Result<Host> {
        let (user, address, port) = parse_spec(token)
            .with_context(|| format!("Invalid jump host \"{token}\" for \"{}\"", target.label))?;
        let named =
            |h: &&Host| h.ssh_config_alias.as_deref() == Some(address) || h.label == address;
        let mut host = self
            .vault
            .hosts
            .iter()
            .find(named)
            .or_else(|| self.config_hosts.iter().find(named))
            .cloned()
            .unwrap_or_else(|| {
                let user = std::env::var("USER").unwrap_or_else(|_| "root".to_string());
                Host::new(address, address, user)
            });
        if let Some(user) = user {
            host.username = user.to_string();
        }
        if let Some(port) = port {
            host.port = port;
        }
        Ok(host)
    }
}

/// Parses `[user@]host[:port]`, with IPv6 addresses in brackets when a port follows.
fn parse_spec(token: &str) -> Option<(Option<&str>, &str, Option<u16>)> {
    let token = token.strip_prefix("ssh://").unwrap_or(token);
    let (user, rest) = match token.rsplit_once('@') {
        Some((user, rest)) => (Some(user), rest),
        None => (None, token),
    };
    let (address, port) = if let Some(rest) = rest.strip_prefix('[') {
        let (address, tail) = rest.split_once(']')?;
        match tail.strip_prefix(':') {
            Some(port) => (address, Some(port)),
            None if tail.is_empty() => (address, None),
            None => return None,
        }
    } else if rest.matches(':').count() == 1 {
        let (address, port) = rest.split_once(':')?;
        (address, Some(port))
    } else {
        (rest, None)
    };
    let port = match port {
        Some(port) => Some(port.parse::<u16>().ok().filter(|p| *p >= 1)?),
        None => None,
    };
    if address.is_empty() || user.is_some_and(str::is_empty) {
        return None;
    }
    Some((user, address, port))
}

/// Converts a `ProxyJump` / `-J` value. `none` explicitly disables jumping.
pub fn from_config_value(value: &str) -> Option<JumpHost> {
    let value = value.trim();
    (!value.is_empty() && !value.eq_ignore_ascii_case("none")).then(|| JumpHost::Spec {
        spec: value.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(label: &str, jump: Option<JumpHost>) -> Host {
        let mut host = Host::new(label, format!("{label}.example"), "me");
        host.jump = jump;
        host
    }

    fn spec(s: &str) -> Option<JumpHost> {
        from_config_value(s)
    }

    fn vault(hosts: Vec<Host>) -> Vault {
        Vault {
            hosts,
            ..Vault::new()
        }
    }

    fn chain(target: &ConnectTarget) -> Vec<String> {
        target
            .jumps
            .iter()
            .map(|h| format!("{}@{}:{}", h.host.username, h.host.hostname, h.host.port))
            .collect()
    }

    #[test]
    fn nested_saved_jumps_are_ordered_from_the_first_hop() {
        let outer = host("outer", None);
        let inner = host("inner", Some(JumpHost::Saved { host_id: outer.id }));
        let target = host("target", Some(JumpHost::Saved { host_id: inner.id }));
        let resolved = resolve_target(&vault(vec![outer, inner]), &[], &target).unwrap();
        assert_eq!(
            chain(&resolved),
            ["me@outer.example:22", "me@inner.example:22"]
        );
        assert_eq!(resolved.hop.host.id, target.id);
    }

    #[test]
    fn spec_uses_aliases_then_literal_addresses() {
        let target = host("t", spec("bastion, admin@10.0.0.9:2200,root@[::1]:23"));
        let resolved = resolve_target(&vault(vec![]), &[host("bastion", None)], &target).unwrap();
        assert_eq!(
            chain(&resolved),
            [
                "me@bastion.example:22",
                "admin@10.0.0.9:2200",
                "root@::1:23"
            ]
        );
    }

    #[test]
    fn loops_and_missing_jumps_are_errors_not_direct_connections() {
        let mut a = host("a", None);
        let b = host("b", Some(JumpHost::Saved { host_id: a.id }));
        a.jump = Some(JumpHost::Saved { host_id: b.id });
        let v = vault(vec![a.clone(), b]);
        assert!(resolve_target(&v, &[], &a).is_err());

        let own = host("self", spec("self"));
        assert!(resolve_target(&vault(vec![own.clone()]), &[], &own).is_err());

        let orphan = host(
            "o",
            Some(JumpHost::Saved {
                host_id: Uuid::new_v4(),
            }),
        );
        assert!(resolve_target(&vault(vec![]), &[], &orphan).is_err());
        for bad in ["a,,b", "@h", "h:0", "h:99999", "[::1"] {
            let target = host("t", spec(bad));
            assert!(
                resolve_target(&vault(vec![]), &[], &target).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn none_disables_jumping() {
        assert_eq!(from_config_value("none"), None);
        assert_eq!(from_config_value(" "), None);
    }
}
