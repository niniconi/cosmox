use actix_web::{HttpResponse, Responder, get, web};
use cosmox_backend_api::{
    Context,
    api::{self, ui::UiError},
    message,
};
use cosmox_macros::actix_web_error;

use crate::into_message;

actix_web_error! {
    UiError {
        Internal() => {code: 500},
        UnknownSlot() => {code: 400},
    }
}

#[get("/wasm")]
pub async fn get_core() -> impl Responder {
    HttpResponse::NotImplemented().body("Not implemented wasm api")
}

#[get("/contributions")]
pub async fn get_contributions(
    ctx: web::ReqData<Context<'_>>,
    params: web::Query<cosmox_backend_api::api::ui::UiContributionsRequest>,
) -> impl Responder {
    into_message!(api::ui::get_contributions(&mut ctx.into_inner(), params.into_inner()).await)
}
