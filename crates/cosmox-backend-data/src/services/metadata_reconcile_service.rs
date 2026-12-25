use std::{
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use chrono::Utc;
use cosmox_api::metadata::{Metadata, MetadataNode, MetadataType};
use cosmox_configuration::Configuration;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, ConnectionTrait, DatabaseConnection,
    EntityTrait, QueryFilter, TransactionTrait,
};
use url::Url;

use crate::{
    entities::{
        libraries, metadata_indexes, metadata_item_states, resources, resources_related_tags,
        tag_groups, tags,
    },
    services::{
        DESCRIPTION_MAX_CHARS, file_service, library_node,
        scan_state_service::{
            self, ItemStateUpdate, ScanCounts, ScanMode, ScanScope, item_status, sha256_hex,
        },
        truncate_description,
    },
};

pub type PathMappingMap = HashMap<u64, Vec<(String, Url)>>;
pub type TagMap = HashMap<u64, Vec<(String, String)>>;

/// Reserved extend key a local normalizer plugin may set to give a virtual container
/// a stable identity independent of its display name or temporary node handles.
pub const ORIGIN_KEY_FIELD: &str = "cosmox:origin_key";

#[derive(Debug, Clone)]
pub struct PrepareOptions {
    pub mode: ScanMode,
    pub target_rids: Vec<u64>,
    pub force: bool,
    pub ttl_secs: Option<i64>,
    pub enrichment_signature: String,
}

#[derive(Debug, Clone, Default)]
pub struct PreparedMetadataPlan {
    /// Session handles the providers should scrape online.
    pub dirty_handles: Vec<u64>,
    /// Session handles inside the requested target scope. Empty means unrestricted.
    pub target_handles: Vec<u64>,
    /// Session handle -> existing persistent resource id.
    pub matched_rids: HashMap<u64, u64>,
    pub input_signatures: HashMap<u64, String>,
    pub node_keys: HashMap<u64, String>,
}

#[derive(Debug)]
pub struct ReconcileRequest {
    pub lid: u64,
    pub root: MetadataNode,
    pub mode: ScanMode,
    pub scope: ScanScope,
    pub plan: PreparedMetadataPlan,
    pub path_mapping: PathMappingMap,
    pub tags: TagMap,
    pub enrichment_signature: String,
    pub enrich_error: Option<String>,
    /// Optional cancellation signal checked periodically inside the reconcile
    /// transaction so cancellation rolls back the in-flight batch.
    pub cancel_rx: Option<tokio::sync::watch::Receiver<bool>>,
}

#[derive(Debug, Clone, Default)]
pub struct ReconcileReport {
    pub counts: ScanCounts,
    pub written_files: usize,
    pub file_warnings: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ReconcileError {
    #[error("Database error: {0}")]
    Database(String),
    #[error("Metadata storage error: {0}")]
    Storage(String),
    #[error("Invalid scan scope: {0}")]
    InvalidScope(String),
    #[error("Library '{0}' has no committed metadata; run a scan first.")]
    NoCommittedMetadata(u64),
    #[error("Scan task cancelled")]
    Cancelled,
}

impl From<sea_orm::DbErr> for ReconcileError {
    fn from(err: sea_orm::DbErr) -> Self {
        Self::Database(err.to_string())
    }
}

impl From<scan_state_service::ScanStateError> for ReconcileError {
    fn from(err: scan_state_service::ScanStateError) -> Self {
        Self::Database(err.to_string())
    }
}

impl From<anyhow::Error> for ReconcileError {
    fn from(err: anyhow::Error) -> Self {
        Self::Database(err.to_string())
    }
}

fn metadata_type_tag(t: &MetadataType) -> &'static str {
    match t {
        MetadataType::File => "file",
        MetadataType::Directory => "dir",
        MetadataType::Network => "net",
        MetadataType::Virtual => "virt",
    }
}

pub fn compute_node_key(node: &Metadata<()>, parent_key: &str, ordinal: usize) -> String {
    if let Some(origin) = node.extend.get(ORIGIN_KEY_FIELD)
        && !origin.is_empty()
    {
        return format!("origin:{}", sha256_hex(origin.as_bytes()));
    }
    if !node.url.is_empty() {
        return format!("url:{}", sha256_hex(node.url.as_bytes()));
    }
    let kind = metadata_type_tag(&node.metadata_type);
    format!(
        "virt:{}",
        sha256_hex(format!("{parent_key}|{kind}|{}|{ordinal}", node.name).as_bytes())
    )
}

fn episode_number_of(node: &Metadata<()>) -> Option<u32> {
    node.extend.iter().find_map(|(k, v)| {
        if k.ends_with(":episode_number") {
            v.parse::<u32>().ok()
        } else {
            None
        }
    })
}

fn subtree_file_hints(node: &MetadataNode) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![node.clone()];
    while let Some(current) = stack.pop() {
        let (url, size, children) = {
            let g = current.lock().unwrap();
            (g.url.clone(), g.file_size, g.sub_metadatas.clone())
        };
        if !url.is_empty() {
            out.push(format!("{url}\0{size}"));
        }
        stack.extend(children);
    }
    out.sort();
    out
}

pub fn compute_input_signature(
    node: &Metadata<()>,
    node_key: &str,
    top_level: bool,
    file_hints: &[String],
) -> String {
    let ep = episode_number_of(node)
        .map(|n| n.to_string())
        .unwrap_or_default();
    if !node.url.is_empty() {
        return scan_state_service::hash_signature(&[
            "file",
            &node.url,
            &node.file_size.to_string(),
            &ep,
        ]);
    }
    if top_level {
        scan_state_service::hash_signature(&["series", node_key])
    } else {
        scan_state_service::hash_signature(&["container", node_key, &file_hints.join("|")])
    }
}

#[derive(Clone)]
struct SessionVisit {
    handle: u64,
    node: MetadataNode,
    parent_handle: Option<u64>,
    level: u64,
    ordinal: usize,
}

fn collect_visits(root: &MetadataNode) -> Vec<SessionVisit> {
    let mut out = Vec::new();
    fn inner(
        parent: &MetadataNode,
        parent_handle: Option<u64>,
        level: u64,
        out: &mut Vec<SessionVisit>,
    ) {
        let children = parent.lock().unwrap().sub_metadatas.clone();
        let mut name_counts: HashMap<String, usize> = HashMap::new();
        for child in children {
            let (handle, name) = {
                let g = child.lock().unwrap();
                (g.rid, g.name.clone())
            };
            let ordinal = name_counts.entry(name).or_insert(0);
            let this_ordinal = *ordinal;
            *ordinal += 1;
            out.push(SessionVisit {
                handle,
                node: child.clone(),
                parent_handle,
                level,
                ordinal: this_ordinal,
            });
            inner(&child, Some(handle), level + 1, out);
        }
    }
    inner(root, None, 1, &mut out);
    out
}

fn collect_auxiliary_handles(root: &MetadataNode) -> HashSet<u64> {
    let mut aux = HashSet::new();
    fn walk(node: &MetadataNode, parent_aux: bool, aux: &mut HashSet<u64>) {
        let (handle, origin, children) = {
            let g = node.lock().unwrap();
            (g.rid, g.origin.clone(), g.sub_metadatas.clone())
        };
        let is_aux = parent_aux || !origin.trim().is_empty();
        if is_aux && handle != 0 {
            aux.insert(handle);
        }
        for child in children {
            walk(&child, is_aux, aux);
        }
    }
    walk(root, false, &mut aux);
    aux
}

fn max_session_handle(root: &MetadataNode) -> u64 {
    let mut max_id = root.lock().unwrap().rid;
    let mut stack = vec![root.clone()];
    while let Some(node) = stack.pop() {
        let (rid, children) = {
            let g = node.lock().unwrap();
            (g.rid, g.sub_metadatas.clone())
        };
        max_id = max_id.max(rid);
        stack.extend(children);
    }
    max_id
}

/// Clone a committed tree into fresh session handles, returning session_handle -> persistent_rid.
pub fn relabel_as_session_handles(root: &MetadataNode) -> HashMap<u64, u64> {
    let mut map = HashMap::new();
    let mut next = 0u64;
    fn inner(node: &MetadataNode, is_root: bool, next: &mut u64, map: &mut HashMap<u64, u64>) {
        let (old_rid, children) = {
            let g = node.lock().unwrap();
            (g.rid, g.sub_metadatas.clone())
        };
        let handle = if is_root {
            0
        } else {
            *next += 1;
            *next
        };
        if !is_root {
            map.insert(handle, old_rid);
        }
        node.lock().unwrap().rid = handle;
        for child in children {
            inner(&child, false, next, map);
        }
    }
    inner(root, true, &mut next, &mut map);
    map
}

struct PriorContext {
    by_key: HashMap<String, u64>,
    by_url: HashMap<String, u64>,
    legacy_name_to_rids: HashMap<String, Vec<u64>>,
    snapshots: HashMap<u64, Metadata<()>>,
    children_by_parent: HashMap<u64, Vec<u64>>,
    node_keys: HashMap<u64, String>,
    states: HashMap<u64, metadata_item_states::Model>,
}

fn read_snapshot_file(dir: &Path, rel_path: &str) -> Option<Metadata<()>> {
    let path = dir.join(rel_path).join(".metadata");
    let file = fs::File::open(&path).ok()?;
    let mut reader = std::io::BufReader::new(file);
    Metadata::bindecode_from(&mut reader)
        .ok()
        .map(|arc| arc.lock().unwrap().clone())
}

async fn load_prior_context(
    db: &DatabaseConnection,
    metadata_dir: &Path,
    lid: u64,
    restrict_rids: Option<&[u64]>,
) -> Result<PriorContext, ReconcileError> {
    let rows_vec = resources::Entity::find()
        .filter(resources::Column::Lid.eq(lid))
        .all(db)
        .await?;

    // In targeted refresh only snapshots belonging to the target subtrees can be
    // hydrated or cloned. Avoid reading the whole library's snapshot files.
    let snapshot_filter: Option<HashSet<u64>> = restrict_rids.map(|roots| {
        let mut children_by_parent: HashMap<u64, Vec<u64>> = HashMap::new();
        for row in &rows_vec {
            if let Some(parent) = row.parent_rid {
                children_by_parent.entry(parent).or_default().push(row.rid);
            }
        }
        let mut allowed: HashSet<u64> = roots.iter().copied().collect();
        let mut queue: VecDeque<u64> = allowed.iter().copied().collect();
        while let Some(parent) = queue.pop_front() {
            if let Some(children) = children_by_parent.get(&parent) {
                for child in children {
                    if allowed.insert(*child) {
                        queue.push_back(*child);
                    }
                }
            }
        }
        allowed
    });

    let index_rows = if rows_vec.is_empty() {
        Vec::new()
    } else {
        metadata_indexes::Entity::find()
            .filter(metadata_indexes::Column::Mid.is_in(rows_vec.iter().map(|r| r.rid)))
            .all(db)
            .await?
    };
    let index_map: HashMap<u64, metadata_indexes::Model> =
        index_rows.into_iter().map(|i| (i.mid, i)).collect();

    let mut snapshots = HashMap::new();
    let mut by_key = HashMap::new();
    let mut by_url = HashMap::new();
    let mut legacy_name_to_rids: HashMap<String, Vec<u64>> = HashMap::new();
    let mut children_by_parent: HashMap<u64, Vec<u64>> = HashMap::new();
    let mut node_keys = HashMap::new();

    for row in rows_vec {
        let rid = row.rid;
        let need_snapshot = snapshot_filter
            .as_ref()
            .is_none_or(|set| set.contains(&rid));
        let snapshot = if need_snapshot {
            index_map
                .get(&rid)
                .and_then(|idx| read_snapshot_file(metadata_dir, &idx.path))
        } else {
            None
        };
        if let Some(key) = &row.node_key {
            by_key.entry(key.clone()).or_insert(rid);
            node_keys.insert(rid, key.clone());
        } else if let Some(snap) = &snapshot
            && snap.extend.contains_key(ORIGIN_KEY_FIELD)
        {
            let key = compute_node_key(snap, "root", 0);
            node_keys.insert(rid, key);
        }
        if let Some(snap) = &snapshot
            && !snap.url.is_empty()
        {
            by_url.entry(snap.url.clone()).or_insert(rid);
        }
        if row.parent_rid.is_none() && row.node_key.is_none() {
            let name = snapshot
                .as_ref()
                .map(|s| s.name.clone())
                .filter(|n| !n.is_empty())
                .or_else(|| row.name.clone())
                .unwrap_or_default();
            if !name.is_empty() {
                legacy_name_to_rids.entry(name).or_default().push(rid);
            }
        }
        if let Some(p) = row.parent_rid {
            children_by_parent.entry(p).or_default().push(rid);
        }
        if let Some(snap) = snapshot {
            snapshots.insert(rid, snap);
        }
    }

    // Sort legacy candidates deterministically so claiming is reproducible.
    for list in legacy_name_to_rids.values_mut() {
        list.sort_unstable();
    }

    let states = scan_state_service::load_item_states_for_library_db(db, lid).await?;

    Ok(PriorContext {
        by_key,
        by_url,
        legacy_name_to_rids,
        snapshots,
        children_by_parent,
        node_keys,
        states,
    })
}

fn clone_prior_subtree(
    prior_rid: u64,
    prior: &PriorContext,
    next_session: &mut u64,
    matched_rids: &mut HashMap<u64, u64>,
) -> Option<MetadataNode> {
    let snap = prior.snapshots.get(&prior_rid)?;
    let mut cloned = snap.clone();
    *next_session += 1;
    let new_handle = *next_session;
    cloned.rid = new_handle;
    cloned.sub_metadatas.clear();
    matched_rids.insert(new_handle, prior_rid);

    let mut children = Vec::new();
    if let Some(child_ids) = prior.children_by_parent.get(&prior_rid) {
        for child_id in child_ids {
            if let Some(child_node) =
                clone_prior_subtree(*child_id, prior, next_session, matched_rids)
            {
                children.push(child_node);
            }
        }
    }
    cloned.sub_metadatas = children;
    Some(Arc::new(Mutex::new(cloned)))
}

pub async fn prepare_scan_metadata_db(
    db: &DatabaseConnection,
    metadata_dir: &Path,
    lid: u64,
    root: &MetadataNode,
    opts: &PrepareOptions,
) -> Result<PreparedMetadataPlan, ReconcileError> {
    prepare_scan_metadata_with_known(db, metadata_dir, lid, root, opts, &HashMap::new()).await
}

/// Variant used by Refresh mode where the candidate tree was loaded directly from
/// committed DB nodes, so `known_rids` already maps session handles -> persistent rids.
pub async fn prepare_scan_metadata_with_known(
    db: &DatabaseConnection,
    metadata_dir: &Path,
    lid: u64,
    root: &MetadataNode,
    opts: &PrepareOptions,
    known_rids: &HashMap<u64, u64>,
) -> Result<PreparedMetadataPlan, ReconcileError> {
    let mode = opts.mode;
    let target_rids = opts.target_rids.as_slice();
    let force = opts.force;
    let ttl_secs = opts.ttl_secs;
    let enrichment_signature = opts.enrichment_signature.as_str();
    let restrict_rids =
        (mode == ScanMode::Refresh && !target_rids.is_empty()).then_some(target_rids);
    let prior = load_prior_context(db, metadata_dir, lid, restrict_rids).await?;
    let mut matched_rids: HashMap<u64, u64> = known_rids.clone();
    let mut claimed: HashSet<u64> = matched_rids.values().copied().collect();

    // Phase A: match existing committed rows onto candidate nodes by stable key,
    // file URL, then unambiguous legacy top-level name.
    let initial_visits = collect_visits(root);
    for visit in &initial_visits {
        let handle = visit.handle;
        if matched_rids.contains_key(&handle) {
            continue;
        }
        let (node_key, url) = {
            let g = visit.node.lock().unwrap();
            (compute_node_key(&g, "root", visit.ordinal), g.url.clone())
        };
        // Note: non-root virtual nodes also match by parent key below during phase B;
        // url matches work for all file-backed nodes immediately.
        let mut found = prior.by_key.get(&node_key).copied();
        if found.is_none() && !url.is_empty() {
            found = prior.by_url.get(&url).copied();
        }
        if let Some(rid) = found
            && !claimed.contains(&rid)
        {
            matched_rids.insert(handle, rid);
            claimed.insert(rid);
        }
    }

    // Parent-key aware second matching pass for non-root virtual containers (like Season)
    // that don't carry their own URL.
    fn match_children_recursive(
        node: &MetadataNode,
        parent_key: &str,
        prior: &PriorContext,
        matched_rids: &mut HashMap<u64, u64>,
        claimed: &mut HashSet<u64>,
    ) {
        let children = node.lock().unwrap().sub_metadatas.clone();
        let mut name_counts: HashMap<String, usize> = HashMap::new();
        for child in children {
            let (handle, name, url) = {
                let g = child.lock().unwrap();
                (g.rid, g.name.clone(), g.url.clone())
            };
            let ordinal_slot = name_counts.entry(name.clone()).or_insert(0);
            let ordinal = *ordinal_slot;
            *ordinal_slot += 1;
            let key = compute_node_key(&child.lock().unwrap(), parent_key, ordinal);
            let child_key_for_recursion = key.clone();
            let already = matched_rids.contains_key(&handle);
            if !already {
                let mut found = prior.by_key.get(&key).copied();
                if found.is_none() && !url.is_empty() {
                    found = prior.by_url.get(&url).copied();
                }
                if found.is_none() {
                    let is_top = parent_key == "root";
                    if is_top && let Some(list) = prior.legacy_name_to_rids.get(&name) {
                        found = list.iter().copied().find(|r| !claimed.contains(r));
                    }
                }
                if let Some(rid) = found
                    && claimed.insert(rid)
                {
                    matched_rids.insert(handle, rid);
                }
            }
            match_children_recursive(
                &child,
                &child_key_for_recursion,
                prior,
                matched_rids,
                claimed,
            );
        }
    }
    let root_parent_key = "root".to_string();
    match_children_recursive(
        root,
        &root_parent_key,
        &prior,
        &mut matched_rids,
        &mut claimed,
    );

    // Inject previously persisted provider-owned auxiliary subtrees (marked by a
    // non-empty `origin` field on their root, e.g. Cast/Staff containers) that are
    // absent from the freshly rebuilt local tree, so skipping a clean online scrape
    // does not lose them. Reconcile maps them back to their original persistent rids.
    let mut next_session = max_session_handle(root);
    inject_aux_recursive(root, "root", &prior, &mut next_session, &mut matched_rids);

    // Phase B: re-collect all visits (now including injected auxiliary subtrees) and
    // compute canonical node keys and local input signatures.
    let visits = collect_visits(root);
    let mut key_by_handle: HashMap<u64, String> = HashMap::new();
    let mut plan = PreparedMetadataPlan {
        matched_rids: matched_rids.clone(),
        ..Default::default()
    };

    for visit in &visits {
        let parent_key = visit
            .parent_handle
            .and_then(|ph| key_by_handle.get(&ph).cloned())
            .unwrap_or_else(|| "root".to_string());
        let node_key = compute_node_key(&visit.node.lock().unwrap(), &parent_key, visit.ordinal);
        let hints = if visit.node.lock().unwrap().url.is_empty() {
            subtree_file_hints(&visit.node)
        } else {
            Vec::new()
        };
        let input_sig = {
            let g = visit.node.lock().unwrap();
            compute_input_signature(&g, &node_key, visit.parent_handle.is_none(), &hints)
        };
        key_by_handle.insert(visit.handle, node_key.clone());
        plan.node_keys.insert(visit.handle, node_key);
        plan.input_signatures.insert(visit.handle, input_sig);
    }

    // Target scope by persistent target rids, expanded to descendant session handles.
    let target_persistent: HashSet<u64> = target_rids.iter().copied().collect();
    let mut in_target_scope: HashSet<u64> = HashSet::new();
    let mut children_handles: HashMap<u64, Vec<u64>> = HashMap::new();
    for visit in &visits {
        if let Some(ph) = visit.parent_handle {
            children_handles.entry(ph).or_default().push(visit.handle);
        }
        if !target_persistent.is_empty()
            && matched_rids
                .get(&visit.handle)
                .is_some_and(|rid| target_persistent.contains(rid))
        {
            in_target_scope.insert(visit.handle);
        }
    }
    if !target_persistent.is_empty() {
        let mut queue: VecDeque<u64> = in_target_scope.iter().copied().collect();
        while let Some(h) = queue.pop_front() {
            if let Some(kids) = children_handles.get(&h) {
                for k in kids {
                    if in_target_scope.insert(*k) {
                        queue.push_back(*k);
                    }
                }
            }
        }
        let mut list: Vec<u64> = in_target_scope.iter().copied().collect();
        list.sort_unstable();
        plan.target_handles = list;
    }

    let now = Utc::now().naive_utc();
    let explicit_refresh = mode == ScanMode::Refresh && !target_rids.is_empty();
    let auxiliary_handles = collect_auxiliary_handles(root);
    let mut dirty_set: HashSet<u64> = HashSet::new();
    for visit in &visits {
        let unrestricted = target_rids.is_empty();
        if !unrestricted && !in_target_scope.contains(&visit.handle) {
            continue;
        }
        if auxiliary_handles.contains(&visit.handle) {
            continue;
        }
        let state = matched_rids
            .get(&visit.handle)
            .and_then(|rid| prior.states.get(rid));
        let input_sig = &plan.input_signatures[&visit.handle];
        if scan_state_service::dirty_reason(
            state,
            input_sig,
            enrichment_signature,
            now,
            ttl_secs,
            force,
            explicit_refresh,
        )
        .is_some()
        {
            dirty_set.insert(visit.handle);
        }
    }
    let mut dirty_handles: Vec<u64> = dirty_set.iter().copied().collect();
    dirty_handles.sort_unstable();
    plan.dirty_handles = dirty_handles;

    // Hydrate clean or matched nodes with previous committed metadata so clean items
    // that skip online scraping retain their full fields and display names.
    for visit in &visits {
        let Some(prior_rid) = matched_rids.get(&visit.handle) else {
            continue;
        };
        let Some(prev) = prior.snapshots.get(prior_rid) else {
            continue;
        };
        let is_clean = !dirty_set.contains(&visit.handle);
        let mut node = visit.node.lock().unwrap();
        for (k, v) in &prev.extend {
            node.extend.entry(k.clone()).or_insert_with(|| v.clone());
        }
        if (node.description.is_empty() || is_clean) && !prev.description.is_empty() {
            node.description = prev.description.clone();
        }
        if node.cover_file_map_id.is_none() {
            node.cover_file_map_id = prev.cover_file_map_id;
        }
        if node.data_file_map_id.is_none() {
            node.data_file_map_id = prev.data_file_map_id;
        }
        if node.origin.is_empty() {
            node.origin = prev.origin.clone();
        }
        if is_clean && !prev.name.is_empty() {
            node.name = prev.name.clone();
        }
        node.lid = lid;
    }

    Ok(plan)
}

fn inject_aux_recursive(
    node: &MetadataNode,
    parent_key: &str,
    prior: &PriorContext,
    next_session: &mut u64,
    matched_rids: &mut HashMap<u64, u64>,
) {
    let current_prior = {
        let g = node.lock().unwrap();
        g.rid
    };
    // `node.rid` here is a session handle; find prior rid from matched_rids.
    let Some(&prior_rid) = matched_rids.get(&current_prior) else {
        // Still recurse children; they may match independently.
        let children = node.lock().unwrap().sub_metadatas.clone();
        let mut name_counts: HashMap<String, usize> = HashMap::new();
        for child in children {
            let child_key = {
                let g = child.lock().unwrap();
                let name = g.name.clone();
                let slot = name_counts.entry(name).or_insert(0);
                let o = *slot;
                *slot += 1;
                compute_node_key(&g, parent_key, o)
            };
            inject_aux_recursive(&child, &child_key, prior, next_session, matched_rids);
        }
        return;
    };

    let base_key = prior_key_for(prior_rid, prior, parent_key);
    let candidate_children = node.lock().unwrap().sub_metadatas.clone();
    let mut candidate_keys = HashSet::new();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for c in &candidate_children {
        let name = c.lock().unwrap().name.clone();
        let slot = counts.entry(name).or_insert(0);
        let o = *slot;
        *slot += 1;
        candidate_keys.insert(compute_node_key(&c.lock().unwrap(), &base_key, o));
    }

    if let Some(prior_children) = prior.children_by_parent.get(&prior_rid) {
        let mut to_inject = Vec::new();
        let mut pcounts: HashMap<String, usize> = HashMap::new();
        for pc_rid in prior_children {
            let Some(snap) = prior.snapshots.get(pc_rid) else {
                continue;
            };
            let name = snap.name.clone();
            let slot = pcounts.entry(name).or_insert(0);
            let o = *slot;
            *slot += 1;
            // Provider auxiliary containers carry a non-empty `origin` marker.
            if snap.origin.trim().is_empty() {
                continue;
            }
            let pc_key = compute_node_key(snap, &base_key, o);
            if !candidate_keys.contains(&pc_key) {
                to_inject.push(*pc_rid);
            }
        }
        if !to_inject.is_empty() {
            let mut new_children = candidate_children.clone();
            for pc_rid in to_inject {
                if let Some(cloned) = clone_prior_subtree(pc_rid, prior, next_session, matched_rids)
                {
                    new_children.push(cloned);
                }
            }
            node.lock().unwrap().sub_metadatas = new_children;
        }
    }

    let children_after = node.lock().unwrap().sub_metadatas.clone();
    let mut recount: HashMap<String, usize> = HashMap::new();
    for child in children_after {
        let child_key = {
            let g = child.lock().unwrap();
            let slot = recount.entry(g.name.clone()).or_insert(0);
            let o = *slot;
            *slot += 1;
            compute_node_key(&g, &base_key, o)
        };
        inject_aux_recursive(&child, &child_key, prior, next_session, matched_rids);
    }
}

fn prior_key_for(prior_rid: u64, prior: &PriorContext, fallback: &str) -> String {
    prior
        .node_keys
        .get(&prior_rid)
        .cloned()
        .unwrap_or_else(|| fallback.to_string())
}

async fn load_index_map(
    db: &DatabaseConnection,
    rids: &[u64],
) -> Result<HashMap<u64, String>, ReconcileError> {
    if rids.is_empty() {
        return Ok(HashMap::new());
    }
    let indexes = metadata_indexes::Entity::find()
        .filter(metadata_indexes::Column::Mid.is_in(rids.iter().copied()))
        .all(db)
        .await?;
    Ok(indexes.into_iter().map(|i| (i.mid, i.path)).collect())
}

fn build_children_map(rows: Vec<resources::Model>) -> HashMap<u64, Vec<resources::Model>> {
    let mut children_map: HashMap<u64, Vec<resources::Model>> = HashMap::new();
    for row in rows {
        if let Some(p) = row.parent_rid {
            children_map.entry(p).or_default().push(row);
        }
    }
    for list in children_map.values_mut() {
        list.sort_by_key(|r| r.rid);
    }
    children_map
}

fn load_subtree_from_maps(
    root_row: &resources::Model,
    children_map: &HashMap<u64, Vec<resources::Model>>,
    index_map: &HashMap<u64, String>,
    metadata_dir: &Path,
    max_depth: usize,
) -> MetadataNode {
    let root_node = load_snapshot_node(root_row, index_map, metadata_dir);
    let mut queue = VecDeque::new();
    queue.push_back((root_row.rid, root_node.clone(), 1usize));

    while let Some((parent_rid, parent_node, depth)) = queue.pop_front() {
        if depth >= max_depth {
            continue;
        }
        if let Some(child_rows) = children_map.get(&parent_rid) {
            for child_row in child_rows {
                let child_node = load_snapshot_node(child_row, index_map, metadata_dir);
                parent_node
                    .lock()
                    .unwrap()
                    .sub_metadatas
                    .push(child_node.clone());
                queue.push_back((child_row.rid, child_node, depth + 1));
            }
        }
    }
    root_node
}

pub async fn load_managed_subtree_db(
    db: &DatabaseConnection,
    metadata_dir: &Path,
    root_row: &resources::Model,
    max_depth: usize,
) -> Result<MetadataNode, ReconcileError> {
    let lid = root_row.lid.unwrap_or(0);
    let rows = resources::Entity::find()
        .filter(resources::Column::Lid.eq(lid))
        .all(db)
        .await?;
    let rids: Vec<u64> = rows.iter().map(|r| r.rid).collect();
    let index_map = load_index_map(db, &rids).await?;
    let children_map = build_children_map(rows);
    Ok(load_subtree_from_maps(
        root_row,
        &children_map,
        &index_map,
        metadata_dir,
        max_depth,
    ))
}

fn load_snapshot_node(
    row: &resources::Model,
    index_map: &HashMap<u64, String>,
    metadata_dir: &Path,
) -> MetadataNode {
    let mut meta = index_map
        .get(&row.rid)
        .and_then(|path| read_snapshot_file(metadata_dir, path))
        .unwrap_or_else(|| Metadata {
            name: row.name.clone().unwrap_or_default(),
            description: row.description.clone().unwrap_or_default(),
            ..Default::default()
        });
    meta.rid = row.rid;
    meta.lid = row.lid.unwrap_or(meta.lid);
    if meta.cover_file_map_id.is_none() {
        meta.cover_file_map_id = row.cover;
    }
    if library_node::is_root_row(row) {
        meta.metadata_type = MetadataType::Virtual;
        if meta.origin.is_empty() {
            meta.origin = library_node::ORIGIN.to_string();
        }
        if meta.name.is_empty() {
            meta.name = row.name.clone().unwrap_or_default();
        }
    }
    Arc::new(Mutex::new(meta))
}

pub async fn load_committed_roots_db(
    db: &DatabaseConnection,
    metadata_dir: &Path,
    lid: Option<u64>,
    max_depth: usize,
) -> Result<Vec<MetadataNode>, ReconcileError> {
    // Top-level metadata nodes are children of the persistent library root
    // resource, not rows with a NULL parent.
    let mut root_query = resources::Entity::find()
        .filter(resources::Column::NodeKey.starts_with(library_node::NODE_KEY_PREFIX));
    if let Some(lid) = lid {
        root_query = root_query.filter(resources::Column::Lid.eq(lid));
    }
    let library_roots = root_query.all(db).await?;
    let library_root_rids: Vec<u64> = library_roots.iter().map(|row| row.rid).collect();
    if library_root_rids.is_empty() {
        return Ok(Vec::new());
    }

    let mut query = resources::Entity::find()
        .filter(resources::Column::ParentRid.is_in(library_root_rids))
        .filter(resources::Column::NodeKey.is_not_null());
    if let Some(lid) = lid {
        query = query.filter(resources::Column::Lid.eq(lid));
    }
    let mut roots = query.all(db).await?;
    if roots.is_empty() {
        return Ok(Vec::new());
    }
    roots.sort_by_key(|row| row.rid);

    let mut rows_query = resources::Entity::find();
    if let Some(lid) = lid {
        rows_query = rows_query.filter(resources::Column::Lid.eq(lid));
    }
    let rows = rows_query.all(db).await?;
    let rids: Vec<u64> = rows.iter().map(|r| r.rid).collect();
    let index_map = load_index_map(db, &rids).await?;
    let children_map = build_children_map(rows);

    let mut out = Vec::with_capacity(roots.len());
    for row in &roots {
        out.push(load_subtree_from_maps(
            row,
            &children_map,
            &index_map,
            metadata_dir,
            max_depth,
        ));
    }
    Ok(out)
}

pub async fn load_committed_subtrees_by_rids_db(
    db: &DatabaseConnection,
    metadata_dir: &Path,
    lid: u64,
    target_rids: &[u64],
    max_depth: usize,
) -> Result<Vec<MetadataNode>, ReconcileError> {
    let root_rows = resources::Entity::find()
        .filter(resources::Column::Lid.eq(lid))
        .filter(resources::Column::NodeKey.is_not_null())
        .filter(resources::Column::Rid.is_in(target_rids.iter().copied()))
        .all(db)
        .await?;
    if root_rows.is_empty() {
        return Ok(Vec::new());
    }
    let mut root_rows = root_rows;
    root_rows.sort_by_key(|row| row.rid);

    let rows = resources::Entity::find()
        .filter(resources::Column::Lid.eq(lid))
        .all(db)
        .await?;
    let rids: Vec<u64> = rows.iter().map(|r| r.rid).collect();
    let index_map = load_index_map(db, &rids).await?;
    let children_map = build_children_map(rows);

    let mut out = Vec::with_capacity(root_rows.len());
    for row in &root_rows {
        out.push(load_subtree_from_maps(
            row,
            &children_map,
            &index_map,
            metadata_dir,
            max_depth,
        ));
    }
    Ok(out)
}

fn is_safe_numeric_rel_path(rel: &str) -> bool {
    !rel.is_empty()
        && rel
            .split('/')
            .all(|seg| !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_digit()))
}

async fn ensure_tag_id<C: ConnectionTrait>(
    db: &C,
    group_label: &str,
    label: &str,
) -> Result<u64, sea_orm::DbErr> {
    let group = tag_groups::Entity::find()
        .filter(tag_groups::Column::Text.eq(group_label))
        .one(db)
        .await?;
    let tgid = match group {
        Some(g) => g.tgid,
        None => match (tag_groups::ActiveModel {
            text: Set(group_label.to_string()),
            create_datetime: Set(Utc::now().naive_utc()),
            ..Default::default()
        })
        .insert(db)
        .await
        {
            Ok(g) => g.tgid,
            Err(_) => tag_groups::Entity::find()
                .filter(tag_groups::Column::Text.eq(group_label))
                .one(db)
                .await?
                .map(|g| g.tgid)
                .ok_or_else(|| sea_orm::DbErr::Custom("failed to create tag group".into()))?,
        },
    };

    let tag = tags::Entity::find()
        .filter(tags::Column::Tgid.eq(tgid))
        .filter(tags::Column::Text.eq(label))
        .one(db)
        .await?;
    match tag {
        Some(t) => Ok(t.tid),
        None => match (tags::ActiveModel {
            tgid: Set(tgid),
            text: Set(label.to_string()),
            create_datetime: Set(Utc::now().naive_utc()),
            ..Default::default()
        })
        .insert(db)
        .await
        {
            Ok(t) => Ok(t.tid),
            Err(_) => Ok(tags::Entity::find()
                .filter(tags::Column::Tgid.eq(tgid))
                .filter(tags::Column::Text.eq(label))
                .one(db)
                .await?
                .map(|t| t.tid)
                .ok_or_else(|| sea_orm::DbErr::Custom("failed to create tag".into()))?),
        },
    }
}

pub async fn store_reconciled_metadata(
    request: ReconcileRequest,
) -> Result<ReconcileReport, ReconcileError> {
    let db = crate::get_db_connection().await;
    let metadata_dir = PathBuf::from(
        &Configuration::get_global_configuration()
            .cosmox
            .scanner
            .metadata_path,
    );
    store_reconciled_metadata_at_db(&db, &metadata_dir, request).await
}

pub async fn store_reconciled_metadata_at_db(
    db: &DatabaseConnection,
    metadata_dir: &Path,
    request: ReconcileRequest,
) -> Result<ReconcileReport, ReconcileError> {
    fs::create_dir_all(metadata_dir)
        .map_err(|e| ReconcileError::Storage(format!("create metadata dir failed: {e}")))?;

    let library = libraries::Entity::find_by_id(request.lid)
        .one(db)
        .await?
        .ok_or_else(|| {
            ReconcileError::InvalidScope(format!("library {} not found", request.lid))
        })?;

    let existing_rows_vec = resources::Entity::find()
        .filter(resources::Column::Lid.eq(request.lid))
        .all(db)
        .await?;
    let existing_by_rid: HashMap<u64, resources::Model> = existing_rows_vec
        .iter()
        .map(|r| (r.rid, r.clone()))
        .collect();
    let mut existing_by_key: HashMap<String, u64> = HashMap::new();
    for row in &existing_rows_vec {
        if let Some(k) = &row.node_key {
            existing_by_key.entry(k.clone()).or_insert(row.rid);
        }
    }

    let existing_rids: Vec<u64> = existing_rows_vec.iter().map(|r| r.rid).collect();
    let old_indexes = if existing_rids.is_empty() {
        Vec::new()
    } else {
        metadata_indexes::Entity::find()
            .filter(metadata_indexes::Column::Mid.is_in(existing_rids))
            .all(db)
            .await?
    };
    let old_index_map: HashMap<u64, metadata_indexes::Model> =
        old_indexes.into_iter().map(|i| (i.mid, i)).collect();

    let visits = collect_visits(&request.root);
    let mut node_keys: HashMap<u64, String> = HashMap::new();
    let mut used_keys: HashSet<String> = HashSet::new();
    for visit in &visits {
        let parent_key = visit
            .parent_handle
            .and_then(|ph| node_keys.get(&ph).cloned())
            .unwrap_or_else(|| "root".to_string());
        let base_key = request
            .plan
            .node_keys
            .get(&visit.handle)
            .cloned()
            .filter(|k| k.starts_with("origin:") || k.starts_with("url:"))
            .unwrap_or_else(|| {
                compute_node_key(&visit.node.lock().unwrap(), &parent_key, visit.ordinal)
            });
        let key = if used_keys.contains(&base_key) {
            format!("{base_key}#dup-{}", visit.handle)
        } else {
            base_key
        };
        used_keys.insert(key.clone());
        node_keys.insert(visit.handle, key);
    }

    let dirty_set: HashSet<u64> = request.plan.dirty_handles.iter().copied().collect();
    let mut counts = ScanCounts {
        discovered: visits.len() as u64,
        ..Default::default()
    };
    let mut final_rid_by_handle: HashMap<u64, u64> = HashMap::new();
    let mut claimed_existing: HashSet<u64> = HashSet::new();
    let mut files_to_write: Vec<(u64, MetadataNode)> = Vec::new();
    let mut newly_inserted: Vec<(u64, u64)> = Vec::new();
    let mut cleanup_old_paths: Vec<String> = Vec::new();

    let txn = db.begin().await?;
    let library_root = library_node::ensure_root_db(&txn, &library).await?;
    let library_root_rid = library_root.rid;

    for (idx, visit) in visits.iter().enumerate() {
        if idx % 128 == 0
            && let Some(cancel_rx) = &request.cancel_rx
            && *cancel_rx.borrow()
        {
            txn.rollback().await?;
            return Err(ReconcileError::Cancelled);
        }
        let handle = visit.handle;
        let mut prior_rid = request
            .plan
            .matched_rids
            .get(&handle)
            .copied()
            .filter(|rid| existing_by_rid.contains_key(rid) && !claimed_existing.contains(rid));
        if prior_rid.is_none() {
            prior_rid = existing_by_key
                .get(&node_keys[&handle])
                .copied()
                .filter(|rid| !claimed_existing.contains(rid));
        }

        if request.mode == ScanMode::Refresh && prior_rid.is_none() {
            // Metadata refresh never creates new top-level/tree entities from plugins.
            continue;
        }

        let parent_final_rid = match visit.parent_handle {
            Some(parent) => final_rid_by_handle.get(&parent).copied(),
            None => Some(library_root_rid),
        };

        // Apply queued path mappings sequentially so repeated fields have deterministic last-wins order.
        if let Some(mappings) = request.path_mapping.get(&handle)
            && !mappings.is_empty()
        {
            let mut resolved = Vec::with_capacity(mappings.len());
            for (field, url) in mappings {
                let pmid = file_service::push_item_link_db(&txn, url.clone()).await?;
                resolved.push((field.as_str(), pmid));
            }
            let mut node = visit.node.lock().unwrap();
            for (field, pmid) in resolved {
                match field {
                    "cover_file_map_id" => node.cover_file_map_id = Some(pmid),
                    "data_file_map_id" => node.data_file_map_id = Some(pmid),
                    _ => {}
                }
            }
        }

        let final_rid = if let Some(rid) = prior_rid {
            claimed_existing.insert(rid);
            let snapshot = visit.node.lock().unwrap().clone();
            let existing_model = &existing_by_rid[&rid];
            let truncated_description =
                truncate_description(Some(snapshot.description.clone()), DESCRIPTION_MAX_CHARS);
            let is_dirty = dirty_set.contains(&handle);
            let changed = is_dirty
                || existing_model.name.as_deref() != Some(snapshot.name.as_str())
                || existing_model.description != truncated_description
                || existing_model.cover != snapshot.cover_file_map_id
                || existing_model.level != visit.level
                || existing_model.parent_rid != parent_final_rid
                || existing_model.node_key.as_deref() != Some(node_keys[&handle].as_str());
            if changed {
                let mut active: resources::ActiveModel = existing_model.clone().into();
                active.name = Set(Some(snapshot.name.clone()));
                active.description = Set(truncated_description);
                active.lid = Set(Some(request.lid));
                active.cover = Set(snapshot.cover_file_map_id);
                active.level = Set(visit.level);
                active.parent_rid = Set(parent_final_rid);
                active.node_key = Set(Some(node_keys[&handle].clone()));
                active.last_update_datetime = Set(Utc::now().naive_utc());
                active.update(&txn).await?;

                upsert_index_row(&txn, rid, &rid.to_string(), old_index_map.get(&rid)).await?;
                if let Some(old) = old_index_map.get(&rid)
                    && old.path != rid.to_string()
                {
                    cleanup_old_paths.push(old.path.clone());
                }
                files_to_write.push((rid, visit.node.clone()));
                counts.updated += 1;
            } else {
                counts.unchanged += 1;
            }
            rid
        } else {
            let snapshot = visit.node.lock().unwrap().clone();
            let inserted = resources::ActiveModel {
                name: Set(Some(snapshot.name.clone())),
                description: Set(truncate_description(
                    Some(snapshot.description.clone()),
                    DESCRIPTION_MAX_CHARS,
                )),
                lid: Set(Some(request.lid)),
                cover: Set(snapshot.cover_file_map_id),
                level: Set(visit.level),
                parent_rid: Set(parent_final_rid),
                node_key: Set(Some(node_keys[&handle].clone())),
                create_datetime: Set(Utc::now().naive_utc()),
                last_update_datetime: Set(Utc::now().naive_utc()),
                ..Default::default()
            }
            .insert(&txn)
            .await?;
            let rid = inserted.rid;
            metadata_indexes::ActiveModel {
                mid: Set(rid),
                path: Set(rid.to_string()),
            }
            .insert(&txn)
            .await?;
            counts.added += 1;
            files_to_write.push((rid, visit.node.clone()));
            newly_inserted.push((handle, rid));
            rid
        };

        visit.node.lock().unwrap().rid = final_rid;
        visit.node.lock().unwrap().lid = request.lid;
        final_rid_by_handle.insert(handle, final_rid);
    }

    // Remove stale scanner-managed rows only after a complete filesystem scan of the library.
    if request.mode == ScanMode::Scan && request.scope == ScanScope::Library {
        let claimed: HashSet<u64> = final_rid_by_handle.values().copied().collect();
        let to_remove: Vec<u64> = existing_rows_vec
            .iter()
            .filter(|row| {
                !library_node::is_root_row(row)
                    && !claimed.contains(&row.rid)
                    && (row.node_key.is_some() || old_index_map.contains_key(&row.rid))
            })
            .map(|row| row.rid)
            .collect();
        if !to_remove.is_empty() {
            for rid in &to_remove {
                if let Some(idx) = old_index_map.get(rid) {
                    cleanup_old_paths.push(idx.path.clone());
                }
            }
            resources::Entity::delete_many()
                .filter(resources::Column::Rid.is_in(to_remove.clone()))
                .exec(&txn)
                .await?;
            counts.removed = to_remove.len() as u64;
        }
    }

    // Idempotent tag relation merge: only add tags supplied by this run, never drop
    // existing/manual relations, and avoid duplicate (rid, tid) pairs.
    for (handle, final_rid) in &final_rid_by_handle {
        let Some(labels) = request.tags.get(handle) else {
            continue;
        };
        if labels.is_empty() {
            continue;
        }
        let mut desired_tids: BTreeSet<u64> = BTreeSet::new();
        for (group_label, label) in labels {
            let tid = ensure_tag_id(&txn, group_label, label).await?;
            desired_tids.insert(tid);
        }
        let existing_links = resources_related_tags::Entity::find()
            .filter(resources_related_tags::Column::Rid.eq(*final_rid))
            .all(&txn)
            .await?;
        let mut existing_tids = HashSet::new();
        for link in existing_links {
            if !existing_tids.insert(link.tid) {
                resources_related_tags::Entity::delete_by_id(link.rrtid)
                    .exec(&txn)
                    .await?;
            }
        }
        for tid in desired_tids {
            if !existing_tids.contains(&tid) {
                resources_related_tags::ActiveModel {
                    rid: Set(*final_rid),
                    tid: Set(tid),
                    ..Default::default()
                }
                .insert(&txn)
                .await?;
            }
        }
    }

    // Persist scrape state facts for handles we asked providers to scrape.
    for session_handle in &request.plan.dirty_handles {
        let Some(final_rid) = final_rid_by_handle.get(session_handle).copied() else {
            continue;
        };
        let input_sig = request
            .plan
            .input_signatures
            .get(session_handle)
            .cloned()
            .unwrap_or_default();
        let succeeded = request.enrich_error.is_none();
        let update = ItemStateUpdate {
            status: if succeeded {
                item_status::CLEAN.to_string()
            } else {
                item_status::FAILED.to_string()
            },
            input_signature: input_sig,
            enrichment_signature: request.enrichment_signature.clone(),
            last_error: request.enrich_error.clone(),
            succeeded,
        };
        scan_state_service::upsert_item_state_db(&txn, final_rid, &update).await?;
    }

    // Provider-created auxiliary nodes (e.g. Cast/Staff) are not part of the
    // dirty scrape plan. Mark them clean immediately so the next scan does not
    // treat them as never-scraped targets.
    for (handle, rid) in &newly_inserted {
        if request.plan.dirty_handles.contains(handle) {
            continue;
        }
        let input_sig = request
            .plan
            .input_signatures
            .get(handle)
            .cloned()
            .unwrap_or_default();
        let update = ItemStateUpdate {
            status: item_status::CLEAN.to_string(),
            input_signature: input_sig,
            enrichment_signature: request.enrichment_signature.clone(),
            last_error: None,
            succeeded: true,
        };
        scan_state_service::upsert_item_state_db(&txn, *rid, &update).await?;
    }

    txn.commit().await?;

    counts.scraped = if request.enrich_error.is_none() {
        request
            .plan
            .dirty_handles
            .iter()
            .filter(|handle| final_rid_by_handle.contains_key(handle))
            .count() as u64
    } else {
        0
    };

    // Write flat .metadata files atomically after DB commit. Readers that miss a file
    // fall back to DB resource fields rather than failing the whole query.
    let mut report = ReconcileReport {
        counts,
        written_files: 0,
        file_warnings: Vec::new(),
    };
    let mut retained_paths: HashSet<String> = HashSet::new();
    for (rid, node) in &files_to_write {
        let rel = rid.to_string();
        retained_paths.insert(rel.clone());
        let dir = metadata_dir.join(&rel);
        if let Err(err) = fs::create_dir_all(&dir) {
            report
                .file_warnings
                .push(format!("mkdir {}: {err}", dir.display()));
            continue;
        }
        let encoded = match node.lock().unwrap().encode_no_child_to_vec() {
            Ok(bytes) => bytes,
            Err(err) => {
                report
                    .file_warnings
                    .push(format!("encode rid {rid}: {err}"));
                continue;
            }
        };
        let tmp_path = metadata_dir.join(format!(".metadata-{}.tmp", rid));
        let final_path = dir.join(".metadata");
        if let Err(err) =
            fs::write(&tmp_path, &encoded).and_then(|_| fs::rename(&tmp_path, &final_path))
        {
            report
                .file_warnings
                .push(format!("write {}: {err}", final_path.display()));
            continue;
        }
        report.written_files += 1;
    }

    // Remove obsolete nested/legacy metadata directories (only numeric relative paths).
    for old_rel in cleanup_old_paths {
        if !is_safe_numeric_rel_path(&old_rel) || retained_paths.contains(&old_rel) {
            continue;
        }
        let old_dir = metadata_dir.join(&old_rel);
        if old_dir.exists()
            && let Err(err) = fs::remove_dir_all(&old_dir)
            && err.kind() != std::io::ErrorKind::NotFound
        {
            report
                .file_warnings
                .push(format!("cleanup {}: {err}", old_dir.display()));
        }
        if let Some(parent) = old_dir.parent()
            && parent != metadata_dir
            && parent.starts_with(metadata_dir)
        {
            let _ = fs::remove_dir(parent);
        }
    }

    Ok(report)
}

async fn upsert_index_row(
    txn: &sea_orm::DatabaseTransaction,
    rid: u64,
    rel_path: &str,
    existing: Option<&metadata_indexes::Model>,
) -> Result<(), ReconcileError> {
    match existing {
        Some(row) => {
            let mut active: metadata_indexes::ActiveModel = row.clone().into();
            active.path = Set(rel_path.to_string());
            active.update(txn).await?;
        }
        None => {
            metadata_indexes::ActiveModel {
                mid: Set(rid),
                path: Set(rel_path.to_string()),
            }
            .insert(txn)
            .await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_level_series_signature_ignores_provider_display_name() {
        let local = Metadata::<()> {
            name: "Directory Title".into(),
            ..Default::default()
        };
        let provider = Metadata::<()> {
            name: "Provider Title".into(),
            ..Default::default()
        };
        assert_eq!(
            compute_input_signature(&local, "origin:stable", true, &[]),
            compute_input_signature(&provider, "origin:stable", true, &[])
        );
    }
}
