use std::{
    fmt::{Debug, Display},
    fs::{self, File},
    io::BufReader,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use cosmox_api::metadata::{Metadata, MetadataNode, MetadataType};
use cosmox_configuration::Configuration;
use sea_orm::{DatabaseConnection, EntityTrait, QueryOrder};

use crate::{
    entities::{libraries, metadata_indexes, resources},
    get_db_connection,
    services::{library_node, metadata_reconcile_service},
};

/// Fallback synthetic rid used only when a legacy library has no persistent
/// root resource yet. Normal library nodes are backed by real `resources` rows.
pub const LIBRARY_NODE_RID_BASE: u64 = 1 << 52;
/// Marker exposed in `origin` on library root nodes.
pub const LIBRARY_NODE_ORIGIN: &str = library_node::ORIGIN;

pub fn library_node_rid(lid: u64) -> u64 {
    LIBRARY_NODE_RID_BASE | lid
}

/// Errors related to metadata operations.
#[derive(Debug, thiserror::Error)]
pub enum MetadataError {
    #[error("Metadata not found with {0}")]
    NotFound(MetadataQueryKey),

    /// Indicates an unexpected server-side issue.
    #[error("Internal server error: {0}")]
    InternalError(String),
}

/// The root of a metadata query: a concrete node id, or the tree root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetadataQueryKey {
    /// Query a concrete node by id.
    Id(u64),
    /// Query the root of the metadata tree.
    Root,
}

impl Display for MetadataQueryKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MetadataQueryKey::Id(id) => write!(f, "id {id}"),
            MetadataQueryKey::Root => write!(f, "root"),
        }
    }
}

pub struct MetadataQueryRequest {
    pub root: MetadataQueryKey,
    pub depth: usize,
    pub lid: Option<u64>,
}

// #[instrument]
pub async fn load_metadata<P>(
    path: P,
    max_depth: usize,
) -> Result<Option<MetadataNode>, MetadataError>
where
    P: AsRef<Path> + Debug,
{
    let path = path.as_ref().to_path_buf();
    let mut root = None;
    let mut dirs = vec![(path, 1, None::<MetadataNode>)];

    while !dirs.is_empty()
        && let Some((mut path, depth, parent)) = dirs.pop()
    {
        let tmp_path = path.clone();
        path.push(".metadata");

        let file = File::open(&path);

        if let Err(err) = file {
            log::warn!("Open {path:?} error: {err}");
            continue;
        }

        let file = file.unwrap();
        let mut buffer_reader = BufReader::new(file);
        let metadata = Metadata::<()>::bindecode_from(&mut buffer_reader)
            .inspect_err(|err| log::error!("Decode metadata from {path:?} error:{err}"))
            .map_err(|err| {
                MetadataError::InternalError(format!("Decode metadata failed: {err}"))
            })?;

        if let Some(parent) = parent {
            parent.lock().unwrap().sub_metadatas.push(metadata.clone());
        } else {
            root = Some(metadata.clone());
        }

        if depth < max_depth {
            let sub_dirs = fs::read_dir(&tmp_path)
                .inspect_err(|err| log::error!("Failed to read directory {:?}: {err}", tmp_path))
                .map_err(|err| {
                    MetadataError::InternalError(format!("Failed to read subdirectory: {err}"))
                })?
                .filter_map(|entry| {
                    if let Ok(entry) = entry
                        && let Ok(entry_metadata) = entry.metadata()
                        && entry_metadata.is_dir()
                    {
                        Some((entry.path(), depth + 1, Some(metadata.clone())))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            dirs.extend(sub_dirs);
        }
    }

    Ok(root)
}

async fn load_root_children(
    metadata_path: &Path,
    max_depth: usize,
    root: &MetadataNode,
) -> Result<(), MetadataError> {
    let entries = match fs::read_dir(metadata_path) {
        Ok(entries) => entries,
        // Fresh server with no metadata yet: the root directory has never
        // been created, which is a missing-resource condition (404), not
        // a server-side failure (500).
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(MetadataError::NotFound(MetadataQueryKey::Root));
        }
        Err(err) => {
            log::error!("Failed to read directory {:?}: {err}", metadata_path);
            return Err(MetadataError::InternalError(format!(
                "Failed to read metadata root: {err}"
            )));
        }
    }
    .filter_map(|entry| {
        if let Ok(entry) = entry
            && let Ok(entry_metadata) = entry.metadata()
            && entry_metadata.is_dir()
        {
            Some(entry.path())
        } else {
            None
        }
    })
    .collect::<Vec<_>>();

    for dir in entries {
        if let Some(child) = load_metadata(&dir, max_depth).await? {
            root.lock().unwrap().sub_metadatas.push(child);
        }
    }
    Ok(())
}

async fn load_library_node(
    db: &DatabaseConnection,
    metadata_dir: &Path,
    library: &libraries::Model,
    depth: usize,
) -> Result<MetadataNode, MetadataError> {
    // The library node is the persistent root resource of the library. Its
    // subtree is loaded from `resources.parent_rid`; `depth + 1` keeps the
    // existing query semantics where a library node at depth 1 includes its
    // direct children.
    if let Some(root_row) = library_node::find_root_db(db, library.lid)
        .await
        .map_err(|err| MetadataError::InternalError(err.to_string()))?
    {
        return metadata_reconcile_service::load_managed_subtree_db(
            db,
            metadata_dir,
            &root_row,
            depth + 1,
        )
        .await
        .map_err(|err| MetadataError::InternalError(err.to_string()));
    }

    // Legacy fallback for libraries created before the root resource migration.
    let roots = if depth == 0 {
        Vec::new()
    } else {
        metadata_reconcile_service::load_committed_roots_db(
            db,
            metadata_dir,
            Some(library.lid),
            depth,
        )
        .await
        .map_err(|err| MetadataError::InternalError(err.to_string()))?
    };
    let meta = Metadata::<()> {
        lid: library.lid,
        rid: library_node_rid(library.lid),
        name: library
            .name
            .clone()
            .unwrap_or_else(|| format!("Library {}", library.lid)),
        description: library.description.clone().unwrap_or_default(),
        metadata_type: MetadataType::Virtual,
        origin: LIBRARY_NODE_ORIGIN.into(),
        sub_metadatas: roots,
        ..Default::default()
    };
    Ok(Arc::new(Mutex::new(meta)))
}

async fn load_root_libraries(
    db: &DatabaseConnection,
    metadata_dir: &Path,
    depth: usize,
) -> Result<Vec<MetadataNode>, MetadataError> {
    let libraries = libraries::Entity::find()
        .order_by_asc(libraries::Column::Lid)
        .all(db)
        .await
        .map_err(|err| MetadataError::InternalError(err.to_string()))?;
    let child_depth = depth.saturating_sub(1);
    let mut nodes = Vec::with_capacity(libraries.len());
    for library in libraries {
        nodes.push(load_library_node(db, metadata_dir, &library, child_depth).await?);
    }
    Ok(nodes)
}

pub async fn query_metadata(
    query: Arc<MetadataQueryRequest>,
) -> Result<MetadataNode, MetadataError> {
    let db = get_db_connection().await;
    let metadata_path = PathBuf::from(
        &Configuration::get_global_configuration()
            .cosmox
            .scanner
            .metadata_path,
    );
    query_metadata_db(db.as_ref(), &metadata_path, query).await
}

pub async fn query_metadata_db(
    db: &DatabaseConnection,
    metadata_path: &Path,
    query: Arc<MetadataQueryRequest>,
) -> Result<MetadataNode, MetadataError> {
    let depth = query.depth.max(1);
    match query.root {
        MetadataQueryKey::Root => {
            if let Some(lid) = query.lid {
                let library = libraries::Entity::find_by_id(lid)
                    .one(db)
                    .await
                    .map_err(|err| MetadataError::InternalError(err.to_string()))?
                    .ok_or(MetadataError::NotFound(MetadataQueryKey::Id(lid)))?;
                return load_library_node(db, metadata_path, &library, depth).await;
            }

            let root = Arc::new(Mutex::new(Metadata::<()> {
                name: "root".into(),
                metadata_type: MetadataType::Directory,
                ..Default::default()
            }));
            let library_nodes = load_root_libraries(db, metadata_path, depth).await?;
            if !library_nodes.is_empty() {
                root.lock().unwrap().sub_metadatas = library_nodes;
                return Ok(root);
            }

            // Compatibility fallback for an unmigrated legacy metadata directory.
            load_root_children(metadata_path, depth, &root).await?;
            Ok(root)
        }
        MetadataQueryKey::Id(root_node) => {
            if let Some(row) = resources::Entity::find_by_id(root_node)
                .one(db)
                .await
                .map_err(|err| MetadataError::InternalError(err.to_string()))?
                && row.node_key.is_some()
            {
                return metadata_reconcile_service::load_managed_subtree_db(
                    db,
                    metadata_path,
                    &row,
                    depth,
                )
                .await
                .map_err(|err| MetadataError::InternalError(err.to_string()));
            }

            // Legacy pre-reconcile layout compatibility.
            let metadata_index = metadata_indexes::Entity::find_by_id(root_node)
                .one(db)
                .await
                .inspect_err(|err| log::error!("{err}"))
                .map_err(|err| {
                    MetadataError::InternalError(format!(
                        "Query metadata index {root_node} failed: {err}"
                    ))
                })?;

            match metadata_index {
                Some(metadata_index) => {
                    let mut path = metadata_path.to_path_buf();
                    path.push(metadata_index.path);
                    load_metadata(&path, depth).await.and_then(
                        |metadata_tree| match metadata_tree {
                            Some(metadata_tree) => Ok(metadata_tree),
                            None => Err(MetadataError::NotFound(MetadataQueryKey::Id(root_node))),
                        },
                    )
                }
                None => Err(MetadataError::NotFound(MetadataQueryKey::Id(root_node))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::Write,
        sync::atomic::{AtomicU64, Ordering},
    };

    use super::*;

    static NEXT_TMP: AtomicU64 = AtomicU64::new(0);

    fn make_temp_dir() -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "cosmox_metadata_test_{}_{}",
            std::process::id(),
            NEXT_TMP.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn write_metadata_file(dir: &Path, name: &str) {
        let metadata = Metadata::<()> {
            rid: 1,
            name: name.into(),
            ..Default::default()
        };
        let path = dir.join(".metadata");
        let mut writer = std::io::BufWriter::new(File::create(path).unwrap());
        metadata
            .encode_no_child_into_std_write(&mut writer)
            .unwrap();
        writer.flush().unwrap();
    }

    #[tokio::test]
    async fn load_root_children_collects_top_level_dirs() {
        let root_dir = make_temp_dir().join("metadata_root");
        fs::create_dir_all(&root_dir).unwrap();
        let child_a = root_dir.join("100");
        let child_b = root_dir.join("200");
        fs::create_dir_all(&child_a).unwrap();
        fs::create_dir_all(&child_b).unwrap();
        write_metadata_file(&child_a, "a");
        write_metadata_file(&child_b, "b");

        let root = Arc::new(Mutex::new(Metadata::<()>::default()));
        load_root_children(&root_dir, 1, &root).await.unwrap();

        let children = root.lock().unwrap().sub_metadatas.clone();
        assert_eq!(children.len(), 2);
        let mut names = children
            .iter()
            .map(|c| c.lock().unwrap().name.clone())
            .collect::<Vec<_>>();
        names.sort();
        assert_eq!(names, vec!["a".to_string(), "b".to_string()]);
    }

    #[tokio::test]
    async fn load_root_children_empty_root() {
        let dir = make_temp_dir();

        let root = Arc::new(Mutex::new(Metadata::<()>::default()));
        load_root_children(&dir, 1, &root).await.unwrap();

        assert!(root.lock().unwrap().sub_metadatas.is_empty());
    }

    #[tokio::test]
    async fn load_root_children_missing_root_dir() {
        let dir = make_temp_dir().join("does_not_exist");

        let root = Arc::new(Mutex::new(Metadata::<()>::default()));
        let err = load_root_children(&dir, 1, &root).await.unwrap_err();

        assert!(matches!(
            err,
            MetadataError::NotFound(MetadataQueryKey::Root)
        ));
    }
}
