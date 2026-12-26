//! Saved port forwarding rules.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ForwardKind {
    /// `-L`: a local port reaches a destination seen from the server.
    Local,
    /// `-R`: a port on the server reaches a destination seen from this computer.
    Remote,
    /// `-D`: a local SOCKS5 proxy whose connections leave from the server.
    Dynamic,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ForwardRule {
    pub id: Uuid,
    pub label: String,
    pub host_id: Uuid,
    pub kind: ForwardKind,
    pub bind_host: String,
    pub bind_port: u16,
    /// Unused by [`ForwardKind::Dynamic`].
    pub target_host: String,
    pub target_port: u16,
    pub updated_at: DateTime<Utc>,
}

impl ForwardRule {
    pub fn summary(&self) -> String {
        let bind = format!("{}:{}", self.bind_host, self.bind_port);
        match self.kind {
            ForwardKind::Dynamic => format!("SOCKS5 {bind}"),
            _ => format!("{bind} → {}:{}", self.target_host, self.target_port),
        }
    }
}

pub fn is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}
