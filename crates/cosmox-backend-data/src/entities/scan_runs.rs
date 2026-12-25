use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "scan_runs")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: u64,
    pub task_id: u64,
    pub lid: u64,
    pub status: String,
    pub stage: String,
    pub discovered_count: u64,
    pub added_count: u64,
    pub updated_count: u64,
    pub unchanged_count: u64,
    pub removed_count: u64,
    pub scraped_count: u64,
    pub started_at: Option<DateTime>,
    pub finished_at: Option<DateTime>,
    pub last_error: Option<String>,
}

impl ActiveModelBehavior for ActiveModel {}
