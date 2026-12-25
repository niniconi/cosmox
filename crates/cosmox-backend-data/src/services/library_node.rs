//! Persistent library root resources.
//!
//! A library's metadata tree is rooted at one persistent `resources` row
//! (`level = 0`, `parent_rid = NULL`). Top-level scanned metadata nodes point
//! at it through `parent_rid`, so library nodes are regular resources: they can
//! carry tags and a cover and be addressed through the normal resource APIs.

use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, ConnectionTrait, DbErr, EntityTrait,
    QueryFilter,
};

use crate::entities::{libraries, resources};

/// Marker exposed in `origin` on library root metadata nodes.
pub const ORIGIN: &str = "cosmox:library";
/// Prefix of the stable `node_key` used to identify a library root resource.
pub const NODE_KEY_PREFIX: &str = "library:";

pub fn node_key(lid: u64) -> String {
    format!("{NODE_KEY_PREFIX}{lid}")
}

pub fn is_root_key(key: &str) -> bool {
    key.starts_with(NODE_KEY_PREFIX)
}

pub fn is_root_row(row: &resources::Model) -> bool {
    row.node_key.as_deref().is_some_and(is_root_key)
}

/// Find the persistent root resource of a library.
pub async fn find_root_db<C: ConnectionTrait>(
    db: &C,
    lid: u64,
) -> Result<Option<resources::Model>, DbErr> {
    resources::Entity::find()
        .filter(resources::Column::Lid.eq(lid))
        .filter(resources::Column::NodeKey.eq(node_key(lid)))
        .one(db)
        .await
}

/// Ensure the library has a persistent root resource and keep its display fields
/// in sync with the `libraries` row.
pub async fn ensure_root_db<C: ConnectionTrait>(
    db: &C,
    library: &libraries::Model,
) -> Result<resources::Model, DbErr> {
    let name = library
        .name
        .clone()
        .unwrap_or_else(|| format!("Library {}", library.lid));
    let description = library.description.clone();
    let now = Utc::now().naive_utc();

    if let Some(existing) = find_root_db(db, library.lid).await? {
        let name_changed = existing.name.as_deref() != Some(name.as_str());
        let description_changed = existing.description != description;
        if !name_changed && !description_changed {
            return Ok(existing);
        }
        let mut active: resources::ActiveModel = existing.clone().into();
        active.name = Set(Some(name));
        active.description = Set(description);
        active.last_update_datetime = Set(now);
        return active.update(db).await;
    }

    resources::ActiveModel {
        name: Set(Some(name)),
        description: Set(description),
        lid: Set(Some(library.lid)),
        create_datetime: Set(now),
        last_update_datetime: Set(now),
        level: Set(0),
        parent_rid: Set(None),
        node_key: Set(Some(node_key(library.lid))),
        ..Default::default()
    }
    .insert(db)
    .await
}
