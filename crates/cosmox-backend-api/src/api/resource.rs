use cosmox_backend_data::{
    define::ResourcesRelatedTags,
    services::resource_service::{self, ResourceResponse},
};

use crate::{
    Context, api,
    message::{ApiError, FromService, Message},
};

pub use cosmox_backend_data::services::resource_service::{
    ModifyResourceRequest, ResourceAddRequest, ResourceAddTagRequest, ResourceDeleteRequest,
    ResourceError, ResourceQueryRequest,
};

pub async fn get(
    ctx: &mut Context<'_>,
    rid: u64,
) -> Result<Message<ResourceResponse>, ApiError<ResourceError>> {
    ctx.access_ctx.endpoint = api::Endpoint::GetResource { rid };
    Message::from_service(ctx, async move {
        resource_service::get_resource(rid)
            .await
            .map(ResourceResponse::from)
    })
    .await
}

pub async fn add(
    ctx: &mut Context<'_>,
    payload: ResourceAddRequest,
) -> Result<Message<u64>, ApiError<ResourceError>> {
    ctx.access_ctx.endpoint = api::Endpoint::AddResource;
    Message::from_service(ctx, resource_service::add_resource(payload)).await
}

pub async fn modify(
    ctx: &mut Context<'_>,
    rid: u64,
    payload: ModifyResourceRequest,
) -> Result<Message<()>, ApiError<ResourceError>> {
    ctx.access_ctx.endpoint = api::Endpoint::ModifyResource { rid };
    Message::from_service(ctx, resource_service::modify_resource(rid, payload)).await
}

pub async fn delete(
    ctx: &mut Context<'_>,
    payload: ResourceDeleteRequest,
) -> Result<Message<()>, ApiError<ResourceError>> {
    ctx.access_ctx.endpoint = api::Endpoint::DeleteResource { rid: payload.rid };
    Message::from_service(ctx, resource_service::delete_resource(payload.rid)).await
}

pub async fn query(
    ctx: &mut Context<'_>,
    payload: ResourceQueryRequest,
) -> Result<Message<Vec<ResourceResponse>>, ApiError<ResourceError>> {
    ctx.access_ctx.endpoint = api::Endpoint::QueryResource;
    Message::<Vec<ResourceResponse>>::from_service(ctx, async move {
        resource_service::query_resources(payload)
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

pub async fn get_metadata(
    ctx: &mut Context<'_>,
    rid: u64,
) -> Result<Message<()>, ApiError<ResourceError>> {
    ctx.access_ctx.endpoint = api::Endpoint::GetMetadataOfResource { rid };
    Err(ApiError::Logic(ResourceError::NotImplemented(
        "resource metadata",
    )))
}

pub async fn add_tag(
    ctx: &mut Context<'_>,
    rid: u64,
    payload: ResourceAddTagRequest,
) -> Result<Message<Vec<ResourcesRelatedTags>>, ApiError<ResourceError>> {
    ctx.access_ctx.endpoint = api::Endpoint::AddTagForResource { rid };
    Message::from_service(
        ctx,
        resource_service::add_tags_for_resource(rid, payload.tags.clone()),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn get_metadata_returns_not_implemented() {
        let mut ctx = Context::builder().build();
        let result = get_metadata(&mut ctx, 1).await;
        assert!(matches!(
            result,
            Err(ApiError::Logic(ResourceError::NotImplemented(_)))
        ));
    }
}
