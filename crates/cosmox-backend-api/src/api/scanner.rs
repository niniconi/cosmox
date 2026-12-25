use cosmox_scanner::scanner_manager;

use crate::{
    Context, api,
    message::{ApiError, FromService, Message},
};

pub use cosmox_backend_data::services::scan_task_service::{
    ScanTask, ScanTaskAddRequest, ScanTaskQueryRequest, ScanTaskScope,
};
pub use cosmox_backend_data::services::scanner_service::{ScannerError, ScannerInfo};

/// Create a scan or metadata refresh task. The task runs asynchronously.
pub async fn add_task(
    ctx: &mut Context<'_>,
    payload: ScanTaskAddRequest,
) -> Result<Message<ScanTask>, ApiError<ScannerError>> {
    ctx.access_ctx.endpoint = api::Endpoint::AddScanTask;
    Message::from_service(ctx, scanner_manager::submit_task(payload)).await
}

/// Query one scan task with its per-library runs.
pub async fn get_task(
    ctx: &mut Context<'_>,
    id: u64,
) -> Result<Message<ScanTask>, ApiError<ScannerError>> {
    ctx.access_ctx.endpoint = api::Endpoint::GetScanTask { id };
    Message::from_service(
        ctx,
        cosmox_backend_data::services::scanner_service::get_task(id),
    )
    .await
}

/// Query scan tasks (newest first by default).
pub async fn query_tasks(
    ctx: &mut Context<'_>,
    params: ScanTaskQueryRequest,
) -> Result<Message<Vec<ScanTask>>, ApiError<ScannerError>> {
    ctx.access_ctx.endpoint = api::Endpoint::QueryScanTasks;
    Message::<Vec<ScanTask>>::from_service(
        ctx,
        cosmox_backend_data::services::scanner_service::query_tasks(params),
    )
    .await
}

/// Request cancellation of a queued or running task.
pub async fn cancel_task(
    ctx: &mut Context<'_>,
    id: u64,
) -> Result<Message<ScanTask>, ApiError<ScannerError>> {
    ctx.access_ctx.endpoint = api::Endpoint::CancelScanTask { id };
    Message::from_service(
        ctx,
        cosmox_backend_data::services::scanner_service::cancel_task(id),
    )
    .await
}

/// get information of scanner
pub async fn info(ctx: &mut Context<'_>) -> Result<Message<ScannerInfo>, ApiError<ScannerError>> {
    ctx.access_ctx.endpoint = api::Endpoint::GetScannerInfo;
    Message::from_service(
        ctx,
        cosmox_backend_data::services::scanner_service::get_scanner_info(),
    )
    .await
}
