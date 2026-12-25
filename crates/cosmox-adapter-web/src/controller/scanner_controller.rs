use actix_web::{Responder, get, post, web};
use cosmox_backend_api::{
    Context,
    api::{
        self,
        scanner::{ScanTaskAddRequest, ScanTaskQueryRequest, ScannerError},
    },
    message,
};
use cosmox_macros::actix_web_error;

use crate::into_message;

actix_web_error! {
    ScannerError {
        NotFound() => {code: 404},
        AlreadyRunning() => {code: 409},
        TaskFailed() => {code: 500},
        InvalidConfiguration() => {code: 400},
        InvalidScanPath() => {code: 400},
        InternalError() => {code: 500},
    }
}

/// Create a scan or metadata refresh task. The task runs asynchronously.
#[post("/task/add")]
pub async fn add_task(
    ctx: web::ReqData<Context<'_>>,
    body: web::Json<ScanTaskAddRequest>,
) -> impl Responder {
    into_message!(api::scanner::add_task(&mut ctx.into_inner(), body.into_inner()).await)
}

/// Query scan tasks (newest first by default).
#[get("/task/query")]
pub async fn query_tasks(
    ctx: web::ReqData<Context<'_>>,
    params: web::Query<ScanTaskQueryRequest>,
) -> impl Responder {
    into_message!(api::scanner::query_tasks(&mut ctx.into_inner(), params.into_inner()).await)
}

/// Query one scan task with its per-library runs.
#[get("/task/{id}")]
pub async fn get_task(ctx: web::ReqData<Context<'_>>, id: web::Path<u64>) -> impl Responder {
    into_message!(api::scanner::get_task(&mut ctx.into_inner(), id.into_inner()).await)
}

/// Request cancellation of a queued or running task.
#[post("/task/{id}/cancel")]
pub async fn cancel_task(ctx: web::ReqData<Context<'_>>, id: web::Path<u64>) -> impl Responder {
    into_message!(api::scanner::cancel_task(&mut ctx.into_inner(), id.into_inner()).await)
}

/// get information of scanner
#[get("/info")]
pub async fn info(ctx: web::ReqData<Context<'_>>) -> impl Responder {
    into_message!(api::scanner::info(&mut ctx.into_inner()).await)
}
