//! Imports hosts from a CSV file using the columns of Termius' import template.

use super::{AuthMethod, Host, Vault};
use anyhow::{Context, Result};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CsvImport {
    pub added: usize,
    /// Hosts already in the vault.
    pub duplicates: usize,
    /// Rows without a usable address or port, or using a protocol other than SSH.
    pub skipped: usize,
}

pub fn import_csv(vault: &mut Vault, data: &[u8]) -> Result<CsvImport> {
    let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .trim(csv::Trim::Headers)
        .from_reader(data);
    let headers = reader.headers().context("Cannot read the CSV header")?;
    let column = |names: &[&str]| {
        headers
            .iter()
            .position(|h| names.iter().any(|n| h.eq_ignore_ascii_case(n)))
    };
    let address = column(&["Hostname/IP", "Hostname", "Address", "Host", "IP"])
        .context("The CSV needs a \"Hostname/IP\" column")?;
    let group = column(&["Groups", "Group"]);
    let label = column(&["Label", "Name", "Alias"]);
    let protocol = column(&["Protocol"]);
    let port = column(&["Port"]);
    let username = column(&["Username", "User"]);
    let password = column(&["Password"]);

    // Parse every row before touching the vault, so a malformed file changes nothing.
    let mut result = CsvImport::default();
    let mut hosts: Vec<Host> = Vec::new();
    let mut groups: Vec<String> = Vec::new();
    for row in reader.records() {
        let row = row.context("The CSV file is malformed")?;
        let raw = |i: Option<usize>| i.and_then(|i| row.get(i)).unwrap_or("");
        let cell = |i| raw(i).trim();
        let port = match cell(port) {
            "" => Some(22),
            value => value.parse::<u16>().ok().filter(|p| *p >= 1),
        };
        let is_ssh = matches!(cell(protocol).to_ascii_lowercase().as_str(), "" | "ssh");
        let hostname = cell(Some(address));
        let (Some(port), true, false) = (port, is_ssh, hostname.is_empty()) else {
            result.skipped += 1;
            continue;
        };
        let username = match cell(username) {
            "" => "root",
            name => name,
        };
        let known = vault.hosts.iter().chain(&hosts).any(|h| {
            h.hostname.eq_ignore_ascii_case(hostname) && h.port == port && h.username == username
        });
        if known {
            result.duplicates += 1;
            continue;
        }
        let label = match cell(label) {
            "" => hostname,
            label => label,
        };
        let mut host = Host::new(label, hostname, username);
        host.port = port;
        // Not trimmed: spaces may be part of a password.
        let password = raw(password);
        if !password.is_empty() {
            host.auth = AuthMethod::Password;
            host.password = Some(password.to_string());
        }
        hosts.push(host);
        groups.push(cell(group).to_string());
    }
    result.added = hosts.len();
    for (mut host, group) in hosts.into_iter().zip(groups) {
        host.group_id = vault.group_named(&group);
        vault.hosts.push(host);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_termius_template_columns() {
        let mut vault = Vault::new();
        vault.hosts.push(Host::new("have", "10.0.0.1", "root"));
        let csv = "\u{feff}Groups,Label,Tags,Hostname/IP,Protocol,Port,Username,Password\n\
            Prod,\"Web, main\",,web.example,ssh,2222,deploy,\" p\"\"w \"\n\
            ,,,10.0.0.1,,,,\n\
            ,old,,10.0.0.2,telnet,23,,\n\
            ,bad,,10.0.0.3,ssh,99999,,\n\
            ,none,,,ssh,22,,\n\
            ,again,,WEB.example,ssh,2222,deploy,\n\
            ,short,,10.0.0.4\n";
        let result = import_csv(&mut vault, csv.as_bytes()).unwrap();
        assert_eq!(
            result,
            CsvImport {
                added: 2,
                duplicates: 2,
                skipped: 3
            }
        );
        let web = &vault.hosts[1];
        assert_eq!((web.label.as_str(), web.port), ("Web, main", 2222));
        assert_eq!(web.password.as_deref(), Some(" p\"w "));
        assert_eq!(web.auth, AuthMethod::Password);
        assert_eq!(vault.group_name(web.group_id), Some("Prod"));
        let short = &vault.hosts[2];
        assert_eq!(short.group_id, None);
        assert_eq!((short.username.as_str(), short.port), ("root", 22));
        assert_eq!(short.auth, AuthMethod::Agent);
    }

    #[test]
    fn unusable_files_leave_the_vault_untouched() {
        for bad in [&b"a,b\n1,2\n"[..], b"", b"Host\nok.example\n\xff\xfe\n"] {
            let mut vault = Vault::new();
            assert!(import_csv(&mut vault, bad).is_err());
            assert!(vault.hosts.is_empty());
        }
    }
}
