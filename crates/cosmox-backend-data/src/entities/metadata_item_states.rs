use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "metadata_item_states")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub rid: u64,
    pub status: String,
    pub last_scraped_at: Option<DateTime>,
    pub last_attempt_at: Option<DateTime>,
    pub input_signature: Option<String>,
    pub enrichment_signature: Option<String>,
    pub last_error: Option<String>,
    pub updated_at: DateTime,
}

impl ActiveModelBehavior for ActiveModel {}
