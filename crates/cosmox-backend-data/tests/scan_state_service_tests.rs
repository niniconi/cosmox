//! Integration tests for item scrape state and scan_files persistence.

mod common;

use chrono::{Duration, Utc};
use cosmox_backend_data::{
    entities::scan_files,
    services::{
        resource_service::{self, ResourceAddRequest},
        scan_state_service::{self, ItemStateUpdate, item_status},
    },
};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

use common::{TestContext, helpers};

#[tokio::test]
async fn item_states_track_dirty_transitions() {
    let ctx = TestContext::new().await;
    let uid = helpers::create_user(&ctx.db, "scan_state_user").await;
    let lid =
        helpers::create_library(&ctx.db, "state_lib", uid, "Anime", "cosmox_scan_state").await;

    let rid = resource_service::add_resource_db(
        &ctx.db,
        ResourceAddRequest {
            name: "Demo".into(),
            lid,
            description: None,
            level: 1,
        },
    )
    .await
    .expect("create resource failed");

    let update = ItemStateUpdate {
        status: item_status::CLEAN.into(),
        input_signature: "input-v1".into(),
        enrichment_signature: "cfg-v1".into(),
        last_error: None,
        succeeded: true,
    };
    scan_state_service::upsert_item_state_db(&ctx.db, rid, &update)
        .await
        .expect("upsert state failed");

    let states = scan_state_service::load_item_states_for_library_db(&ctx.db, lid)
        .await
        .expect("load states failed");
    let state = states.get(&rid).expect("state present");
    let now = Utc::now().naive_utc();
    assert_eq!(
        scan_state_service::dirty_reason(
            Some(state),
            "input-v1",
            "cfg-v1",
            now,
            Some(3600),
            false,
            false
        ),
        None
    );
    assert_eq!(
        scan_state_service::dirty_reason(
            Some(state),
            "input-v2",
            "cfg-v1",
            now,
            Some(3600),
            false,
            false
        ),
        Some("input_changed")
    );

    // Mark failed -> dirty on next scan, and clear error when clean again.
    let failed = ItemStateUpdate {
        status: item_status::FAILED.into(),
        input_signature: "input-v1".into(),
        enrichment_signature: "cfg-v1".into(),
        last_error: Some("timeout".into()),
        succeeded: false,
    };
    scan_state_service::upsert_item_state_db(&ctx.db, rid, &failed)
        .await
        .expect("mark failed");
    let state = &scan_state_service::load_item_states_for_library_db(&ctx.db, lid)
        .await
        .unwrap()[&rid];
    assert_eq!(state.status, item_status::FAILED);
    assert!(state.last_error.as_deref() == Some("timeout"));
    assert_eq!(
        scan_state_service::dirty_reason(
            Some(state),
            "input-v1",
            "cfg-v1",
            now + Duration::seconds(1),
            None,
            false,
            false
        ),
        Some("previous_failed")
    );

    // Foreign-key cascade on resources removes state rows when resource is deleted.
    resource_service::delete_resource_db(&ctx.db, rid)
        .await
        .expect("delete resource");
    assert!(
        scan_state_service::load_item_states_for_library_db(&ctx.db, lid)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn scan_files_reconcile_tracks_presence() {
    use scan_state_service::ScanFileObservation;

    let ctx = TestContext::new().await;
    let uid = helpers::create_user(&ctx.db, "scan_files_user").await;
    let lid =
        helpers::create_library(&ctx.db, "scan_files_lib", uid, "Anime", "cosmox_scan_files").await;

    let a = ScanFileObservation::from_url("file:///a.mkv", 100, 10);
    let b = ScanFileObservation::from_url("file:///b.mkv", 200, 20);
    scan_state_service::reconcile_scan_files_db(&ctx.db, lid, 1, &[a, b])
        .await
        .expect("initial scan_files reconcile");

    let rows = scan_files::Entity::find()
        .filter(scan_files::Column::Lid.eq(lid))
        .all(&ctx.db)
        .await
        .expect("query scan_files");
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.present));

    let a2 = ScanFileObservation::from_url("file:///a.mkv", 150, 30);
    scan_state_service::reconcile_scan_files_db(&ctx.db, lid, 2, &[a2])
        .await
        .expect("second scan_files reconcile");

    let rows = scan_files::Entity::find()
        .filter(scan_files::Column::Lid.eq(lid))
        .all(&ctx.db)
        .await
        .expect("query scan_files 2");
    let present: Vec<_> = rows.iter().filter(|r| r.present).collect();
    assert_eq!(present.len(), 1);
    assert_eq!(present[0].size, 150);
    let absent: Vec<_> = rows.iter().filter(|r| !r.present).collect();
    assert_eq!(absent.len(), 1);
    assert_eq!(absent[0].last_seen_scan_id, 2);
}
