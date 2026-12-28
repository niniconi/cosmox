use serde::{Deserialize, Serialize};

use crate::protocol::UiDocument;

/// A contribution entry stored in a plugin package (`ui/contributions.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiContributionManifest {
    pub id: String,
    pub slot: String,
    /// Path relative to the plugin package root.
    pub document: String,
    #[serde(default)]
    pub priority: i32,
}

/// A resolved contribution returned by the host to the client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiContributionDocument {
    pub plugin: String,
    pub id: String,
    pub slot: String,
    pub priority: i32,
    pub document: UiDocument,
}
