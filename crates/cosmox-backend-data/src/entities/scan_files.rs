use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "scan_files")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: u64,
    pub lid: u64,
    pub url_hash: String,
    pub size: u64,
    pub modified_at: u64,
    pub present: bool,
    pub last_seen_scan_id: u64,
}

impl ActiveModelBehavior for ActiveModel {}
