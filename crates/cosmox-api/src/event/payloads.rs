use bincode::{Decode, Encode};

#[derive(Debug, Clone, Encode, Decode)]
pub struct OnMetadataRawTreeReadyEventContext {
    /// library id
    pub lid: u64,
    /// library type
    pub r#type: String,
}

#[derive(Debug, Default, Clone, Encode, Decode, PartialEq)]
pub struct OnMetadataRawTreeReadyEventCond {
    /// library type
    pub r#type: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Encode, Decode)]
pub enum MetadataEnrichMode {
    #[default]
    Scan,
    Refresh,
}

#[derive(Debug, Clone, Encode, Decode)]
pub struct OnMetadataLocalTreeReadyEventContext {
    /// library id
    pub lid: u64,
    /// library type
    pub r#type: String,
    /// Indicates which plugins have already processed this metadata tree.
    pub from_plugins: Vec<String>,
    /// Scan (filesystem rebuild) or Refresh (existing committed items only).
    pub scan_mode: MetadataEnrichMode,
    /// When true, providers must re-fetch dirty targets regardless of local state.
    pub force: bool,
    /// Session node handles (node `rid` values in this event tree) that this run may
    /// modify. Empty means all nodes in the library scope are in scope.
    pub target_handles: Vec<u64>,
    /// Session node handles the host marked dirty and wants providers to scrape.
    /// Clean nodes are pre-hydrated with their previously committed metadata.
    pub dirty_handles: Vec<u64>,
}

#[derive(Debug, Default, Clone, Encode, Decode, PartialEq)]
pub struct OnMetadataLocalTreeReadyEventCond {
    /// library type
    pub r#type: Vec<String>,
    /// Excludes metadata already processed by specific plugins.
    pub exclude_from_plugins: Vec<String>,
}

#[derive(Debug, Clone, Encode, Decode)]
pub struct OnServerErrorEventContext {
    pub errors: Vec<String>,
}

#[derive(Debug, Default, Clone, Encode, Decode, PartialEq)]
pub struct OnServerErrorEventCond {
    pub level: String,
}
