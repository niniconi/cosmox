use std::{
    collections::{HashMap, HashSet},
    str::FromStr,
};

use chrono::{NaiveDateTime, Utc};
use common::message::Pagination;
use cosmox_macros::page_helper;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait, Order,
    PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, TransactionTrait, sea_query::Expr,
};
use serde::{Deserialize, Serialize};

use crate::{
    entities::{libraries, resources, scan_runs, scan_tasks},
    services::scan_state_service::{ScanCounts, ScanMode, run_status},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ScanTaskScope {
    All,
    Library { lid: u64 },
    Libraries { lids: Vec<u64> },
    Items { lid: u64, rids: Vec<u64> },
}

impl ScanTaskScope {
    pub fn target_rids(&self) -> Vec<u64> {
        match self {
            Self::Items { rids, .. } => rids.clone(),
            _ => Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanTaskAddRequest {
    pub mode: ScanMode,
    pub scope: ScanTaskScope,
    #[serde(default)]
    pub force: bool,
    #[serde(default)]
    pub ttl_secs: Option<i64>,
}

impl Default for ScanTaskAddRequest {
    fn default() -> Self {
        Self {
            mode: ScanMode::Scan,
            scope: ScanTaskScope::All,
            force: false,
            ttl_secs: None,
        }
    }
}

#[page_helper]
#[derive(Debug, Clone, Deserialize)]
pub struct ScanTaskQueryRequest {
    pub lid: Option<u64>,
    pub status: Option<String>,
    pub mode: Option<ScanMode>,
    pub scope: Option<String>,
}

impl Default for ScanTaskQueryRequest {
    fn default() -> Self {
        Self {
            lid: None,
            status: None,
            mode: None,
            scope: None,
            sort: None,
            page: None,
            page_size: common::default_constants::default_page_size(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanTask {
    pub id: u64,
    pub mode: ScanMode,
    pub scope: ScanTaskScope,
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
    pub started_at: Option<NaiveDateTime>,
    pub finished_at: Option<NaiveDateTime>,
    pub last_error: Option<String>,
    pub runs: Vec<scan_runs::Model>,
}

#[derive(Debug, thiserror::Error)]
pub enum ScanTaskError {
    #[error("Library '{0}' already has an active scan.")]
    AlreadyRunning(u64),
    #[error("Library '{0}' not found.")]
    LibraryNotFound(u64),
    #[error("Scan task '{0}' not found.")]
    NotFound(u64),
    #[error("Invalid scan task: {0}")]
    Invalid(String),
    #[error("Scan task state error: {0}")]
    Internal(String),
}

impl From<sea_orm::DbErr> for ScanTaskError {
    fn from(err: sea_orm::DbErr) -> Self {
        Self::Internal(err.to_string())
    }
}

pub fn validate_task_request(request: &ScanTaskAddRequest) -> Result<(), ScanTaskError> {
    match (&request.mode, &request.scope) {
        (ScanMode::Scan, ScanTaskScope::Items { .. }) => Err(ScanTaskError::Invalid(
            "scan mode does not support items scope".into(),
        )),
        (_, ScanTaskScope::Items { rids, .. }) if rids.is_empty() => Err(ScanTaskError::Invalid(
            "items scope requires at least one resource id".into(),
        )),
        (_, ScanTaskScope::Libraries { lids }) if lids.is_empty() => Err(ScanTaskError::Invalid(
            "libraries scope requires at least one library id".into(),
        )),
        _ => Ok(()),
    }
}

async fn ensure_library(db: &DatabaseConnection, lid: u64) -> Result<(), ScanTaskError> {
    if libraries::Entity::find_by_id(lid).one(db).await?.is_none() {
        return Err(ScanTaskError::LibraryNotFound(lid));
    }
    Ok(())
}

pub async fn resolve_target_lids_db(
    db: &DatabaseConnection,
    scope: &ScanTaskScope,
) -> Result<Vec<u64>, ScanTaskError> {
    match scope {
        ScanTaskScope::All => {
            let lids: Vec<u64> = libraries::Entity::find()
                .order_by_asc(libraries::Column::Lid)
                .all(db)
                .await?
                .into_iter()
                .map(|library| library.lid)
                .collect();
            if lids.is_empty() {
                return Err(ScanTaskError::Invalid(
                    "no libraries configured for an all-libraries task".into(),
                ));
            }
            Ok(lids)
        }
        ScanTaskScope::Library { lid } => {
            ensure_library(db, *lid).await?;
            Ok(vec![*lid])
        }
        ScanTaskScope::Libraries { lids } => {
            let mut unique = HashSet::new();
            let mut ordered = Vec::with_capacity(lids.len());
            for lid in lids {
                if unique.insert(*lid) {
                    ensure_library(db, *lid).await?;
                    ordered.push(*lid);
                }
            }
            Ok(ordered)
        }
        ScanTaskScope::Items { lid, rids } => {
            ensure_library(db, *lid).await?;
            let unique: HashSet<u64> = rids.iter().copied().collect();
            let found: HashSet<u64> = resources::Entity::find()
                .filter(resources::Column::Lid.eq(*lid))
                .filter(resources::Column::Rid.is_in(unique.iter().copied()))
                .all(db)
                .await?
                .into_iter()
                .map(|resource| resource.rid)
                .collect();
            if let Some(missing) = unique.iter().find(|rid| !found.contains(rid)) {
                return Err(ScanTaskError::Invalid(format!(
                    "target resource {missing} not found in library {lid}"
                )));
            }
            Ok(vec![*lid])
        }
    }
}

fn scope_from_task(task: &scan_tasks::Model) -> Result<ScanTaskScope, ScanTaskError> {
    serde_json::from_str(&task.scope_json).map_err(|err| {
        ScanTaskError::Internal(format!("task {} has invalid scope_json: {err}", task.id))
    })
}

fn mode_from_task(task: &scan_tasks::Model) -> Result<ScanMode, ScanTaskError> {
    match task.mode.as_str() {
        "scan" => Ok(ScanMode::Scan),
        "refresh" => Ok(ScanMode::Refresh),
        other => Err(ScanTaskError::Internal(format!(
            "task {} has invalid mode '{other}'",
            task.id
        ))),
    }
}

fn task_dto(
    task: scan_tasks::Model,
    runs: Vec<scan_runs::Model>,
) -> Result<ScanTask, ScanTaskError> {
    Ok(ScanTask {
        id: task.id,
        mode: mode_from_task(&task)?,
        scope: scope_from_task(&task)?,
        force: task.force != 0,
        ttl_secs: task.ttl_secs,
        status: task.status,
        stage: task.stage,
        current_lid: task.current_lid,
        discovered_count: task.discovered_count,
        added_count: task.added_count,
        updated_count: task.updated_count,
        unchanged_count: task.unchanged_count,
        removed_count: task.removed_count,
        scraped_count: task.scraped_count,
        cancel_requested: task.cancel_requested != 0,
        started_at: task.started_at,
        finished_at: task.finished_at,
        last_error: task.last_error,
        runs,
    })
}

pub async fn create_task_db(
    db: &DatabaseConnection,
    request: &ScanTaskAddRequest,
    target_lids: &[u64],
) -> Result<ScanTask, ScanTaskError> {
    validate_task_request(request)?;
    if target_lids.is_empty() {
        return Err(ScanTaskError::Invalid(
            "task must target at least one library".into(),
        ));
    }

    let txn = db.begin().await?;

    let locked_libraries = libraries::Entity::find()
        .filter(libraries::Column::Lid.is_in(target_lids.iter().copied()))
        .order_by_asc(libraries::Column::Lid)
        .lock_exclusive()
        .all(&txn)
        .await?;
    let locked_lids: HashSet<u64> = locked_libraries.iter().map(|library| library.lid).collect();
    if let Some(missing) = target_lids.iter().find(|lid| !locked_lids.contains(lid)) {
        return Err(ScanTaskError::LibraryNotFound(*missing));
    }

    let active = scan_runs::Entity::find()
        .filter(scan_runs::Column::Lid.is_in(target_lids.iter().copied()))
        .filter(scan_runs::Column::Status.is_in([run_status::QUEUED, run_status::RUNNING]))
        .one(&txn)
        .await?;
    if let Some(run) = active {
        return Err(ScanTaskError::AlreadyRunning(run.lid));
    }

    let scope_json = serde_json::to_string(&request.scope)
        .map_err(|err| ScanTaskError::Internal(err.to_string()))?;
    let task = scan_tasks::ActiveModel {
        mode: Set(request.mode.as_str().to_string()),
        scope_json: Set(scope_json),
        force: Set(request.force as i8),
        ttl_secs: Set(request.ttl_secs),
        status: Set(run_status::QUEUED.to_string()),
        stage: Set("queued".to_string()),
        cancel_requested: Set(0),
        started_at: Set(None),
        ..Default::default()
    }
    .insert(&txn)
    .await?;

    let mut runs = Vec::with_capacity(target_lids.len());
    for lid in target_lids {
        let run = scan_runs::ActiveModel {
            task_id: Set(task.id),
            lid: Set(*lid),
            status: Set(run_status::QUEUED.to_string()),
            stage: Set("queued".to_string()),
            started_at: Set(None),
            ..Default::default()
        }
        .insert(&txn)
        .await?;
        runs.push(run);
    }

    txn.commit().await?;
    task_dto(task, runs)
}

pub async fn get_task_db(
    db: &DatabaseConnection,
    task_id: u64,
) -> Result<Option<ScanTask>, ScanTaskError> {
    let Some(task) = scan_tasks::Entity::find_by_id(task_id).one(db).await? else {
        return Ok(None);
    };
    let runs = scan_runs::Entity::find()
        .filter(scan_runs::Column::TaskId.eq(task_id))
        .order_by_asc(scan_runs::Column::Id)
        .all(db)
        .await?;
    Ok(Some(task_dto(task, runs)?))
}

pub async fn query_tasks_db(
    db: &DatabaseConnection,
    params: &ScanTaskQueryRequest,
) -> Result<(Vec<ScanTask>, Pagination), ScanTaskError> {
    let mut select = scan_tasks::Entity::find();
    if let Some(sort) = &params.sort
        && let Ok(column) = scan_tasks::Column::from_str(sort)
    {
        select = select.order_by(column, Order::Asc);
    } else {
        select = select.order_by_desc(scan_tasks::Column::Id);
    }

    if let Some(status) = &params.status {
        select = select.filter(scan_tasks::Column::Status.eq(status));
    }
    if let Some(mode) = params.mode {
        select = select.filter(scan_tasks::Column::Mode.eq(mode.as_str()));
    }
    if let Some(scope) = &params.scope {
        select = select.filter(Expr::cust_with_values(
            "JSON_UNQUOTE(JSON_EXTRACT(scope_json, '$.type')) = ?",
            [scope.clone()],
        ));
    }
    if let Some(lid) = params.lid {
        let task_ids: HashSet<u64> = scan_runs::Entity::find()
            .filter(scan_runs::Column::Lid.eq(lid))
            .all(db)
            .await?
            .into_iter()
            .map(|run| run.task_id)
            .collect();
        if task_ids.is_empty() {
            return Ok((Vec::new(), Pagination::new(0, params.page_size, 0, "")));
        }
        select = select.filter(scan_tasks::Column::Id.is_in(task_ids));
    }

    let page = params.page.unwrap_or(0);
    let paginator = select.paginate(db, params.page_size);
    let total = paginator.num_items().await?;
    let pagination = Pagination::new(total, params.page_size, paginator.cur_page(), "");
    let tasks = paginator.fetch_page(page).await?;

    let task_ids: Vec<u64> = tasks.iter().map(|task| task.id).collect();
    let mut runs_by_task: HashMap<u64, Vec<scan_runs::Model>> = HashMap::new();
    if !task_ids.is_empty() {
        let runs = scan_runs::Entity::find()
            .filter(scan_runs::Column::TaskId.is_in(task_ids))
            .order_by_asc(scan_runs::Column::Id)
            .all(db)
            .await?;
        for run in runs {
            runs_by_task.entry(run.task_id).or_default().push(run);
        }
    }

    let result = tasks
        .into_iter()
        .map(|task| {
            let runs = runs_by_task.remove(&task.id).unwrap_or_default();
            task_dto(task, runs)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((result, pagination))
}

pub async fn start_task_db(db: &DatabaseConnection, task_id: u64) -> Result<bool, ScanTaskError> {
    let res = scan_tasks::Entity::update_many()
        .col_expr(scan_tasks::Column::Status, Expr::value(run_status::RUNNING))
        .col_expr(scan_tasks::Column::Stage, Expr::value("prepare"))
        .col_expr(
            scan_tasks::Column::StartedAt,
            Expr::value(Some(Utc::now().naive_utc())),
        )
        .filter(scan_tasks::Column::Id.eq(task_id))
        .filter(scan_tasks::Column::Status.eq(run_status::QUEUED))
        .exec(db)
        .await?;
    Ok(res.rows_affected > 0)
}

pub async fn start_run_db(db: &DatabaseConnection, run_id: u64) -> Result<bool, ScanTaskError> {
    let res = scan_runs::Entity::update_many()
        .col_expr(scan_runs::Column::Status, Expr::value(run_status::RUNNING))
        .col_expr(scan_runs::Column::Stage, Expr::value("prepare"))
        .col_expr(
            scan_runs::Column::StartedAt,
            Expr::value(Some(Utc::now().naive_utc())),
        )
        .filter(scan_runs::Column::Id.eq(run_id))
        .filter(scan_runs::Column::Status.eq(run_status::QUEUED))
        .exec(db)
        .await?;
    Ok(res.rows_affected > 0)
}

pub async fn update_task_stage_db(
    db: &DatabaseConnection,
    task_id: u64,
    stage: &str,
) -> Result<(), ScanTaskError> {
    let row = scan_tasks::Entity::find_by_id(task_id)
        .one(db)
        .await?
        .ok_or(ScanTaskError::NotFound(task_id))?;
    let mut model: scan_tasks::ActiveModel = row.into();
    model.stage = Set(stage.to_string());
    model.update(db).await?;
    Ok(())
}

pub async fn update_run_stage_db(
    db: &DatabaseConnection,
    run_id: u64,
    stage: &str,
) -> Result<(), ScanTaskError> {
    let row = scan_runs::Entity::find_by_id(run_id)
        .one(db)
        .await?
        .ok_or(ScanTaskError::NotFound(run_id))?;
    let mut model: scan_runs::ActiveModel = row.into();
    model.stage = Set(stage.to_string());
    model.update(db).await?;
    Ok(())
}

pub async fn update_task_current_lid_db(
    db: &DatabaseConnection,
    task_id: u64,
    lid: u64,
) -> Result<(), ScanTaskError> {
    let row = scan_tasks::Entity::find_by_id(task_id)
        .one(db)
        .await?
        .ok_or(ScanTaskError::NotFound(task_id))?;
    let mut model: scan_tasks::ActiveModel = row.into();
    model.current_lid = Set(Some(lid));
    model.update(db).await?;
    Ok(())
}

pub async fn update_run_progress_db(
    db: &DatabaseConnection,
    run_id: u64,
    counts: &ScanCounts,
) -> Result<(), ScanTaskError> {
    let row = scan_runs::Entity::find_by_id(run_id)
        .one(db)
        .await?
        .ok_or(ScanTaskError::NotFound(run_id))?;
    let mut model: scan_runs::ActiveModel = row.into();
    model.discovered_count = Set(counts.discovered);
    model.added_count = Set(counts.added);
    model.updated_count = Set(counts.updated);
    model.unchanged_count = Set(counts.unchanged);
    model.removed_count = Set(counts.removed);
    model.scraped_count = Set(counts.scraped);
    model.update(db).await?;
    Ok(())
}

pub async fn sync_task_progress_db(
    db: &DatabaseConnection,
    task_id: u64,
) -> Result<(), ScanTaskError> {
    let runs = scan_runs::Entity::find()
        .filter(scan_runs::Column::TaskId.eq(task_id))
        .all(db)
        .await?;
    let counts = sum_counts(&runs);
    let row = scan_tasks::Entity::find_by_id(task_id)
        .one(db)
        .await?
        .ok_or(ScanTaskError::NotFound(task_id))?;
    let mut model: scan_tasks::ActiveModel = row.into();
    model.discovered_count = Set(counts.discovered);
    model.added_count = Set(counts.added);
    model.updated_count = Set(counts.updated);
    model.unchanged_count = Set(counts.unchanged);
    model.removed_count = Set(counts.removed);
    model.scraped_count = Set(counts.scraped);
    model.update(db).await?;
    Ok(())
}

pub async fn finish_run_db(
    db: &DatabaseConnection,
    run_id: u64,
    status: &str,
    counts: &ScanCounts,
    last_error: Option<String>,
) -> Result<(), ScanTaskError> {
    let exists = scan_runs::Entity::find_by_id(run_id)
        .one(db)
        .await?
        .is_some();
    if !exists {
        return Err(ScanTaskError::NotFound(run_id));
    }
    let now = Utc::now().naive_utc();
    let mut update = scan_runs::Entity::update_many()
        .col_expr(scan_runs::Column::Status, Expr::value(status))
        .col_expr(scan_runs::Column::Stage, Expr::value("done"))
        .col_expr(
            scan_runs::Column::DiscoveredCount,
            Expr::value(counts.discovered),
        )
        .col_expr(scan_runs::Column::AddedCount, Expr::value(counts.added))
        .col_expr(scan_runs::Column::UpdatedCount, Expr::value(counts.updated))
        .col_expr(
            scan_runs::Column::UnchangedCount,
            Expr::value(counts.unchanged),
        )
        .col_expr(scan_runs::Column::RemovedCount, Expr::value(counts.removed))
        .col_expr(scan_runs::Column::ScrapedCount, Expr::value(counts.scraped))
        .col_expr(scan_runs::Column::FinishedAt, Expr::value(Some(now)))
        .filter(scan_runs::Column::Id.eq(run_id))
        .filter(scan_runs::Column::Status.ne(run_status::CANCELLED));
    update = match last_error {
        Some(err) => update.col_expr(scan_runs::Column::LastError, Expr::value(Some(err))),
        None => update.col_expr(scan_runs::Column::LastError, Expr::value(None::<String>)),
    };
    update.exec(db).await?;
    Ok(())
}

pub async fn finish_task_db(
    db: &DatabaseConnection,
    task_id: u64,
    status: &str,
    counts: &ScanCounts,
    last_error: Option<String>,
) -> Result<(), ScanTaskError> {
    let exists = scan_tasks::Entity::find_by_id(task_id)
        .one(db)
        .await?
        .is_some();
    if !exists {
        return Err(ScanTaskError::NotFound(task_id));
    }
    let now = Utc::now().naive_utc();
    let mut update = scan_tasks::Entity::update_many()
        .col_expr(scan_tasks::Column::Status, Expr::value(status))
        .col_expr(scan_tasks::Column::Stage, Expr::value("done"))
        .col_expr(
            scan_tasks::Column::DiscoveredCount,
            Expr::value(counts.discovered),
        )
        .col_expr(scan_tasks::Column::AddedCount, Expr::value(counts.added))
        .col_expr(
            scan_tasks::Column::UpdatedCount,
            Expr::value(counts.updated),
        )
        .col_expr(
            scan_tasks::Column::UnchangedCount,
            Expr::value(counts.unchanged),
        )
        .col_expr(
            scan_tasks::Column::RemovedCount,
            Expr::value(counts.removed),
        )
        .col_expr(
            scan_tasks::Column::ScrapedCount,
            Expr::value(counts.scraped),
        )
        .col_expr(scan_tasks::Column::FinishedAt, Expr::value(Some(now)))
        .filter(scan_tasks::Column::Id.eq(task_id))
        .filter(scan_tasks::Column::Status.ne(run_status::CANCELLED));
    update = match last_error {
        Some(err) => update.col_expr(scan_tasks::Column::LastError, Expr::value(Some(err))),
        None => update.col_expr(scan_tasks::Column::LastError, Expr::value(None::<String>)),
    };
    update.exec(db).await?;
    Ok(())
}

pub fn sum_counts(runs: &[scan_runs::Model]) -> ScanCounts {
    let mut counts = ScanCounts::default();
    for run in runs {
        counts.discovered += run.discovered_count;
        counts.added += run.added_count;
        counts.updated += run.updated_count;
        counts.unchanged += run.unchanged_count;
        counts.removed += run.removed_count;
        counts.scraped += run.scraped_count;
    }
    counts
}

pub async fn is_cancel_requested_db<C: sea_orm::ConnectionTrait>(
    db: &C,
    task_id: u64,
) -> Result<bool, ScanTaskError> {
    Ok(scan_tasks::Entity::find_by_id(task_id)
        .one(db)
        .await?
        .map(|task| task.cancel_requested != 0)
        .unwrap_or(false))
}

pub async fn cancel_task_db(
    db: &DatabaseConnection,
    task_id: u64,
) -> Result<ScanTask, ScanTaskError> {
    if scan_tasks::Entity::find_by_id(task_id)
        .one(db)
        .await?
        .is_none()
    {
        return Err(ScanTaskError::NotFound(task_id));
    }

    let txn = db.begin().await?;
    let now = Utc::now().naive_utc();

    // Atomically cancel tasks that are still queued; if a worker already started,
    // only set cancel_requested where status is still running.
    let cancelled = scan_tasks::Entity::update_many()
        .col_expr(
            scan_tasks::Column::Status,
            Expr::value(run_status::CANCELLED),
        )
        .col_expr(scan_tasks::Column::Stage, Expr::value("done"))
        .col_expr(scan_tasks::Column::CancelRequested, Expr::value(true))
        .col_expr(scan_tasks::Column::FinishedAt, Expr::value(Some(now)))
        .col_expr(
            scan_tasks::Column::LastError,
            Expr::value(Some("cancelled".to_string())),
        )
        .filter(scan_tasks::Column::Id.eq(task_id))
        .filter(scan_tasks::Column::Status.eq(run_status::QUEUED))
        .exec(&txn)
        .await?
        .rows_affected
        > 0;

    if cancelled {
        scan_runs::Entity::update_many()
            .col_expr(
                scan_runs::Column::Status,
                Expr::value(run_status::CANCELLED),
            )
            .col_expr(scan_runs::Column::Stage, Expr::value("done"))
            .col_expr(scan_runs::Column::FinishedAt, Expr::value(Some(now)))
            .col_expr(
                scan_runs::Column::LastError,
                Expr::value(Some("cancelled".to_string())),
            )
            .filter(scan_runs::Column::TaskId.eq(task_id))
            .filter(scan_runs::Column::Status.eq(run_status::QUEUED))
            .exec(&txn)
            .await?;
    } else {
        scan_tasks::Entity::update_many()
            .col_expr(scan_tasks::Column::CancelRequested, Expr::value(true))
            .filter(scan_tasks::Column::Id.eq(task_id))
            .filter(scan_tasks::Column::Status.eq(run_status::RUNNING))
            .exec(&txn)
            .await?;
    }

    txn.commit().await?;
    get_task_db(db, task_id)
        .await?
        .ok_or(ScanTaskError::NotFound(task_id))
}

/// Mark tasks/runs left queued or running by a crashed process as failed.
pub async fn fail_interrupted_tasks_db(db: &DatabaseConnection) -> Result<u64, ScanTaskError> {
    let now = Utc::now().naive_utc();
    let tasks = scan_tasks::Entity::find()
        .filter(scan_tasks::Column::Status.is_in([run_status::QUEUED, run_status::RUNNING]))
        .all(db)
        .await?;
    let mut count = 0u64;
    for task in tasks {
        let mut model: scan_tasks::ActiveModel = task.into();
        model.status = Set(run_status::FAILED.to_string());
        model.stage = Set("done".to_string());
        model.finished_at = Set(Some(now));
        model.last_error = Set(Some("interrupted by server restart".to_string()));
        model.update(db).await?;
        count += 1;
    }

    let runs = scan_runs::Entity::find()
        .filter(scan_runs::Column::Status.is_in([run_status::QUEUED, run_status::RUNNING]))
        .all(db)
        .await?;
    for run in runs {
        let mut model: scan_runs::ActiveModel = run.into();
        model.status = Set(run_status::FAILED.to_string());
        model.stage = Set("done".to_string());
        model.finished_at = Set(Some(now));
        model.last_error = Set(Some("interrupted by server restart".to_string()));
        model.update(db).await?;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_scope_or_mode_json_returns_error_not_default() {
        let task = scan_tasks::Model {
            id: 1,
            mode: "scan".into(),
            scope_json: "{not-json".into(),
            force: 0,
            ttl_secs: None,
            status: run_status::QUEUED.into(),
            stage: "queued".into(),
            current_lid: None,
            discovered_count: 0,
            added_count: 0,
            updated_count: 0,
            unchanged_count: 0,
            removed_count: 0,
            scraped_count: 0,
            cancel_requested: 0,
            started_at: None,
            finished_at: None,
            last_error: None,
        };
        assert!(scope_from_task(&task).is_err());

        let mut bad_mode = task.clone();
        bad_mode.mode = "unknown-mode".into();
        assert!(mode_from_task(&bad_mode).is_err());
    }
}
