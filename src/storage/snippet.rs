//! Reusable commands.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Snippet {
    pub id: Uuid,
    pub label: String,
    pub command: String,
    pub updated_at: DateTime<Utc>,
}

impl Snippet {
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        self.label.to_lowercase().contains(&query) || self.command.to_lowercase().contains(&query)
    }
}
