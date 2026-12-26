use std::sync::Arc;

use cosmox_api::metadata::MetadataNode;
use cosmox_backend_data::services::metadata_service;
use serde::Deserialize;

use crate::{
    Context, api,
    message::{ApiError, FromService, Message},
};

pub use cosmox_backend_data::services::metadata_service::{
    MetadataError, MetadataQueryKey, MetadataQueryRequest,
};

#[derive(Debug, Deserialize)]
pub struct MetadataQueryParams {
    pub depth: usize,
    pub lid: Option<u64>,
}

pub async fn get(
    ctx: &mut Context<'_>,
    rid: u64,
) -> Result<Message<MetadataNode>, ApiError<MetadataError>> {
    ctx.access_ctx.endpoint = api::Endpoint::GetMetadata { rid };
    let payload = Arc::new(MetadataQueryRequest {
        root: MetadataQueryKey::Id(rid),
        depth: 1,
        lid: None,
    });
    Message::from_service(ctx, metadata_service::query_metadata(payload)).await
}

/// Query metadata from server
pub async fn query(
    ctx: &mut Context<'_>,
    key: MetadataQueryKey,
    depth: usize,
    lid: Option<u64>,
) -> Result<Message<MetadataNode>, ApiError<MetadataError>> {
    ctx.access_ctx.endpoint = api::Endpoint::QueryMetadata;
    let payload = Arc::new(MetadataQueryRequest {
        root: key,
        depth,
        lid,
    });
    Message::from_service(ctx, metadata_service::query_metadata(payload)).await
}
