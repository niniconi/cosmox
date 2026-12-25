use std::collections::{HashMap, HashSet};

use chrono::{NaiveDateTime, Utc};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, ConnectionTrait, DatabaseConnection,
    EntityTrait, QueryFilter,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::entities::{metadata_item_states, resources, scan_files};

pub mod run_status {
    pub const QUEUED: &str = "queued";
    pub const RUNNING: &str = "running";
    pub const SUCCEEDED: &str = "succeeded";
    pub const PARTIAL_FAILED: &str = "partial_failed";
    pub const FAILED: &str = "failed";
    pub const CANCELLED: &str = "cancelled";
}

pub mod item_status {
    pub const CLEAN: &str = "clean";
    pub const FAILED: &str = "failed";
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanMode {
    /// Walk the filesystem, rebuild local structure and enrich only dirty items.
    Scan,
    /// Enrich already committed items without rebuilding the filesystem tree.
    Refresh,
}

impl ScanMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scan => "scan",
            Self::Refresh => "refresh",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanScope {
    Library,
    Items,
}

impl ScanScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Library => "library",
            Self::Items => "items",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanCounts {
    pub discovered: u64,
    pub added: u64,
    pub updated: u64,
    pub unchanged: u64,
    pub removed: u64,
    pub scraped: u64,
}

impl ScanCounts {}

#[derive(Debug, Clone)]
pub struct ScanFileObservation {
    pub url: String,
    pub url_hash: String,
    pub size: u64,
    pub modified_at: u64,
}

impl ScanFileObservation {
    pub fn from_url(url: &str, size: u64, modified_at: u64) -> Self {
        Self {
            url: url.to_string(),
            url_hash: sha256_hex(url.as_bytes()),
            size,
            modified_at,
        }
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex_lower(&Sha256::digest(bytes))
}

pub fn hash_signature(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    hex_lower(&hasher.finalize())
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Pure dirty check. Returns `None` when an item is clean, or a human/machine readable
/// reason explaining why it should be (re-)scraped. Facts are stored in the DB; dirty
/// itself is derived so TTL expiry and config changes need no eager row rewrite.
pub fn dirty_reason(
    state: Option<&metadata_item_states::Model>,
    input_signature: &str,
    enrichment_signature: &str,
    now: NaiveDateTime,
    ttl_secs: Option<i64>,
    force: bool,
    explicit_refresh: bool,
) -> Option<&'static str> {
    if force {
        return Some("force");
    }
    if explicit_refresh {
        return Some("explicit_target");
    }
    let Some(state) = state else {
        return Some("never_scraped");
    };
    let Some(last_scraped) = state.last_scraped_at else {
        return Some("never_scraped");
    };
    if state.status == item_status::FAILED {
        return Some("previous_failed");
    }
    if state.input_signature.as_deref() != Some(input_signature) {
        return Some("input_changed");
    }
    if state.enrichment_signature.as_deref() != Some(enrichment_signature) {
        return Some("config_or_plugin_changed");
    }
    if let Some(ttl_secs) = ttl_secs
        && ttl_secs >= 0
        && now.signed_duration_since(last_scraped).num_seconds() > ttl_secs
    {
        return Some("ttl_expired");
    }
    None
}

#[derive(Debug, thiserror::Error)]
pub enum ScanStateError {
    #[error("Scan state error: {0}")]
    Internal(String),
}

impl From<sea_orm::DbErr> for ScanStateError {
    fn from(err: sea_orm::DbErr) -> Self {
        Self::Internal(err.to_string())
    }
}

pub async fn load_item_states_for_library_db(
    db: &DatabaseConnection,
    lid: u64,
) -> Result<HashMap<u64, metadata_item_states::Model>, ScanStateError> {
    let library_rids: HashSet<u64> = resources::Entity::find()
        .filter(resources::Column::Lid.eq(lid))
        .all(db)
        .await?
        .into_iter()
        .map(|row| row.rid)
        .collect();
    let rows = metadata_item_states::Entity::find().all(db).await?;
    Ok(rows
        .into_iter()
        .filter(|row| library_rids.contains(&row.rid))
        .map(|row| (row.rid, row))
        .collect())
}

#[derive(Debug, Clone)]
pub struct ItemStateUpdate {
    pub status: String,
    pub input_signature: String,
    pub enrichment_signature: String,
    pub last_error: Option<String>,
    pub succeeded: bool,
}

pub async fn upsert_item_state_db<C: ConnectionTrait>(
    db: &C,
    rid: u64,
    update: &ItemStateUpdate,
) -> Result<(), ScanStateError> {
    let now = Utc::now().naive_utc();
    let existing = metadata_item_states::Entity::find_by_id(rid)
        .one(db)
        .await?;
    match existing {
        Some(row) => {
            let mut model: metadata_item_states::ActiveModel = row.into();
            model.status = Set(update.status.clone());
            if update.succeeded {
                model.last_scraped_at = Set(Some(now));
            }
            model.last_attempt_at = Set(Some(now));
            model.input_signature = Set(Some(update.input_signature.clone()));
            model.enrichment_signature = Set(Some(update.enrichment_signature.clone()));
            model.last_error = Set(update.last_error.clone());
            model.updated_at = Set(now);
            model.update(db).await?;
        }
        None => {
            metadata_item_states::ActiveModel {
                rid: Set(rid),
                status: Set(update.status.clone()),
                last_scraped_at: Set(if update.succeeded { Some(now) } else { None }),
                last_attempt_at: Set(Some(now)),
                input_signature: Set(Some(update.input_signature.clone())),
                enrichment_signature: Set(Some(update.enrichment_signature.clone())),
                last_error: Set(update.last_error.clone()),
                updated_at: Set(now),
            }
            .insert(db)
            .await?;
        }
    }
    Ok(())
}

/// Reconcile `scan_files` for a completed filesystem inventory of `lid`.
pub async fn reconcile_scan_files_db(
    db: &DatabaseConnection,
    lid: u64,
    scan_id: u64,
    observations: &[ScanFileObservation],
) -> Result<(), ScanStateError> {
    let existing = scan_files::Entity::find()
        .filter(scan_files::Column::Lid.eq(lid))
        .all(db)
        .await?;
    let mut by_hash: HashMap<String, scan_files::Model> = existing
        .into_iter()
        .map(|row| (row.url_hash.clone(), row))
        .collect();
    let mut seen = HashSet::with_capacity(observations.len());

    for obs in observations {
        seen.insert(obs.url_hash.clone());
        if let Some(row) = by_hash.remove(&obs.url_hash) {
            let mut model: scan_files::ActiveModel = row.into();
            model.size = Set(obs.size);
            model.modified_at = Set(obs.modified_at);
            model.present = Set(true);
            model.last_seen_scan_id = Set(scan_id);
            model.update(db).await?;
        } else {
            scan_files::ActiveModel {
                lid: Set(lid),
                url_hash: Set(obs.url_hash.clone()),
                size: Set(obs.size),
                modified_at: Set(obs.modified_at),
                present: Set(true),
                last_seen_scan_id: Set(scan_id),
                ..Default::default()
            }
            .insert(db)
            .await?;
        }
    }

    // Only mark files not seen this run as not present; never delete rows here so
    // callers can keep an audit trail.
    for (_, row) in by_hash {
        if !seen.contains(&row.url_hash) && row.present {
            let mut model: scan_files::ActiveModel = row.into();
            model.present = Set(false);
            model.last_seen_scan_id = Set(scan_id);
            model.update(db).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_at(
        last: NaiveDateTime,
        status: &str,
        input: &str,
        scraper: &str,
    ) -> metadata_item_states::Model {
        metadata_item_states::Model {
            rid: 1,
            status: status.into(),
            last_scraped_at: Some(last),
            last_attempt_at: Some(last),
            input_signature: Some(input.into()),
            enrichment_signature: Some(scraper.into()),
            last_error: None,
            updated_at: last,
        }
    }

    #[test]
    fn clean_item_is_not_dirty_until_facts_change() {
        let now = Utc::now().naive_utc();
        let state = state_at(
            now - chrono::Duration::seconds(10),
            item_status::CLEAN,
            "in1",
            "sc1",
        );
        assert_eq!(
            dirty_reason(Some(&state), "in1", "sc1", now, Some(60), false, false),
            None
        );
        assert_eq!(
            dirty_reason(Some(&state), "in2", "sc1", now, Some(60), false, false),
            Some("input_changed")
        );
        assert_eq!(
            dirty_reason(Some(&state), "in1", "sc2", now, Some(60), false, false),
            Some("config_or_plugin_changed")
        );
    }

    #[test]
    fn ttl_and_failed_and_force_override_clean() {
        let now = Utc::now().naive_utc();
        let state = state_at(
            now - chrono::Duration::seconds(100),
            item_status::CLEAN,
            "in1",
            "sc1",
        );
        assert_eq!(
            dirty_reason(Some(&state), "in1", "sc1", now, Some(60), false, false),
            Some("ttl_expired")
        );
        let failed = state_at(now, item_status::FAILED, "in1", "sc1");
        assert_eq!(
            dirty_reason(Some(&failed), "in1", "sc1", now, None, false, false),
            Some("previous_failed")
        );
        assert_eq!(
            dirty_reason(None, "in1", "sc1", now, None, false, false),
            Some("never_scraped")
        );
        assert_eq!(
            dirty_reason(Some(&state), "in1", "sc1", now, None, true, false),
            Some("force")
        );
        assert_eq!(
            dirty_reason(Some(&state), "in1", "sc1", now, None, false, true),
            Some("explicit_target")
        );
    }
}
