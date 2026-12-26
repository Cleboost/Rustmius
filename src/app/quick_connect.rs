use crate::storage::Host;
use crate::storage::jump::from_config_value;

pub(super) fn parse_quick_connect(input: &str) -> Option<Host> {
    let parts: Vec<&str> = input.split_whitespace().collect();
    let mut target = None;
    let mut port: u16 = 22;
    let mut identity: Option<String> = None;
    let mut login_user: Option<String> = None;
    let mut jump: Option<String> = None;
    let mut i = 0;

    while i < parts.len() {
        let tok = parts[i];
        if tok == "ssh" {
            i += 1;
            continue;
        }
        let take_arg = |flag: &str, idx: &mut usize| -> Option<String> {
            if tok == flag && *idx + 1 < parts.len() {
                let val = parts[*idx + 1].to_string();
                *idx += 2;
                Some(val)
            } else if let Some(rest) = tok.strip_prefix(flag)
                && !rest.is_empty()
            {
                *idx += 1;
                Some(rest.to_string())
            } else {
                None
            }
        };

        if let Some(val) = take_arg("-p", &mut i) {
            if let Ok(p) = val.parse::<u16>()
                && p >= 1
            {
                port = p;
            }
            continue;
        }
        if let Some(val) = take_arg("-i", &mut i) {
            identity = Some(val);
            continue;
        }
        if let Some(val) = take_arg("-l", &mut i) {
            login_user = Some(val);
            continue;
        }
        if let Some(val) = take_arg("-J", &mut i) {
            jump = Some(val);
            continue;
        }
        if matches!(
            tok,
            "-o" | "-F"
                | "-W"
                | "-L"
                | "-R"
                | "-D"
                | "-b"
                | "-c"
                | "-E"
                | "-I"
                | "-m"
                | "-O"
                | "-Q"
                | "-S"
                | "-w"
        ) {
            i += if i + 1 < parts.len() { 2 } else { 1 };
            continue;
        }
        if !tok.starts_with('-') && target.is_none() {
            target = Some(tok);
        }
        i += 1;
    }

    let target = target?;
    let (user, hostname) = match target.split_once('@') {
        Some((u, h)) => (u.to_string(), h.to_string()),
        None => (
            login_user.unwrap_or_else(|| std::env::var("USER").unwrap_or_else(|_| "root".into())),
            target.to_string(),
        ),
    };
    let mut host = Host::new(hostname.clone(), hostname, user);
    host.port = port;
    host.jump = jump.as_deref().and_then(from_config_value);
    if let Some(path) = identity {
        host.auth = crate::storage::AuthMethod::PrivateKey { path };
    }
    Some(host)
}
