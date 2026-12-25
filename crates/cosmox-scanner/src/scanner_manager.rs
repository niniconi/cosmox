use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, atomic::AtomicU64},
};

use cosmox_api::{
    event::{
        Event, EventPayload,
        payloads::{
            MetadataEnrichMode, OnMetadataLocalTreeReadyEventCond,
            OnMetadataLocalTreeReadyEventContext, OnMetadataRawTreeReadyEventCond,
            OnMetadataRawTreeReadyEventContext,
        },
    },
    metadata::{Metadata, MetadataNode, MetadataType},
};
use cosmox_backend_data::{
    get_db_connection,
    services::{
        metadata_reconcile_service::{self, PrepareOptions, ReconcileRequest},
        scan_state_service::{self, ScanCounts, ScanMode, ScanScope, run_status},
        scan_task_service::{self, ScanTask, ScanTaskAddRequest},
        scanner_service,
    },
};
use cosmox_configuration::Configuration;
use cosmox_plugin_manager::{
    Resource,
    context::{
        MetadataContext, PathMappingContext, PathMappingContextTemp, TagContext, TagContextTemp,
    },
    plugin_manager::{DispatchOutcome, NotifyReport, PluginManager, bindings_context},
};
use sea_orm::DatabaseConnection;
use url::Url;

pub use cosmox_backend_data::services::scanner_service::{
    ScannerContextInformation, ScannerError, SelectedLibraries,
};

type GeneratedMetadataTree = (MetadataNode, u64);

/// Options controlling how a scan or metadata refresh is executed.
#[derive(Debug, Clone)]
pub struct ScanOptions {
    pub mode: ScanMode,
    pub force: bool,
    pub target_rids: Vec<u64>,
    pub ttl_secs: Option<i64>,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            mode: ScanMode::Scan,
            force: false,
            target_rids: Vec::new(),
            ttl_secs: None,
        }
    }
}

static RUNNING_LIDS: LazyLock<Mutex<HashSet<u64>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

struct LidLockGuard(u64);

impl Drop for LidLockGuard {
    fn drop(&mut self) {
        if let Ok(mut set) = RUNNING_LIDS.lock() {
            set.remove(&self.0);
        }
    }
}

fn acquire_lid_lock(lid: u64) -> Result<LidLockGuard, ScannerError> {
    let mut set = RUNNING_LIDS
        .lock()
        .map_err(|e| ScannerError::InternalError(e.to_string()))?;
    if !set.insert(lid) {
        return Err(ScannerError::AlreadyRunning(format!("library {lid}")));
    }
    Ok(LidLockGuard(lid))
}

/// Create a persistent scan task and execute it in the background.
pub async fn submit_task(request: ScanTaskAddRequest) -> Result<ScanTask, ScannerError> {
    scan_task_service::validate_task_request(&request).map_err(ScannerError::from)?;
    let db = get_db_connection().await;
    let target_lids = scan_task_service::resolve_target_lids_db(db.as_ref(), &request.scope)
        .await
        .map_err(ScannerError::from)?;
    let task = scan_task_service::create_task_db(db.as_ref(), &request, &target_lids)
        .await
        .map_err(ScannerError::from)?;
    let task_id = task.id;
    tokio::spawn(async move {
        if let Err(err) = execute_task(task_id).await {
            log::error!("Scan task {task_id} failed: {err}");
        }
    });
    Ok(task)
}

pub async fn execute_task(task_id: u64) -> Result<(), ScannerError> {
    let db = get_db_connection().await;
    let Some(task) = scan_task_service::get_task_db(db.as_ref(), task_id)
        .await
        .map_err(ScannerError::from)?
    else {
        return Err(ScannerError::NotFound(task_id));
    };
    if task.status != run_status::QUEUED {
        return Ok(());
    }
    if !scan_task_service::start_task_db(db.as_ref(), task_id)
        .await
        .map_err(ScannerError::from)?
    {
        return Ok(());
    }

    let options = ScanOptions {
        mode: task.mode,
        force: task.force,
        target_rids: task.scope.target_rids(),
        ttl_secs: task.ttl_secs,
    };

    let mut run_errors: Vec<String> = Vec::new();
    for run in &task.runs {
        if task_cancelled(db.as_ref(), task_id).await {
            let _ = scan_task_service::finish_run_db(
                db.as_ref(),
                run.id,
                run_status::CANCELLED,
                &ScanCounts::default(),
                Some("cancelled".to_string()),
            )
            .await;
            continue;
        }

        match scan_task_service::start_run_db(db.as_ref(), run.id).await {
            Ok(true) => {}
            Ok(false) => continue,
            Err(err) => {
                log::error!("Failed to start scan run {}: {err}", run.id);
                run_errors.push(format!("lid {}: {err}", run.lid));
                let _ = scan_task_service::finish_run_db(
                    db.as_ref(),
                    run.id,
                    run_status::FAILED,
                    &ScanCounts::default(),
                    Some(err.to_string()),
                )
                .await;
                continue;
            }
        }
        let _ = scan_task_service::update_task_current_lid_db(db.as_ref(), task_id, run.lid).await;

        let context =
            match scanner_service::prepare_context_information(SelectedLibraries::SINGLE(run.lid))
                .await
            {
                Ok(contexts) => match contexts.into_iter().next() {
                    Some(context) => context,
                    None => {
                        let message = format!("library {} not found", run.lid);
                        let _ = scan_task_service::finish_run_db(
                            db.as_ref(),
                            run.id,
                            run_status::FAILED,
                            &ScanCounts::default(),
                            Some(message.clone()),
                        )
                        .await;
                        run_errors.push(format!("lid {}: {message}", run.lid));
                        continue;
                    }
                },
                Err(err) => {
                    let message = err.to_string();
                    let _ = scan_task_service::finish_run_db(
                        db.as_ref(),
                        run.id,
                        run_status::FAILED,
                        &ScanCounts::default(),
                        Some(message.clone()),
                    )
                    .await;
                    run_errors.push(format!("lid {}: {message}", run.lid));
                    continue;
                }
            };

        let _lock = match acquire_lid_lock(run.lid) {
            Ok(lock) => lock,
            Err(err) => {
                let message = err.to_string();
                let _ = scan_task_service::finish_run_db(
                    db.as_ref(),
                    run.id,
                    run_status::FAILED,
                    &ScanCounts::default(),
                    Some(message.clone()),
                )
                .await;
                run_errors.push(format!("lid {}: {message}", run.lid));
                continue;
            }
        };

        match run_body(&context, &options, run.id, task_id).await {
            Ok(outcome) => {
                let (status, last_error) = if outcome.cancelled {
                    (run_status::CANCELLED, Some("cancelled".to_string()))
                } else if let Some(err) = outcome.enrich_error {
                    (run_status::PARTIAL_FAILED, Some(err))
                } else {
                    (run_status::SUCCEEDED, None)
                };
                if status != run_status::CANCELLED
                    && let Some(err) = &last_error
                {
                    run_errors.push(format!("lid {}: {err}", run.lid));
                }
                let _ = scan_task_service::finish_run_db(
                    db.as_ref(),
                    run.id,
                    status,
                    &outcome.counts,
                    last_error,
                )
                .await;
            }
            Err(err) => {
                log::error!("Scan run {} for library {} failed: {err}", run.id, run.lid);
                run_errors.push(format!("lid {}: {err}", run.lid));
                let _ = scan_task_service::finish_run_db(
                    db.as_ref(),
                    run.id,
                    run_status::FAILED,
                    &ScanCounts::default(),
                    Some(err.to_string()),
                )
                .await;
            }
        }
        let _ = scan_task_service::sync_task_progress_db(db.as_ref(), task_id).await;
    }

    let Some(task) = scan_task_service::get_task_db(db.as_ref(), task_id)
        .await
        .map_err(ScannerError::from)?
    else {
        return Ok(());
    };
    let counts = scan_task_service::sum_counts(&task.runs);
    let status = task_status_from_runs(&task.runs, task.cancel_requested);
    let last_error = if status == run_status::CANCELLED {
        Some("cancelled".to_string())
    } else if run_errors.is_empty() {
        None
    } else {
        Some(run_errors.join("; "))
    };
    scan_task_service::finish_task_db(db.as_ref(), task_id, status, &counts, last_error)
        .await
        .map_err(ScannerError::from)?;
    Ok(())
}

fn task_status_from_runs(
    runs: &[cosmox_backend_data::entities::scan_runs::Model],
    cancel_requested: bool,
) -> &'static str {
    let cancelled = cancel_requested || runs.iter().any(|run| run.status == run_status::CANCELLED);
    if cancelled {
        return run_status::CANCELLED;
    }
    let failed = runs
        .iter()
        .filter(|run| {
            !matches!(
                run.status.as_str(),
                run_status::SUCCEEDED | run_status::PARTIAL_FAILED | run_status::CANCELLED
            )
        })
        .count();
    let all_failed = !runs.is_empty()
        && runs.iter().all(|run| {
            matches!(
                run.status.as_str(),
                run_status::FAILED | run_status::QUEUED | run_status::RUNNING
            )
        });
    if failed == 0 {
        run_status::SUCCEEDED
    } else if all_failed {
        run_status::FAILED
    } else {
        run_status::PARTIAL_FAILED
    }
}

async fn task_cancelled(db: &DatabaseConnection, task_id: u64) -> bool {
    scan_task_service::is_cancel_requested_db(db, task_id)
        .await
        .unwrap_or(false)
}

struct CancelWatchGuard {
    abort: tokio::task::AbortHandle,
}

impl Drop for CancelWatchGuard {
    fn drop(&mut self) {
        self.abort.abort();
    }
}

async fn make_cancel_watch(task_id: u64) -> (tokio::sync::watch::Receiver<bool>, CancelWatchGuard) {
    let db = get_db_connection().await;
    let (tx, rx) = tokio::sync::watch::channel(false);
    let handle = tokio::spawn(async move {
        loop {
            if task_cancelled(db.as_ref(), task_id).await {
                let _ = tx.send(true);
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        }
    });
    let abort = handle.abort_handle();
    (rx, CancelWatchGuard { abort })
}

async fn set_stage(db: &DatabaseConnection, task_id: u64, run_id: u64, stage: &str) {
    let _ = scan_task_service::update_run_stage_db(db, run_id, stage).await;
    let _ = scan_task_service::update_task_stage_db(db, task_id, stage).await;
}

struct RunOutcome {
    counts: ScanCounts,
    enrich_error: Option<String>,
    cancelled: bool,
}

fn cancelled_outcome() -> RunOutcome {
    RunOutcome {
        counts: ScanCounts::default(),
        enrich_error: None,
        cancelled: true,
    }
}

fn metadata_dir_path() -> PathBuf {
    PathBuf::from(
        &Configuration::get_global_configuration()
            .cosmox
            .scanner
            .metadata_path,
    )
}

fn refresh_fallback_options(options: &ScanOptions) -> Option<ScanOptions> {
    options.target_rids.is_empty().then(|| ScanOptions {
        mode: ScanMode::Scan,
        force: options.force,
        target_rids: Vec::new(),
        ttl_secs: options.ttl_secs,
    })
}

async fn run_body(
    scanner_context: &Arc<ScannerContextInformation>,
    options: &ScanOptions,
    run_id: u64,
    task_id: u64,
) -> Result<RunOutcome, ScannerError> {
    match options.mode {
        ScanMode::Scan => run_filesystem_scan(scanner_context, options, run_id, task_id).await,
        ScanMode::Refresh => run_committed_refresh(scanner_context, options, run_id, task_id).await,
    }
}

async fn run_filesystem_scan(
    scanner_context: &Arc<ScannerContextInformation>,
    options: &ScanOptions,
    run_id: u64,
    task_id: u64,
) -> Result<RunOutcome, ScannerError> {
    let lid = scanner_context.lid;
    let db = get_db_connection().await;
    let metadata_dir = metadata_dir_path();
    let (cancel_rx, _cancel_guard) = make_cancel_watch(task_id).await;

    set_stage(db.as_ref(), task_id, run_id, "file_walk").await;
    let (metadata, count) = generate_metadata_tree(&scanner_context.library_paths)
        .map_err(|err| ScannerError::InvalidScanPath(format!("scan root error: {err}")))?;
    metadata.lock().unwrap().lid = lid;
    let count = Arc::new(AtomicU64::new(count));

    if task_cancelled(db.as_ref(), task_id).await {
        return Ok(cancelled_outcome());
    }

    let path_mapping = PathMappingContextTemp::default();
    let tag_temp = TagContextTemp::default();

    set_stage(db.as_ref(), task_id, run_id, "normalize").await;
    let raw_event = Arc::new(Event::OnMetadataRawTreeReady(EventPayload::Dispatch {
        cond: OnMetadataRawTreeReadyEventCond {
            r#type: vec![scanner_context.library_type.clone()],
        },
        data: OnMetadataRawTreeReadyEventContext {
            lid,
            r#type: scanner_context.library_type.clone(),
        },
    }));

    let normalize_report = PluginManager::notify_all_with_cancel(
        raw_event,
        |store_mut_ref| {
            let resource_metadata_context: Resource<MetadataContext> =
                bindings_context::HostMetadataHandle::new(store_mut_ref.data_mut()).unwrap();
            let resource_path_mapping_context: Resource<PathMappingContext> =
                bindings_context::HostPathMappingHandle::new(store_mut_ref.data_mut()).unwrap();

            {
                let mut_ref = store_mut_ref
                    .data_mut()
                    .resource_table
                    .get_mut(&resource_metadata_context)
                    .unwrap();
                mut_ref.inner = Some(metadata.clone());
                mut_ref.count = count.clone();
            }
            store_mut_ref
                .data_mut()
                .resource_table
                .get_mut(&resource_path_mapping_context)
                .unwrap()
                .path_mapping_temp = path_mapping.clone();

            bindings_context::EventContext::MetadataReadyContext((
                resource_metadata_context,
                resource_path_mapping_context,
            ))
        },
        Some(cancel_rx.clone()),
    )
    .await
    .map_err(|err| {
        ScannerError::TaskFailed(format!("library {lid}"), format!("normalize: {err}"))
    })?;
    match normalize_stage_outcome(&normalize_report) {
        StageOutcome::Cancelled => return Ok(cancelled_outcome()),
        StageOutcome::Fail(err) => {
            return Err(ScannerError::TaskFailed(
                format!("library {lid}"),
                format!("normalize: {err}"),
            ));
        }
        StageOutcome::Continue => {}
    }

    if task_cancelled(db.as_ref(), task_id).await {
        return Ok(cancelled_outcome());
    }

    set_stage(db.as_ref(), task_id, run_id, "enrich").await;
    let enrichment_signature = PluginManager::enabled_external_plugin_signature();
    let prepare_opts = PrepareOptions {
        mode: ScanMode::Scan,
        target_rids: options.target_rids.clone(),
        force: options.force,
        ttl_secs: options.ttl_secs,
        enrichment_signature: enrichment_signature.clone(),
    };
    let plan = metadata_reconcile_service::prepare_scan_metadata_db(
        db.as_ref(),
        &metadata_dir,
        lid,
        &metadata,
        &prepare_opts,
    )
    .await
    .map_err(|err| ScannerError::InternalError(err.to_string()))?;

    let progress = ScanCounts {
        discovered: plan.input_signatures.len() as u64,
        ..Default::default()
    };
    let _ = scan_task_service::update_run_progress_db(db.as_ref(), run_id, &progress).await;
    let _ = scan_task_service::sync_task_progress_db(db.as_ref(), task_id).await;

    if task_cancelled(db.as_ref(), task_id).await {
        return Ok(cancelled_outcome());
    }

    let enrich_error = if plan.dirty_handles.is_empty() {
        log::info!("Library {lid}: no dirty items, skipping online metadata scrape");
        None
    } else {
        let local_event = build_local_event(
            lid,
            &scanner_context.library_type,
            MetadataEnrichMode::Scan,
            options.force,
            &plan.target_handles,
            &plan.dirty_handles,
        );
        match dispatch_local_event(
            local_event,
            &metadata,
            &count,
            &path_mapping,
            &tag_temp,
            &cancel_rx,
        )
        .await
        {
            Ok(report) => match enrich_stage_outcome(&report) {
                StageOutcome::Cancelled => return Ok(cancelled_outcome()),
                StageOutcome::Fail(err) => Some(err),
                StageOutcome::Continue => None,
            },
            Err(err) => Some(err),
        }
    };

    if task_cancelled(db.as_ref(), task_id).await {
        return Ok(cancelled_outcome());
    }

    let scope = if options.target_rids.is_empty() {
        ScanScope::Library
    } else {
        ScanScope::Items
    };
    set_stage(db.as_ref(), task_id, run_id, "persist").await;
    let path_mapping_map = path_mapping
        .lock()
        .map_err(|e| ScannerError::InternalError(e.to_string()))?
        .clone();
    let tag_map = tag_temp
        .lock()
        .map_err(|e| ScannerError::InternalError(e.to_string()))?
        .clone();

    let report = match metadata_reconcile_service::store_reconciled_metadata_at_db(
        db.as_ref(),
        &metadata_dir,
        ReconcileRequest {
            lid,
            root: metadata.clone(),
            mode: ScanMode::Scan,
            scope,
            plan,
            path_mapping: path_mapping_map,
            tags: tag_map,
            enrichment_signature,
            enrich_error: enrich_error.clone(),
            cancel_rx: Some(cancel_rx.clone()),
        },
    )
    .await
    {
        Ok(report) => report,
        Err(metadata_reconcile_service::ReconcileError::Cancelled) => {
            return Ok(cancelled_outcome());
        }
        Err(err) => return Err(ScannerError::InternalError(err.to_string())),
    };

    for warning in &report.file_warnings {
        log::warn!("metadata storage warning: {warning}");
    }

    if scope == ScanScope::Library {
        let observations = collect_file_observations(&metadata);
        if let Err(err) =
            scan_state_service::reconcile_scan_files_db(db.as_ref(), lid, run_id, &observations)
                .await
        {
            log::warn!("Failed to update scan_files state: {err}");
        }
    }

    let counts = report.counts;

    Ok(RunOutcome {
        counts,
        enrich_error,
        cancelled: false,
    })
}

async fn run_committed_refresh(
    scanner_context: &Arc<ScannerContextInformation>,
    options: &ScanOptions,
    run_id: u64,
    task_id: u64,
) -> Result<RunOutcome, ScannerError> {
    let lid = scanner_context.lid;
    let db = get_db_connection().await;
    let metadata_dir = metadata_dir_path();
    let (cancel_rx, _cancel_guard) = make_cancel_watch(task_id).await;

    set_stage(db.as_ref(), task_id, run_id, "prepare").await;
    let roots = if options.target_rids.is_empty() {
        metadata_reconcile_service::load_committed_roots_db(
            db.as_ref(),
            &metadata_dir,
            Some(lid),
            usize::MAX,
        )
        .await
        .map_err(|err| ScannerError::InternalError(err.to_string()))?
    } else {
        metadata_reconcile_service::load_committed_subtrees_by_rids_db(
            db.as_ref(),
            &metadata_dir,
            lid,
            &options.target_rids,
            usize::MAX,
        )
        .await
        .map_err(|err| ScannerError::InternalError(err.to_string()))?
    };

    if roots.is_empty() {
        if let Some(fallback) = refresh_fallback_options(options) {
            log::info!(
                "Library {lid} has no committed metadata yet; running initial scan instead of refresh"
            );
            return run_filesystem_scan(scanner_context, &fallback, run_id, task_id).await;
        }
        return Err(ScannerError::InvalidConfiguration(
            lid.to_string(),
            "target resource ids were not found in committed metadata".into(),
        ));
    }

    let root = Arc::new(Mutex::new(Metadata::<()> {
        name: "root".to_string(),
        lid,
        metadata_type: MetadataType::Directory,
        sub_metadatas: roots,
        ..Default::default()
    }));
    let known_rids = metadata_reconcile_service::relabel_as_session_handles(&root);

    let enrichment_signature = PluginManager::enabled_external_plugin_signature();
    let prepare_opts = PrepareOptions {
        mode: ScanMode::Refresh,
        target_rids: options.target_rids.clone(),
        force: options.force,
        ttl_secs: options.ttl_secs,
        enrichment_signature: enrichment_signature.clone(),
    };
    let plan = metadata_reconcile_service::prepare_scan_metadata_with_known(
        db.as_ref(),
        &metadata_dir,
        lid,
        &root,
        &prepare_opts,
        &known_rids,
    )
    .await
    .map_err(|err| ScannerError::InternalError(err.to_string()))?;

    let progress = ScanCounts {
        discovered: plan.input_signatures.len() as u64,
        ..Default::default()
    };
    let _ = scan_task_service::update_run_progress_db(db.as_ref(), run_id, &progress).await;
    let _ = scan_task_service::sync_task_progress_db(db.as_ref(), task_id).await;

    if !options.target_rids.is_empty() && plan.target_handles.is_empty() {
        return Err(ScannerError::InvalidConfiguration(
            lid.to_string(),
            "target resource ids were not found in committed metadata".into(),
        ));
    }

    if task_cancelled(db.as_ref(), task_id).await {
        return Ok(cancelled_outcome());
    }

    let path_mapping = PathMappingContextTemp::default();
    let tag_temp = TagContextTemp::default();
    let count = Arc::new(AtomicU64::new(1));

    set_stage(db.as_ref(), task_id, run_id, "enrich").await;
    let enrich_error = if plan.dirty_handles.is_empty() {
        log::info!("Library {lid}: requested refresh scope has no dirty items");
        None
    } else {
        let local_event = build_local_event(
            lid,
            &scanner_context.library_type,
            MetadataEnrichMode::Refresh,
            options.force,
            &plan.target_handles,
            &plan.dirty_handles,
        );
        match dispatch_local_event(
            local_event,
            &root,
            &count,
            &path_mapping,
            &tag_temp,
            &cancel_rx,
        )
        .await
        {
            Ok(report) => match enrich_stage_outcome(&report) {
                StageOutcome::Cancelled => return Ok(cancelled_outcome()),
                StageOutcome::Fail(err) => Some(err),
                StageOutcome::Continue => None,
            },
            Err(err) => Some(err),
        }
    };

    let path_mapping_map = path_mapping
        .lock()
        .map_err(|e| ScannerError::InternalError(e.to_string()))?
        .clone();
    let tag_map = tag_temp
        .lock()
        .map_err(|e| ScannerError::InternalError(e.to_string()))?
        .clone();

    if task_cancelled(db.as_ref(), task_id).await {
        return Ok(cancelled_outcome());
    }

    set_stage(db.as_ref(), task_id, run_id, "persist").await;
    let report = match metadata_reconcile_service::store_reconciled_metadata_at_db(
        db.as_ref(),
        &metadata_dir,
        ReconcileRequest {
            lid,
            root,
            mode: ScanMode::Refresh,
            scope: ScanScope::Items,
            plan,
            path_mapping: path_mapping_map,
            tags: tag_map,
            enrichment_signature,
            enrich_error: enrich_error.clone(),
            cancel_rx: Some(cancel_rx.clone()),
        },
    )
    .await
    {
        Ok(report) => report,
        Err(metadata_reconcile_service::ReconcileError::Cancelled) => {
            return Ok(cancelled_outcome());
        }
        Err(err) => return Err(ScannerError::InternalError(err.to_string())),
    };

    let counts = report.counts;

    Ok(RunOutcome {
        counts,
        enrich_error,
        cancelled: false,
    })
}

fn build_local_event(
    lid: u64,
    library_type: &str,
    scan_mode: MetadataEnrichMode,
    force: bool,
    target_handles: &[u64],
    dirty_handles: &[u64],
) -> Arc<Event> {
    Arc::new(Event::OnMetadataLocalTreeReady(EventPayload::Dispatch {
        cond: OnMetadataLocalTreeReadyEventCond {
            r#type: vec![library_type.to_string()],
            exclude_from_plugins: vec![],
        },
        data: OnMetadataLocalTreeReadyEventContext {
            lid,
            r#type: library_type.to_string(),
            from_plugins: vec![],
            scan_mode,
            force,
            target_handles: target_handles.to_vec(),
            dirty_handles: dirty_handles.to_vec(),
        },
    }))
}

/// What the scanner should do after dispatching a plugin stage.
#[derive(Debug, Clone, PartialEq, Eq)]
enum StageOutcome {
    Continue,
    Fail(String),
    Cancelled,
}

fn normalize_stage_outcome(report: &NotifyReport) -> StageOutcome {
    match report.outcome() {
        DispatchOutcome::Cancelled => StageOutcome::Cancelled,
        DispatchOutcome::Failed { errors } => StageOutcome::Fail(errors.join("; ")),
        DispatchOutcome::Partial { succeeded, errors } => {
            log::warn!(
                "some normalizer plugins failed ({succeeded} succeeded): {}",
                errors.join("; ")
            );
            StageOutcome::Continue
        }
        DispatchOutcome::Completed | DispatchOutcome::NoListeners => StageOutcome::Continue,
    }
}

fn enrich_stage_outcome(report: &NotifyReport) -> StageOutcome {
    match report.outcome() {
        DispatchOutcome::Cancelled => StageOutcome::Cancelled,
        DispatchOutcome::Failed { errors } | DispatchOutcome::Partial { errors, .. } => {
            StageOutcome::Fail(errors.join("; "))
        }
        DispatchOutcome::NoListeners => StageOutcome::Fail(
            "no enabled provider handled LocalTreeReady for dirty items".to_string(),
        ),
        DispatchOutcome::Completed => StageOutcome::Continue,
    }
}

async fn dispatch_local_event(
    event: Arc<Event>,
    root: &MetadataNode,
    count: &Arc<AtomicU64>,
    path_mapping: &PathMappingContextTemp,
    tags: &TagContextTemp,
    cancel_rx: &tokio::sync::watch::Receiver<bool>,
) -> Result<NotifyReport, String> {
    PluginManager::notify_all_with_cancel(
        event,
        |store_mut_ref| {
            let resource_metadata_context: Resource<MetadataContext> =
                bindings_context::HostMetadataHandle::new(store_mut_ref.data_mut()).unwrap();
            let resource_path_mapping_context: Resource<PathMappingContext> =
                bindings_context::HostPathMappingHandle::new(store_mut_ref.data_mut()).unwrap();
            let resource_tag_context: Resource<TagContext> =
                bindings_context::HostTagHandle::new(store_mut_ref.data_mut()).unwrap();

            {
                let mut_ref = store_mut_ref
                    .data_mut()
                    .resource_table
                    .get_mut(&resource_metadata_context)
                    .unwrap();
                mut_ref.inner = Some(root.clone());
                mut_ref.count = count.clone();
            }
            store_mut_ref
                .data_mut()
                .resource_table
                .get_mut(&resource_path_mapping_context)
                .unwrap()
                .path_mapping_temp = path_mapping.clone();
            store_mut_ref
                .data_mut()
                .resource_table
                .get_mut(&resource_tag_context)
                .unwrap()
                .tag_temp = tags.clone();

            bindings_context::EventContext::MetadataLocalReadyContext((
                resource_metadata_context,
                resource_path_mapping_context,
                resource_tag_context,
            ))
        },
        Some(cancel_rx.clone()),
    )
    .await
    .map_err(|err| err.to_string())
}

fn collect_file_observations(root: &MetadataNode) -> Vec<scan_state_service::ScanFileObservation> {
    let mut out = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(node) = stack.pop() {
        let (url, size, children) = {
            let g = node.lock().unwrap();
            (g.url.clone(), g.file_size, g.sub_metadatas.clone())
        };
        if !url.is_empty()
            && let Ok(parsed) = Url::parse(&url)
            && let Ok(local_path) = parsed.to_file_path()
        {
            let mtime = fs::metadata(local_path)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            out.push(scan_state_service::ScanFileObservation::from_url(
                &url, size, mtime,
            ));
        }
        stack.extend(children);
    }
    out
}

pub fn generate_metadata_tree<P>(paths: &[P]) -> Result<GeneratedMetadataTree, std::io::Error>
where
    P: AsRef<Path>,
{
    let mut count: u64 = 1;
    let metadata_tree = Arc::new(Mutex::new(Metadata::default()));

    let mut dirs = paths
        .iter()
        .map(|x| (PathBuf::from(x.as_ref()), metadata_tree.clone()))
        .collect::<Vec<_>>();

    while !dirs.is_empty()
        && let Some((path, parent_metadata)) = dirs.pop()
    {
        let entries = fs::read_dir(path)?;

        for entry in entries {
            if let Ok(entry) = entry
                && let Ok(entry_metadata) = entry.metadata()
            {
                let metadata_type = if entry_metadata.is_file() {
                    MetadataType::File
                } else if entry_metadata.is_dir() {
                    MetadataType::Directory
                } else {
                    MetadataType::default()
                };
                let rid = count;
                let name = entry.file_name().to_str().unwrap_or("Error").to_string();
                let abs_path = fs::canonicalize(entry.path()).unwrap_or_else(|_| entry.path());
                let url = Url::from_file_path(&abs_path)
                    .map(|u| u.to_string())
                    .unwrap_or_else(|_| "file:".to_string() + &abs_path.to_string_lossy());

                let child_metadata = Arc::new(Mutex::new(Metadata::<()> {
                    rid,
                    name,
                    url,
                    file_size: if entry_metadata.is_file() {
                        entry_metadata.len()
                    } else {
                        0
                    },
                    metadata_type,
                    ..Default::default()
                }));
                count += 1;

                parent_metadata
                    .lock()
                    .unwrap()
                    .sub_metadatas
                    .push(child_metadata.clone());

                if entry_metadata.is_dir() {
                    dirs.push((entry.path(), child_metadata.clone()));
                }
            }
        }
    }
    Ok((metadata_tree.clone(), count))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(status: &str) -> cosmox_backend_data::entities::scan_runs::Model {
        cosmox_backend_data::entities::scan_runs::Model {
            id: 1,
            task_id: 1,
            lid: 1,
            status: status.to_string(),
            stage: "done".to_string(),
            discovered_count: 0,
            added_count: 0,
            updated_count: 0,
            unchanged_count: 0,
            removed_count: 0,
            scraped_count: 0,
            started_at: Default::default(),
            finished_at: None,
            last_error: None,
        }
    }

    #[test]
    fn queued_run_is_not_treated_as_task_success() {
        let runs = vec![run(run_status::SUCCEEDED), run(run_status::QUEUED)];
        assert_ne!(task_status_from_runs(&runs, false), run_status::SUCCEEDED);
        assert_eq!(
            task_status_from_runs(&runs, false),
            run_status::PARTIAL_FAILED
        );
    }

    #[test]
    fn all_queued_runs_make_task_failed() {
        let runs = vec![run(run_status::QUEUED), run(run_status::RUNNING)];
        assert_eq!(task_status_from_runs(&runs, false), run_status::FAILED);
    }

    #[test]
    fn refresh_with_target_items_does_not_fall_back_to_scan() {
        let targeted = ScanOptions {
            mode: ScanMode::Refresh,
            force: false,
            target_rids: vec![1],
            ttl_secs: None,
        };
        assert!(refresh_fallback_options(&targeted).is_none());

        let library = ScanOptions {
            mode: ScanMode::Refresh,
            force: false,
            target_rids: Vec::new(),
            ttl_secs: None,
        };
        assert_eq!(
            refresh_fallback_options(&library).unwrap().mode,
            ScanMode::Scan
        );
    }

    #[test]
    fn normalize_stage_tolerates_partial_failures() {
        let partial = NotifyReport {
            succeeded: 1,
            errors: vec!["plugin b failed".to_string()],
            cancelled: false,
        };
        assert_eq!(normalize_stage_outcome(&partial), StageOutcome::Continue);

        let failed = NotifyReport {
            succeeded: 0,
            errors: vec!["plugin a failed".to_string()],
            cancelled: false,
        };
        assert!(matches!(
            normalize_stage_outcome(&failed),
            StageOutcome::Fail(_)
        ));

        let cancelled = NotifyReport {
            succeeded: 0,
            errors: vec![],
            cancelled: true,
        };
        assert_eq!(normalize_stage_outcome(&cancelled), StageOutcome::Cancelled);
    }

    #[test]
    fn enrich_stage_marks_provider_failures_for_retry() {
        let partial = NotifyReport {
            succeeded: 1,
            errors: vec!["bangumi timeout".to_string()],
            cancelled: false,
        };
        assert!(matches!(
            enrich_stage_outcome(&partial),
            StageOutcome::Fail(_)
        ));

        let no_listener = NotifyReport {
            succeeded: 0,
            errors: vec![],
            cancelled: false,
        };
        assert!(matches!(
            enrich_stage_outcome(&no_listener),
            StageOutcome::Fail(_)
        ));

        let completed = NotifyReport {
            succeeded: 1,
            errors: vec![],
            cancelled: false,
        };
        assert_eq!(enrich_stage_outcome(&completed), StageOutcome::Continue);

        let cancelled = NotifyReport {
            succeeded: 0,
            errors: vec![],
            cancelled: true,
        };
        assert_eq!(enrich_stage_outcome(&cancelled), StageOutcome::Cancelled);
    }

    #[test]
    fn generate_metadata_tree_from_cosmox_api_directory() {
        let (metadata, _) = generate_metadata_tree(&["tests/data/library1"]).unwrap();
        assert!(!metadata.lock().unwrap().sub_metadatas.is_empty());
    }
}
