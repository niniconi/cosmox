use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "scan_tasks")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: u64,
    pub mode: String,
    pub scope_json: String,
    pub force: bool,
    pub ttl_secs: Option<i64>,
    pub status: String,
    pub stage: String,
    pub current_lid: Option<u64>,
    pub discovered_count: u64,
    pub added_count: u64,
    pub updated_count: u64,
    pub unchanged_count: u64,
    pub removed_count: u64,
    pub scraped_count: u64,
    pub cancel_requested: bool,
    pub started_at: Option<DateTime>,
    pub finished_at: Option<DateTime>,
    pub last_error: Option<String>,
}

impl ActiveModelBehavior for ActiveModel {}
