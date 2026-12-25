//! Integration tests for library nodes in the metadata root query.

mod common;

use std::{path::PathBuf, sync::Arc};

use chrono::Utc;
use cosmox_backend_data::{
    entities::resources,
    services::{
        library_node,
        metadata_service::{self, MetadataQueryKey, MetadataQueryRequest},
    },
};
use sea_orm::{ActiveModelTrait, ActiveValue::Set, EntityTrait};

use common::{TestContext, helpers};

async fn library_root_rid(db: &sea_orm::DatabaseConnection, lid: u64) -> u64 {
    library_node::find_root_db(db, lid)
        .await
        .expect("query library root")
        .expect("library root resource")
        .rid
}

async fn add_root_resource(
    db: &sea_orm::DatabaseConnection,
    lid: u64,
    name: &str,
    node_key: &str,
) -> u64 {
    let now = Utc::now().naive_utc();
    let parent_rid = library_root_rid(db, lid).await;
    resources::ActiveModel {
        name: Set(Some(name.into())),
        lid: Set(Some(lid)),
        create_datetime: Set(now),
        last_update_datetime: Set(now),
        level: Set(1),
        parent_rid: Set(Some(parent_rid)),
        node_key: Set(Some(node_key.into())),
        ..Default::default()
    }
    .insert(db)
    .await
    .expect("insert resource")
    .rid
}

fn temp_metadata_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "cosmox_metadata_root_{}_{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn root_exposes_library_nodes_and_lid_filters() {
    let ctx = TestContext::new().await;
    let uid = helpers::create_user(&ctx.db, "metadata_root_user").await;
    let lid_a = helpers::create_library(&ctx.db, "LibA", uid, "Anime", "cosmox_meta_root").await;
    let lid_b = helpers::create_library(&ctx.db, "LibB", uid, "Anime", "cosmox_meta_root").await;
    let a1 = add_root_resource(&ctx.db, lid_a, "Series A", "origin:a").await;
    let b1 = add_root_resource(&ctx.db, lid_b, "Series B", "origin:b").await;
    let dir = temp_metadata_dir();

    // Global root: root -> library nodes -> top-level metadata nodes.
    let root = metadata_service::query_metadata_db(
        &ctx.db,
        &dir,
        Arc::new(MetadataQueryRequest {
            root: MetadataQueryKey::Root,
            depth: 2,
            lid: None,
        }),
    )
    .await
    .expect("query root");
    let root_a_rid = library_root_rid(&ctx.db, lid_a).await;
    let root_b_rid = library_root_rid(&ctx.db, lid_b).await;
    {
        let root_guard = root.lock().unwrap();
        assert_eq!(root_guard.name, "root");
        assert_eq!(root_guard.sub_metadatas.len(), 2);
        let library_nodes = root_guard
            .sub_metadatas
            .iter()
            .map(|node| node.lock().unwrap().clone())
            .collect::<Vec<_>>();
        let lib_a = library_nodes
            .iter()
            .find(|node| node.lid == lid_a)
            .expect("library A node");
        assert_eq!(lib_a.name, "LibA");
        assert_eq!(lib_a.origin, metadata_service::LIBRARY_NODE_ORIGIN);
        assert_eq!(lib_a.rid, root_a_rid);
        assert_eq!(lib_a.sub_metadatas.len(), 1);
        assert_eq!(lib_a.sub_metadatas[0].lock().unwrap().rid, a1);

        let lib_b = library_nodes
            .iter()
            .find(|node| node.lid == lid_b)
            .expect("library B node");
        assert_eq!(lib_b.name, "LibB");
        assert_eq!(lib_b.sub_metadatas.len(), 1);
        assert_eq!(lib_b.sub_metadatas[0].lock().unwrap().rid, b1);
    }

    // Root with lid returns that library node directly.
    let filtered = metadata_service::query_metadata_db(
        &ctx.db,
        &dir,
        Arc::new(MetadataQueryRequest {
            root: MetadataQueryKey::Root,
            depth: 1,
            lid: Some(lid_b),
        }),
    )
    .await
    .expect("query library root");
    {
        let node = filtered.lock().unwrap();
        assert_eq!(node.lid, lid_b);
        assert_eq!(node.rid, root_b_rid);
        assert_eq!(node.sub_metadatas.len(), 1);
        assert_eq!(node.sub_metadatas[0].lock().unwrap().rid, b1);
    }

    // The library root resource resolves through the normal node query.
    let by_id = metadata_service::query_metadata_db(
        &ctx.db,
        &dir,
        Arc::new(MetadataQueryRequest {
            root: MetadataQueryKey::Id(root_a_rid),
            depth: 1,
            lid: None,
        }),
    )
    .await
    .expect("query library node by resource rid");
    assert_eq!(by_id.lock().unwrap().lid, lid_a);
    assert_eq!(by_id.lock().unwrap().rid, root_a_rid);
    assert_eq!(
        by_id.lock().unwrap().origin,
        metadata_service::LIBRARY_NODE_ORIGIN
    );

    // Library roots are real resources with level 0 and no parent.
    let root_row = resources::Entity::find_by_id(root_a_rid)
        .one(&ctx.db)
        .await
        .expect("query root row")
        .expect("library root row");
    assert_eq!(root_row.level, 0);
    assert_eq!(root_row.parent_rid, None);
    assert_eq!(root_row.node_key, Some(library_node::node_key(lid_a)));

    // Depth 1 on the global root stops at the library layer.
    let shallow = metadata_service::query_metadata_db(
        &ctx.db,
        &dir,
        Arc::new(MetadataQueryRequest {
            root: MetadataQueryKey::Root,
            depth: 1,
            lid: None,
        }),
    )
    .await
    .expect("query shallow root");
    let shallow_guard = shallow.lock().unwrap();
    assert_eq!(shallow_guard.sub_metadatas.len(), 2);
    assert!(
        shallow_guard.sub_metadatas.iter().all(|node| node
            .lock()
            .unwrap()
            .sub_metadatas
            .is_empty())
    );
}
