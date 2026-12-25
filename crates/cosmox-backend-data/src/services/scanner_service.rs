use std::sync::Arc;

use common::message::Pagination;
use cosmox_configuration::{Configuration, ScannerConfiguration};
use futures_util::future::try_join_all;
use sea_orm::{EntityTrait, QueryFilter};

use serde::Serialize;

use crate::{
    entities::prelude::*,
    get_db_connection,
    services::scan_task_service::{self, ScanTask, ScanTaskError, ScanTaskQueryRequest},
};

#[derive(Debug, Serialize)]
pub struct ScannerInfo {
    pub available: bool,
    pub version: Option<String>,
}

impl From<ScanTaskError> for ScannerError {
    fn from(err: ScanTaskError) -> Self {
        match err {
            ScanTaskError::AlreadyRunning(lid) => {
                ScannerError::AlreadyRunning(format!("library {lid}"))
            }
            ScanTaskError::LibraryNotFound(lid) | ScanTaskError::NotFound(lid) => {
                ScannerError::NotFound(lid)
            }
            ScanTaskError::Invalid(msg) => {
                ScannerError::InvalidConfiguration("scan task".into(), msg)
            }
            ScanTaskError::Internal(msg) => ScannerError::InternalError(msg),
        }
    }
}

pub async fn get_task(id: u64) -> Result<ScanTask, ScannerError> {
    let db = get_db_connection().await;
    scan_task_service::get_task_db(db.as_ref(), id)
        .await
        .map_err(ScannerError::from)?
        .ok_or(ScannerError::NotFound(id))
}

pub async fn query_tasks(
    params: ScanTaskQueryRequest,
) -> Result<(Vec<ScanTask>, Pagination), ScannerError> {
    let db = get_db_connection().await;
    scan_task_service::query_tasks_db(db.as_ref(), &params)
        .await
        .map_err(ScannerError::from)
}

pub async fn cancel_task(id: u64) -> Result<ScanTask, ScannerError> {
    let db = get_db_connection().await;
    scan_task_service::cancel_task_db(db.as_ref(), id)
        .await
        .map_err(ScannerError::from)
}

pub async fn get_scanner_info() -> Result<ScannerInfo, ScannerError> {
    Ok(ScannerInfo {
        available: true,
        version: Some(env!("CARGO_PKG_VERSION").to_string()),
    })
}

#[derive(Debug, Clone)]
pub enum SelectedLibraries {
    ALL,
    SINGLE(u64),
}

#[derive(Debug)]
pub struct ScannerContextInformation {
    pub lid: u64,
    pub library_paths: Vec<String>,
    pub library_type: String,
    pub global_config: Arc<ScannerConfiguration>,
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum ScannerError {
    #[error("Target library '{0}' not found.")]
    NotFound(u64),

    #[error("Scanner '{0}' is already running.")]
    AlreadyRunning(String),

    #[error("Scanner task for '{0}' failed: {1}")]
    TaskFailed(String, String),

    #[error("Scanner '{0}' is not configured correctly: {1}")]
    InvalidConfiguration(String, String),

    #[error("Scan path '{0}' is invalid or inaccessible.")]
    InvalidScanPath(String),

    /// Indicates an unexpected server-side issue.
    #[error("Internal server error: {0}")]
    InternalError(String),
}

/// prepare context information for scanner
pub async fn prepare_context_information(
    seleted: SelectedLibraries,
) -> Result<Vec<Arc<ScannerContextInformation>>, ScannerError> {
    let db = get_db_connection().await;
    match seleted {
        SelectedLibraries::ALL => {
            let libraries = Libraries::find()
                .all(db.as_ref())
                .await
                .inspect_err(|err| log::error!("{err}"))
                .map_err(|err| {
                    ScannerError::InternalError(format!("Query all libraries failed: {err}"))
                })?;

            // find all library paths for all libraries
            let find_all_paths_futures: Vec<_> = libraries
                .iter()
                .map(|library| async {
                    let library_paths = LibraryPaths::find()
                        .filter(LibraryPaths::COLUMN.lid.eq(library.lid))
                        .all(db.as_ref())
                        .await
                        .inspect_err(|err| log::error!("{err}"))
                        .map_err(|err| {
                            ScannerError::InternalError(format!(
                                "Query paths for library {} failed: {err}",
                                library.lid
                            ))
                        })?;
                    let library_paths = library_paths
                        .iter()
                        .map(|library_path| library_path.path.clone())
                        .collect();

                    let r#type = match Types::find_by_id(library.r#type).one(db.as_ref()).await {
                        Ok(r#type) => r#type.map(|x| x.label),
                        Err(err) => {
                            log::error!("{err}");
                            None
                        }
                    };

                    let lid = library.lid;
                    let library_type = r#type.unwrap_or("Default".to_string());
                    let global_config = Arc::new(
                        Configuration::get_global_configuration()
                            .cosmox
                            .scanner
                            .clone(),
                    );

                    Ok::<Arc<ScannerContextInformation>, ScannerError>(Arc::new(
                        ScannerContextInformation {
                            lid,
                            library_paths,
                            library_type,
                            global_config,
                        },
                    ))
                })
                .collect();

            Ok(try_join_all(find_all_paths_futures).await?)
        }
        SelectedLibraries::SINGLE(lid) => {
            let library = Libraries::find_by_id(lid)
                .one(db.as_ref())
                .await
                .inspect_err(|err| log::error!("{err}"))
                .map_err(|err| {
                    ScannerError::InternalError(format!("Query library {lid} failed: {err}"))
                })?;

            // find library paths from library {lid}
            let library_paths = LibraryPaths::find()
                .filter(LibraryPaths::COLUMN.lid.eq(lid))
                .all(db.as_ref())
                .await
                .inspect_err(|err| log::error!("{err}"))
                .map_err(|err| {
                    ScannerError::InternalError(format!(
                        "Query paths for library {lid} failed: {err}"
                    ))
                })?;
            let library_paths = library_paths
                .iter()
                .map(|library_path| library_path.path.clone())
                .collect();

            if let Some(library) = library {
                let r#type = match Types::find_by_id(library.r#type).one(db.as_ref()).await {
                    Ok(r#type) => r#type.map(|x| x.label),
                    Err(err) => {
                        log::error!("{err}");
                        None
                    }
                };

                let lid = library.lid;
                let library_type = r#type.unwrap_or("Default".to_string());
                let global_config = Arc::new(
                    Configuration::get_global_configuration()
                        .cosmox
                        .scanner
                        .clone(),
                );

                Ok(vec![Arc::new(ScannerContextInformation {
                    lid,
                    library_paths,
                    library_type,
                    global_config,
                })])
            } else {
                Err(ScannerError::NotFound(lid))
            }
        }
    }
}
