use actix_web::{
    Responder, get, post,
    web::{self, Payload},
};
use cosmox_backend_api::{
    Context,
    api::{
        self,
        plugin::{
            InstallPluginParams, PluginCommandRequest, PluginConfigRequest, PluginError, PluginName,
        },
    },
    message,
};
use cosmox_macros::actix_web_error;

use cosmox_backend_api::api::plugin::PluginQueryRequest;
use serde_qs::web::QsQuery;

use crate::into_message;

actix_web_error! {
    PluginError {
        NotFound() => {code: 404},
        Unauthorized => {code: 403},
        Disabled() => {code: 403},
        AlreadyInstalled() => {code: 409},
        BuiltinPlugin() => {code: 400},
        LoadFailed() => {code: 500},
        WasmError() => {code: 500},
        IoError() => {code: 500},
        HttpTransportError{} => {code: 502},
        NetworkTransportError{} => {code: 504},
        StreamTransportError{} => {code: 504},
        FileSystemError() => {code: 500},
        PathTraversalAttack() => {code: 400},
        InvalidPluginPackage() => {code: 422},
        InternalError() => {code: 500},
    }
}

#[post("/install")]
pub async fn install_plugin(
    ctx: web::ReqData<Context<'_>>,
    params: web::Query<InstallPluginParams>,
    payload: Payload,
) -> impl Responder {
    into_message!(
        api::plugin::install_plugin(&mut ctx.into_inner(), params.into_inner(), payload).await
    )
}

#[post("/{plugin}/uninstall")]
pub async fn uninstall_plugin(
    ctx: web::ReqData<Context<'_>>,
    plugin: web::Path<String>,
) -> impl Responder {
    into_message!(
        api::plugin::uninstall_plugin(&mut ctx.into_inner(), PluginName::new(plugin.into_inner()))
            .await
    )
}

#[post("/{plugin}/enable")]
pub async fn enable_plugin(
    ctx: web::ReqData<Context<'_>>,
    plugin: web::Path<String>,
) -> impl Responder {
    into_message!(
        api::plugin::enable_plugin(&mut ctx.into_inner(), PluginName::new(plugin.into_inner()))
            .await
    )
}

#[post("/{plugin}/disable")]
pub async fn disable_plugin(
    ctx: web::ReqData<Context<'_>>,
    plugin: web::Path<String>,
) -> impl Responder {
    into_message!(
        api::plugin::disable_plugin(&mut ctx.into_inner(), PluginName::new(plugin.into_inner()))
            .await
    )
}

#[post("/{plugin}/reload")]
pub async fn reload_plugin(
    ctx: web::ReqData<Context<'_>>,
    plugin: web::Path<String>,
) -> impl Responder {
    into_message!(
        api::plugin::reload_plugin(&mut ctx.into_inner(), PluginName::new(plugin.into_inner()))
            .await
    )
}

#[get("/{plugin}/health")]
pub async fn plugin_health(
    ctx: web::ReqData<Context<'_>>,
    plugin: web::Path<String>,
) -> impl Responder {
    into_message!(
        api::plugin::plugin_health(&mut ctx.into_inner(), PluginName::new(plugin.into_inner()))
            .await
    )
}

#[get("/{plugin}/config")]
pub async fn get_plugin_config(
    ctx: web::ReqData<Context<'_>>,
    plugin: web::Path<String>,
) -> impl Responder {
    into_message!(
        api::plugin::get_plugin_config(&mut ctx.into_inner(), PluginName::new(plugin.into_inner()))
            .await
    )
}

#[post("/{plugin}/config")]
pub async fn set_plugin_config(
    ctx: web::ReqData<Context<'_>>,
    plugin: web::Path<String>,
    payload: web::Json<PluginConfigRequest>,
) -> impl Responder {
    into_message!(
        api::plugin::set_plugin_config(
            &mut ctx.into_inner(),
            PluginName::new(plugin.into_inner()),
            payload.into_inner(),
        )
        .await
    )
}

#[post("/{plugin}/command")]
pub async fn execute_plugin_command(
    ctx: web::ReqData<Context<'_>>,
    plugin: web::Path<String>,
    payload: web::Json<PluginCommandRequest>,
) -> impl Responder {
    into_message!(
        api::plugin::execute_plugin_command(
            &mut ctx.into_inner(),
            PluginName::new(plugin.into_inner()),
            payload.into_inner(),
        )
        .await
    )
}

#[get("/query")]
pub async fn query_plugins(
    ctx: web::ReqData<Context<'_>>,
    params: QsQuery<PluginQueryRequest>,
) -> impl Responder {
    into_message!(api::plugin::query(&mut ctx.into_inner(), params.into_inner()).await)
}

#[get("/info")]
pub async fn info(ctx: web::ReqData<Context<'_>>) -> impl Responder {
    into_message!(api::plugin::info(&mut ctx.into_inner()).await)
}
