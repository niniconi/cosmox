use std::fs;
use std::path::{Component, Path, PathBuf};

use cosmox_configuration::Configuration;
use cosmox_plugin_manager::plugin_manager::PluginManager;
use cosmox_sdui::{
    UiContributionDocument, UiContributionManifest, validate_document, validate_slot,
};
use serde::{Deserialize, Serialize};

use crate::{
    Context, api,
    message::{ApiError, FromService, Message},
};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct UiContributionsRequest {
    pub slot: String,
}

#[derive(Debug, thiserror::Error)]
pub enum UiError {
    #[error("UI error: {0}")]
    Internal(String),
    #[error("Unknown UI slot: {0}")]
    UnknownSlot(String),
}

pub async fn get_contributions(
    ctx: &mut Context<'_>,
    params: UiContributionsRequest,
) -> Result<Message<Vec<UiContributionDocument>>, ApiError<UiError>> {
    ctx.access_ctx.endpoint = api::Endpoint::QueryUiContributions {
        slot: params.slot.clone(),
    };
    Message::from_service(ctx, async move { query_contributions(&params.slot) }).await
}

fn query_contributions(slot: &str) -> Result<Vec<UiContributionDocument>, UiError> {
    if !validate_slot(slot) {
        return Err(UiError::UnknownSlot(slot.to_owned()));
    }

    let plugin_root = PathBuf::from(&Configuration::get_global_configuration().cosmox.plugin.path);
    let mut contributions = Vec::new();

    for plugin in PluginManager::query_plugins() {
        if !plugin.enabled || plugin.plugin_type != "external" {
            continue;
        }

        let plugin_dir = plugin_root.join(&plugin.name);
        let manifest_path = plugin_dir.join("ui").join("contributions.json");
        let Ok(raw) = fs::read_to_string(&manifest_path) else {
            continue;
        };
        let Ok(entries) = serde_json::from_str::<Vec<UiContributionManifest>>(&raw) else {
            log::warn!(
                "invalid UI contributions manifest: {}",
                manifest_path.display()
            );
            continue;
        };

        for entry in entries.into_iter().filter(|entry| entry.slot == slot) {
            if !is_safe_relative_path(&entry.document) {
                log::warn!(
                    "unsafe UI document path `{}` in plugin `{}`",
                    entry.document,
                    plugin.name
                );
                continue;
            }

            let document_path = plugin_dir.join(&entry.document);
            let Ok(document_raw) = fs::read_to_string(&document_path) else {
                log::warn!("missing UI document: {}", document_path.display());
                continue;
            };
            let Ok(document) = serde_json::from_str(&document_raw) else {
                log::warn!("invalid UI document: {}", document_path.display());
                continue;
            };
            if let Err(errors) = validate_document(&document) {
                log::warn!(
                    "invalid UI document `{}` in plugin `{}`: {:?}",
                    entry.document,
                    plugin.name,
                    errors
                );
                continue;
            }

            contributions.push(UiContributionDocument {
                plugin: plugin.name.clone(),
                id: entry.id,
                slot: entry.slot,
                priority: entry.priority,
                document,
            });
        }
    }

    contributions.sort_by(|left, right| {
        right
            .priority
            .cmp(&left.priority)
            .then_with(|| left.plugin.cmp(&right.plugin))
            .then_with(|| left.id.cmp(&right.id))
    });
    Ok(contributions)
}

fn is_safe_relative_path(path: &str) -> bool {
    if path.is_empty() || path.starts_with('/') || path.contains('\\') {
        return false;
    }
    let path = Path::new(path);
    path.components()
        .all(|component| matches!(component, Component::Normal(_)))
}
