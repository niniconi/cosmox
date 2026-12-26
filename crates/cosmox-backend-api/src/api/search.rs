use cosmox_backend_data::services::{resource_service::ResourceResponse, search_service};

use crate::{
    Context,
    message::{ApiError, FromService, Message},
};

pub use cosmox_backend_data::services::search_service::{SearchError, SearchRequest};

pub async fn search(
    ctx: &mut Context<'_>,
    payload: SearchRequest,
) -> Result<Message<Vec<ResourceResponse>>, ApiError<SearchError>> {
    ctx.access_ctx.endpoint = crate::api::Endpoint::Search;
    Message::<Vec<ResourceResponse>>::from_service(ctx, async move {
        search_service::search(payload)
            .await
            .map(|(resources, pagination)| {
                (
                    resources.into_iter().map(ResourceResponse::from).collect(),
                    pagination,
                )
            })
    })
    .await
}
