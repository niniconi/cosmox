//! Integration tests for item scrape state, scan tasks and scan_files persistence.

mod common;

use chrono::{Duration, Utc};
use cosmox_backend_data::{
    entities::scan_files,
    services::{
        resource_service::{self, ResourceAddRequest},
        scan_state_service::{self, ItemStateUpdate, ScanMode, item_status, run_status},
        scan_task_service::{self, ScanTaskAddRequest, ScanTaskQueryRequest, ScanTaskScope},
    },
};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

use common::{TestContext, helpers};

#[tokio::test]
async fn item_states_and_scan_tasks_track_lifecycle() {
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

    let request = ScanTaskAddRequest {
        mode: ScanMode::Scan,
        scope: ScanTaskScope::Library { lid },
        force: false,
        ttl_secs: None,
    };
    let task = scan_task_service::create_task_db(&ctx.db, &request, &[lid])
        .await
        .expect("create scan task failed");
    assert_eq!(task.status, run_status::QUEUED);
    assert_eq!(task.started_at, None);
    assert_eq!(task.runs[0].started_at, None);
    assert_eq!(task.runs.len(), 1);
    let run_id = task.runs[0].id;

    assert_eq!(
        scan_task_service::create_task_db(&ctx.db, &request, &[lid])
            .await
            .unwrap_err()
            .to_string(),
        format!("Library '{lid}' already has an active scan.")
    );

    let loaded = scan_task_service::get_task_db(&ctx.db, task.id)
        .await
        .expect("get task failed")
        .expect("task present");
    assert_eq!(loaded.status, run_status::QUEUED);
    assert_eq!(loaded.runs.len(), 1);

    scan_task_service::start_task_db(&ctx.db, task.id)
        .await
        .expect("start task failed");
    scan_task_service::start_run_db(&ctx.db, run_id)
        .await
        .expect("start run failed");
    scan_task_service::finish_run_db(
        &ctx.db,
        run_id,
        run_status::SUCCEEDED,
        &Default::default(),
        None,
    )
    .await
    .expect("finish run failed");
    scan_task_service::finish_task_db(
        &ctx.db,
        task.id,
        run_status::SUCCEEDED,
        &Default::default(),
        None,
    )
    .await
    .expect("finish task failed");

    let loaded = scan_task_service::get_task_db(&ctx.db, task.id)
        .await
        .expect("get finished task failed")
        .expect("task present");
    assert_eq!(loaded.status, run_status::SUCCEEDED);
    assert!(loaded.started_at.is_some());
    assert_eq!(loaded.runs[0].status, run_status::SUCCEEDED);
    assert!(loaded.runs[0].started_at.is_some());

    // A queued task can be cancelled before the worker starts.
    let queued = scan_task_service::create_task_db(&ctx.db, &request, &[lid])
        .await
        .expect("create queued task failed");
    let cancelled = scan_task_service::cancel_task_db(&ctx.db, queued.id)
        .await
        .expect("cancel queued task failed");
    assert_eq!(cancelled.status, run_status::CANCELLED);
    assert_eq!(cancelled.runs[0].status, run_status::CANCELLED);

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
async fn concurrent_task_creation_is_serialized() {
    let ctx = TestContext::new().await;
    let uid = helpers::create_user(&ctx.db, "scan_concurrent_user").await;
    let lid = helpers::create_library(
        &ctx.db,
        "concurrent_lib",
        uid,
        "Anime",
        "cosmox_scan_concurrent",
    )
    .await;
    let request = ScanTaskAddRequest {
        mode: ScanMode::Scan,
        scope: ScanTaskScope::Library { lid },
        force: false,
        ttl_secs: None,
    };

    let lids = [lid];
    let (first, second) = tokio::join!(
        scan_task_service::create_task_db(&ctx.db, &request, &lids),
        scan_task_service::create_task_db(&ctx.db, &request, &lids),
    );
    let results = [first, second];
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    assert!(results.iter().any(|result| matches!(
        result,
        Err(scan_task_service::ScanTaskError::AlreadyRunning(_))
    )));
    if let Some(task) = results.into_iter().find_map(Result::ok) {
        let _ = scan_task_service::cancel_task_db(&ctx.db, task.id).await;
    }
}

#[tokio::test]
async fn query_tasks_honors_sort_by() {
    let ctx = TestContext::new().await;
    let uid = helpers::create_user(&ctx.db, "scan_sort_user").await;
    let lid = helpers::create_library(&ctx.db, "sort_lib", uid, "Anime", "cosmox_scan_sort").await;
    let request = ScanTaskAddRequest {
        mode: ScanMode::Scan,
        scope: ScanTaskScope::Library { lid },
        force: false,
        ttl_secs: None,
    };

    let first = scan_task_service::create_task_db(&ctx.db, &request, &[lid])
        .await
        .expect("create first task");
    scan_task_service::finish_run_db(
        &ctx.db,
        first.runs[0].id,
        run_status::SUCCEEDED,
        &Default::default(),
        None,
    )
    .await
    .expect("finish first run");
    scan_task_service::finish_task_db(
        &ctx.db,
        first.id,
        run_status::SUCCEEDED,
        &Default::default(),
        None,
    )
    .await
    .expect("finish first task");
    let second = scan_task_service::create_task_db(&ctx.db, &request, &[lid])
        .await
        .expect("create second task");
    scan_task_service::finish_run_db(
        &ctx.db,
        second.runs[0].id,
        run_status::SUCCEEDED,
        &Default::default(),
        None,
    )
    .await
    .expect("finish second run");
    scan_task_service::finish_task_db(
        &ctx.db,
        second.id,
        run_status::SUCCEEDED,
        &Default::default(),
        None,
    )
    .await
    .expect("finish second task");

    let mut params = ScanTaskQueryRequest {
        sort: Some("id".into()),
        ..Default::default()
    };
    let (tasks, _) = scan_task_service::query_tasks_db(&ctx.db, &params)
        .await
        .expect("query tasks");
    let ids = tasks.iter().map(|task| task.id).collect::<Vec<_>>();
    assert_eq!(ids, vec![first.id, second.id]);

    params.sort = None;
    params.scope = Some("library".into());
    let (filtered, _) = scan_task_service::query_tasks_db(&ctx.db, &params)
        .await
        .expect("query by scope");
    assert_eq!(filtered.len(), 2);

    params.scope = Some("items".into());
    let (filtered, _) = scan_task_service::query_tasks_db(&ctx.db, &params)
        .await
        .expect("query by items scope");
    assert!(filtered.is_empty());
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
    assert!(rows.iter().all(|r| r.present != 0));

    let a2 = ScanFileObservation::from_url("file:///a.mkv", 150, 30);
    scan_state_service::reconcile_scan_files_db(&ctx.db, lid, 2, &[a2])
        .await
        .expect("second scan_files reconcile");

    let rows = scan_files::Entity::find()
        .filter(scan_files::Column::Lid.eq(lid))
        .all(&ctx.db)
        .await
        .expect("query scan_files 2");
    let present: Vec<_> = rows.iter().filter(|r| r.present != 0).collect();
    assert_eq!(present.len(), 1);
    assert_eq!(present[0].size, 150);
    let absent: Vec<_> = rows.iter().filter(|r| r.present == 0).collect();
    assert_eq!(absent.len(), 1);
    assert_eq!(absent[0].last_seen_scan_id, 2);
}

#[tokio::test]
async fn cancelled_task_is_not_resurrected_by_worker_updates() {
    let ctx = TestContext::new().await;
    let uid = helpers::create_user(&ctx.db, "scan_cancel_guard_user").await;
    let lid = helpers::create_library(
        &ctx.db,
        "cancel_guard_lib",
        uid,
        "Anime",
        "cosmox_scan_cancel_guard",
    )
    .await;
    let request = ScanTaskAddRequest {
        mode: ScanMode::Scan,
        scope: ScanTaskScope::Library { lid },
        force: false,
        ttl_secs: None,
    };
    let task = scan_task_service::create_task_db(&ctx.db, &request, &[lid])
        .await
        .expect("create task");
    let cancelled = scan_task_service::cancel_task_db(&ctx.db, task.id)
        .await
        .expect("cancel queued task");
    assert_eq!(cancelled.status, run_status::CANCELLED);

    // A racing worker must not restart a cancelled task or overwrite its cancelled status.
    let started = scan_task_service::start_task_db(&ctx.db, task.id)
        .await
        .expect("start_task_db");
    assert!(!started);
    let run_started = scan_task_service::start_run_db(&ctx.db, task.runs[0].id)
        .await
        .expect("start_run_db");
    assert!(!run_started);
    scan_task_service::finish_task_db(
        &ctx.db,
        task.id,
        run_status::SUCCEEDED,
        &Default::default(),
        None,
    )
    .await
    .expect("finish_task_db");
    scan_task_service::finish_run_db(
        &ctx.db,
        task.runs[0].id,
        run_status::SUCCEEDED,
        &Default::default(),
        None,
    )
    .await
    .expect("finish_run_db");

    let loaded = scan_task_service::get_task_db(&ctx.db, task.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(loaded.status, run_status::CANCELLED);
    assert_eq!(loaded.runs[0].status, run_status::CANCELLED);
}
