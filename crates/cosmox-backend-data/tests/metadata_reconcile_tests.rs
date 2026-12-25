//! End-to-end persistence tests for metadata hydration, dirty planning and reconcile upsert.

mod common;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use cosmox_api::metadata::{Metadata, MetadataNode, MetadataType};
use cosmox_backend_data::{
    entities::{resources, resources_related_tags},
    services::{
        metadata_reconcile_service::{self, PathMappingMap, PrepareOptions, ReconcileRequest},
        scan_state_service::{self, ScanMode, ScanScope},
    },
};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use url::Url;

use common::{TestContext, helpers};

fn node(
    name: &str,
    mtype: MetadataType,
    url: &str,
    origin_key: &str,
    children: Vec<MetadataNode>,
) -> MetadataNode {
    let mut extend = HashMap::new();
    if !origin_key.is_empty() {
        extend.insert("cosmox:origin_key".into(), origin_key.into());
    }
    Arc::new(Mutex::new(Metadata {
        name: name.into(),
        metadata_type: mtype,
        url: url.into(),
        extend,
        sub_metadatas: children,
        ..Default::default()
    }))
}

fn episode(name: &str, file: &str, ep: &str) -> MetadataNode {
    let n = node(name, MetadataType::File, file, "", vec![]);
    {
        let mut g = n.lock().unwrap();
        g.extend
            .insert("anime-episode:episode_number".into(), ep.into());
        g.file_size = 100;
    }
    n
}

fn sample_candidate(base_handle: u64, include_third: bool, include_second: bool) -> MetadataNode {
    let mut eps = vec![episode("Demo 01.mkv", "file:///anime/demo/01.mkv", "1")];
    if include_second {
        eps.push(episode("Demo 02.mkv", "file:///anime/demo/02.mkv", "2"));
    }
    if include_third {
        eps.push(episode("Demo 03.mkv", "file:///anime/demo/03.mkv", "3"));
    }
    let season = node(
        "Season 1",
        MetadataType::Virtual,
        "",
        "origin://demo/s1",
        eps,
    );
    let series = node(
        "Demo Local",
        MetadataType::Virtual,
        "",
        "origin://demo",
        vec![season],
    );

    let root = node("", MetadataType::Directory, "", "", vec![series]);
    let mut counter = base_handle;
    fn assign(n: &MetadataNode, counter: &mut u64) {
        *counter += 1;
        n.lock().unwrap().rid = *counter;
        let children = n.lock().unwrap().sub_metadatas.clone();
        for c in children {
            assign(&c, counter);
        }
    }
    // Keep root handle = base_handle (not colliding with child handles).
    root.lock().unwrap().rid = base_handle;
    for c in root.lock().unwrap().sub_metadatas.clone() {
        assign(&c, &mut counter);
    }
    root
}

fn first_series(root: &MetadataNode) -> MetadataNode {
    root.lock().unwrap().sub_metadatas[0].clone()
}

fn find_file(root: &MetadataNode, url_suffix: &str) -> MetadataNode {
    let mut stack = vec![root.clone()];
    while let Some(n) = stack.pop() {
        let (url, children) = {
            let g = n.lock().unwrap();
            (g.url.clone(), g.sub_metadatas.clone())
        };
        if url.ends_with(url_suffix) {
            return n;
        }
        stack.extend(children);
    }
    panic!("file not found: {url_suffix}");
}

fn temp_metadata_dir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("cosmox_reconcile_{name}_{}", uuid::Uuid::new_v4()));
    let _ = fs_remove(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn fs_remove(p: &Path) -> std::io::Result<()> {
    std::fs::remove_dir_all(p)
}

async fn count_resources(db: &sea_orm::DatabaseConnection, lid: u64) -> usize {
    resources::Entity::find()
        .filter(resources::Column::Lid.eq(lid))
        .all(db)
        .await
        .unwrap()
        .len()
}

struct RequestOutcome<'a> {
    mode: ScanMode,
    enrichment_signature: &'a str,
    enrich_error: Option<String>,
}

fn make_request(
    lid: u64,
    root: MetadataNode,
    plan: metadata_reconcile_service::PreparedMetadataPlan,
    path_mapping: PathMappingMap,
    tags: metadata_reconcile_service::TagMap,
    outcome: RequestOutcome<'_>,
) -> ReconcileRequest {
    ReconcileRequest {
        lid,
        root,
        mode: outcome.mode,
        scope: ScanScope::Library,
        plan,
        path_mapping,
        tags,
        enrichment_signature: outcome.enrichment_signature.into(),
        enrich_error: outcome.enrich_error,
        cancel_rx: None,
    }
}

#[tokio::test]
async fn repeated_scans_and_target_refresh_never_duplicate_resources() {
    let ctx = TestContext::new().await;
    let uid = helpers::create_user(&ctx.db, "reconcile_user").await;
    let lid = helpers::create_library(
        &ctx.db,
        "reconcile_lib",
        uid,
        "Anime",
        "cosmox_reconcile_src",
    )
    .await;
    let dir = temp_metadata_dir("idem");
    let scraper = "scraper-v1";

    // Run 1: fresh scan with handles starting at 100.
    let root1 = sample_candidate(100, false, true);
    let series_h1 = first_series(&root1).lock().unwrap().rid;
    let opts1 = PrepareOptions {
        mode: ScanMode::Scan,
        target_rids: vec![],
        force: false,
        ttl_secs: None,
        enrichment_signature: scraper.into(),
    };
    let plan1 =
        metadata_reconcile_service::prepare_scan_metadata_db(&ctx.db, &dir, lid, &root1, &opts1)
            .await
            .unwrap();
    assert!(!plan1.dirty_handles.is_empty());
    assert!(plan1.matched_rids.is_empty());

    // Simulate Bangumi enriching the dirty series.
    {
        let s_node = first_series(&root1);
        let mut s = s_node.lock().unwrap();
        s.name = "Demo CN".into();
        s.description = "series summary from provider".into();
        s.extend.insert("anime-bangumi:id".into(), "999".into());
    }
    let mut pm1 = PathMappingMap::new();
    pm1.insert(
        series_h1,
        vec![(
            "cover_file_map_id".into(),
            Url::parse("https://lain.bgm.tv/pic/demo.jpg").unwrap(),
        )],
    );
    let mut tags1 = metadata_reconcile_service::TagMap::new();
    tags1.insert(series_h1, vec![("common".into(), "scifi".into())]);

    let r1 = metadata_reconcile_service::store_reconciled_metadata_at_db(
        &ctx.db,
        &dir,
        make_request(
            lid,
            root1.clone(),
            plan1,
            pm1,
            tags1,
            RequestOutcome {
                mode: ScanMode::Scan,
                enrichment_signature: scraper,
                enrich_error: None,
            },
        ),
    )
    .await
    .unwrap();
    assert!(r1.counts.added > 0);
    let count_after_1 = count_resources(&ctx.db, lid).await;

    let roots_after_1 =
        metadata_reconcile_service::load_committed_roots_db(&ctx.db, &dir, Some(lid), 10)
            .await
            .unwrap();
    assert_eq!(roots_after_1.len(), 1);
    let series_rid = roots_after_1[0].lock().unwrap().rid;
    let ep1_rid = find_file(&roots_after_1[0], "01.mkv").lock().unwrap().rid;
    let ep2_rid = find_file(&roots_after_1[0], "02.mkv").lock().unwrap().rid;

    // Check flat storage and correct lid inside .metadata.
    let series_model = resources::Entity::find_by_id(series_rid)
        .one(&ctx.db)
        .await
        .unwrap()
        .unwrap();
    let snap = metadata_reconcile_service::load_managed_subtree_db(&ctx.db, &dir, &series_model, 4)
        .await
        .unwrap();
    assert_eq!(snap.lock().unwrap().lid, lid);
    assert!(!snap.lock().unwrap().sub_metadatas.is_empty());

    // Run 2: same filesystem, completely different temporary handles (starting at 50_000).
    let root2 = sample_candidate(50_000, false, true);
    let plan2 =
        metadata_reconcile_service::prepare_scan_metadata_db(&ctx.db, &dir, lid, &root2, &opts1)
            .await
            .unwrap();
    assert!(
        plan2.dirty_handles.is_empty(),
        "unchanged items must be clean, got {:?}",
        plan2.dirty_handles
    );
    // Hydration restored prior display name, summary, external ID and cover.
    {
        let s_node = first_series(&root2);
        let s = s_node.lock().unwrap();
        assert_eq!(s.name, "Demo CN");
        assert_eq!(s.description, "series summary from provider");
        assert_eq!(
            s.extend.get("anime-bangumi:id").map(String::as_str),
            Some("999")
        );
        assert!(s.cover_file_map_id.is_some());
    }

    let r2 = metadata_reconcile_service::store_reconciled_metadata_at_db(
        &ctx.db,
        &dir,
        make_request(
            lid,
            root2,
            plan2,
            PathMappingMap::new(),
            metadata_reconcile_service::TagMap::new(),
            RequestOutcome {
                mode: ScanMode::Scan,
                enrichment_signature: scraper,
                enrich_error: None,
            },
        ),
    )
    .await
    .unwrap();
    assert_eq!(r2.counts.added, 0);
    assert_eq!(r2.counts.updated, 0);
    assert!(r2.counts.unchanged > 0);
    assert_eq!(r2.counts.removed, 0);
    assert_eq!(count_resources(&ctx.db, lid).await, count_after_1);

    let roots_after_2 =
        metadata_reconcile_service::load_committed_roots_db(&ctx.db, &dir, Some(lid), 10)
            .await
            .unwrap();
    assert_eq!(roots_after_2.len(), 1);
    assert_eq!(roots_after_2[0].lock().unwrap().rid, series_rid);
    assert_eq!(
        find_file(&roots_after_2[0], "01.mkv").lock().unwrap().rid,
        ep1_rid
    );
    assert_eq!(
        find_file(&roots_after_2[0], "02.mkv").lock().unwrap().rid,
        ep2_rid
    );
    assert_eq!(
        roots_after_2[0].lock().unwrap().description,
        "series summary from provider"
    );
    assert!(roots_after_2[0].lock().unwrap().cover_file_map_id.is_some());

    // Tags must not have been duplicated by second reconcile.
    let tag_links = resources_related_tags::Entity::find()
        .filter(resources_related_tags::Column::Rid.eq(series_rid))
        .all(&ctx.db)
        .await
        .unwrap();
    assert_eq!(tag_links.len(), 1);

    // Run 3: Refresh targeted to series_rid (from committed tree, no filesystem rebuild).
    let roots_for_refresh =
        metadata_reconcile_service::load_committed_roots_db(&ctx.db, &dir, Some(lid), usize::MAX)
            .await
            .unwrap();
    let refresh_root = node("root", MetadataType::Directory, "", "", roots_for_refresh);
    refresh_root.lock().unwrap().rid = 0;
    let known = metadata_reconcile_service::relabel_as_session_handles(&refresh_root);
    let refresh_opts = PrepareOptions {
        mode: ScanMode::Refresh,
        target_rids: vec![series_rid],
        force: false,
        ttl_secs: None,
        enrichment_signature: scraper.into(),
    };
    let plan_refresh = metadata_reconcile_service::prepare_scan_metadata_with_known(
        &ctx.db,
        &dir,
        lid,
        &refresh_root,
        &refresh_opts,
        &known,
    )
    .await
    .unwrap();
    assert!(!plan_refresh.dirty_handles.is_empty());

    // Simulate provider updating dirty series description on the session tree.
    let matched_series_session = plan_refresh
        .matched_rids
        .iter()
        .find(|(_, rid)| **rid == series_rid)
        .map(|(h, _)| *h)
        .unwrap();
    fn find_handle(n: &MetadataNode, h: u64) -> Option<MetadataNode> {
        if n.lock().unwrap().rid == h {
            return Some(n.clone());
        }
        for c in n.lock().unwrap().sub_metadatas.clone() {
            if let Some(found) = find_handle(&c, h) {
                return Some(found);
            }
        }
        None
    }
    find_handle(&refresh_root, matched_series_session)
        .unwrap()
        .lock()
        .unwrap()
        .description = "updated by refresh".into();

    let r3 = metadata_reconcile_service::store_reconciled_metadata_at_db(
        &ctx.db,
        &dir,
        make_request(
            lid,
            refresh_root,
            plan_refresh,
            PathMappingMap::new(),
            metadata_reconcile_service::TagMap::new(),
            RequestOutcome {
                mode: ScanMode::Refresh,
                enrichment_signature: scraper,
                enrich_error: None,
            },
        ),
    )
    .await
    .unwrap();
    assert_eq!(r3.counts.added, 0);
    assert_eq!(r3.counts.removed, 0);
    assert_eq!(count_resources(&ctx.db, lid).await, count_after_1);

    let series_row = resources::Entity::find_by_id(series_rid)
        .one(&ctx.db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        series_row.description.as_deref(),
        Some("updated by refresh")
    );
    // Untargeted sibling fields on children remain intact.
    assert_eq!(
        find_file(&load_roots(&ctx.db, &dir, lid).await[0], "01.mkv")
            .lock()
            .unwrap()
            .name,
        "Demo 01.mkv"
    );

    // Run 4: add episode 03 -> only new episode inserted; existing series/episode rids preserved.
    let root4 = sample_candidate(90_000, true, true);
    let opts4 = PrepareOptions {
        force: false,
        ..opts1.clone()
    };
    let plan4 =
        metadata_reconcile_service::prepare_scan_metadata_db(&ctx.db, &dir, lid, &root4, &opts4)
            .await
            .unwrap();
    assert!(!plan4.dirty_handles.is_empty());
    let r4 = metadata_reconcile_service::store_reconciled_metadata_at_db(
        &ctx.db,
        &dir,
        make_request(
            lid,
            root4,
            plan4,
            PathMappingMap::new(),
            metadata_reconcile_service::TagMap::new(),
            RequestOutcome {
                mode: ScanMode::Scan,
                enrichment_signature: scraper,
                enrich_error: None,
            },
        ),
    )
    .await
    .unwrap();
    assert_eq!(r4.counts.removed, 0);
    let roots4 = load_roots(&ctx.db, &dir, lid).await;
    assert_eq!(roots4.len(), 1);
    assert_eq!(roots4[0].lock().unwrap().rid, series_rid);
    assert_eq!(find_file(&roots4[0], "01.mkv").lock().unwrap().rid, ep1_rid);
    assert_eq!(find_file(&roots4[0], "02.mkv").lock().unwrap().rid, ep2_rid);

    // Run 5: remove episode 02 in full scan -> stale episode removed, others unchanged.
    let root5 = sample_candidate(120_000, true, false);
    let plan5 =
        metadata_reconcile_service::prepare_scan_metadata_db(&ctx.db, &dir, lid, &root5, &opts4)
            .await
            .unwrap();
    let r5 = metadata_reconcile_service::store_reconciled_metadata_at_db(
        &ctx.db,
        &dir,
        make_request(
            lid,
            root5,
            plan5,
            PathMappingMap::new(),
            metadata_reconcile_service::TagMap::new(),
            RequestOutcome {
                mode: ScanMode::Scan,
                enrichment_signature: scraper,
                enrich_error: None,
            },
        ),
    )
    .await
    .unwrap();
    assert_eq!(r5.counts.removed, 1);
    let roots5 = load_roots(&ctx.db, &dir, lid).await;
    assert_eq!(roots5[0].lock().unwrap().rid, series_rid);
    assert_eq!(find_file(&roots5[0], "01.mkv").lock().unwrap().rid, ep1_rid);
    assert!(
        resources::Entity::find_by_id(ep2_rid)
            .one(&ctx.db)
            .await
            .unwrap()
            .is_none()
    );
}

async fn load_roots(db: &sea_orm::DatabaseConnection, dir: &Path, lid: u64) -> Vec<MetadataNode> {
    metadata_reconcile_service::load_committed_roots_db(db, dir, Some(lid), 10)
        .await
        .unwrap()
}

#[tokio::test]
async fn failed_online_scrape_preserves_hydrated_fields_and_marks_retry_state() {
    let ctx = TestContext::new().await;
    let uid = helpers::create_user(&ctx.db, "retry_user").await;
    let lid = helpers::create_library(&ctx.db, "retry_lib", uid, "Anime", "cosmox_retry_src").await;
    let dir = temp_metadata_dir("retry");

    let root1 = sample_candidate(10, false, true);
    let opts1 = PrepareOptions {
        mode: ScanMode::Scan,
        target_rids: vec![],
        force: false,
        ttl_secs: None,
        enrichment_signature: "cfg-1".into(),
    };
    let plan1 =
        metadata_reconcile_service::prepare_scan_metadata_db(&ctx.db, &dir, lid, &root1, &opts1)
            .await
            .unwrap();
    first_series(&root1).lock().unwrap().description = "good old summary".into();
    metadata_reconcile_service::store_reconciled_metadata_at_db(
        &ctx.db,
        &dir,
        make_request(
            lid,
            root1,
            plan1,
            PathMappingMap::new(),
            metadata_reconcile_service::TagMap::new(),
            RequestOutcome {
                mode: ScanMode::Scan,
                enrichment_signature: "cfg-1",
                enrich_error: None,
            },
        ),
    )
    .await
    .unwrap();

    // New config makes item dirty, but online call fails -> fields stay and status is failed.
    let root2 = sample_candidate(70_000, false, true);
    let opts2 = PrepareOptions {
        enrichment_signature: "cfg-2".into(),
        ..opts1.clone()
    };
    let plan2 =
        metadata_reconcile_service::prepare_scan_metadata_db(&ctx.db, &dir, lid, &root2, &opts2)
            .await
            .unwrap();
    assert!(!plan2.dirty_handles.is_empty());
    let count_before = count_resources(&ctx.db, lid).await;
    let report = metadata_reconcile_service::store_reconciled_metadata_at_db(
        &ctx.db,
        &dir,
        make_request(
            lid,
            root2,
            plan2,
            PathMappingMap::new(),
            metadata_reconcile_service::TagMap::new(),
            RequestOutcome {
                mode: ScanMode::Scan,
                enrichment_signature: "cfg-2",
                enrich_error: Some("HTTP 429 rate limited".into()),
            },
        ),
    )
    .await
    .unwrap();
    assert_eq!(report.counts.added, 0);
    assert_eq!(report.counts.removed, 0);
    assert_eq!(count_resources(&ctx.db, lid).await, count_before);
    assert_eq!(
        load_roots(&ctx.db, &dir, lid).await[0]
            .lock()
            .unwrap()
            .description,
        "good old summary"
    );

    // Even with original config restored, failed items stay dirty so they get retried.
    let root3 = sample_candidate(90_000, false, true);
    let plan3 =
        metadata_reconcile_service::prepare_scan_metadata_db(&ctx.db, &dir, lid, &root3, &opts1)
            .await
            .unwrap();
    assert!(
        !plan3.dirty_handles.is_empty(),
        "failed items must be retried"
    );
    let states = scan_state_service::load_item_states_for_library_db(&ctx.db, lid)
        .await
        .unwrap();
    assert!(
        states
            .values()
            .any(|s| s.status == "failed"
                && s.last_error.as_deref() == Some("HTTP 429 rate limited"))
    );
}

#[tokio::test]
async fn cancelled_reconcile_signal_rolls_back_writes() {
    let ctx = TestContext::new().await;
    let uid = helpers::create_user(&ctx.db, "reconcile_cancel_user").await;
    let lid = helpers::create_library(
        &ctx.db,
        "reconcile_cancel_lib",
        uid,
        "Anime",
        "cosmox_reconcile_cancel",
    )
    .await;
    let dir = temp_metadata_dir("cancel_rollback");
    let root = sample_candidate(500, false, true);
    let opts = PrepareOptions {
        mode: ScanMode::Scan,
        target_rids: vec![],
        force: false,
        ttl_secs: None,
        enrichment_signature: "sig".into(),
    };
    let plan =
        metadata_reconcile_service::prepare_scan_metadata_db(&ctx.db, &dir, lid, &root, &opts)
            .await
            .unwrap();
    let before = count_resources(&ctx.db, lid).await;

    let (_tx, rx) = tokio::sync::watch::channel(true);
    let mut req = make_request(
        lid,
        root,
        plan,
        PathMappingMap::new(),
        metadata_reconcile_service::TagMap::new(),
        RequestOutcome {
            mode: ScanMode::Scan,
            enrichment_signature: "sig",
            enrich_error: None,
        },
    );
    req.cancel_rx = Some(rx);
    let err = metadata_reconcile_service::store_reconciled_metadata_at_db(&ctx.db, &dir, req)
        .await
        .expect_err("cancelled signal must abort reconcile");
    assert!(matches!(
        err,
        metadata_reconcile_service::ReconcileError::Cancelled
    ));
    assert_eq!(count_resources(&ctx.db, lid).await, before);
}
