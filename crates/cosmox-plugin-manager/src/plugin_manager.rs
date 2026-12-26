use std::{
    collections::{HashMap, HashSet},
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock, Mutex, RwLock, RwLockReadGuard, RwLockWriteGuard,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::{Result, anyhow};
use bytes::Bytes;
use common::default_constants::ascii_letters_number_separators;
use cosmox_api::event::cond::Cond;
use cosmox_configuration::Configuration;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{Mutex as AsyncMutex, OwnedMutexGuard},
};
use url::Url;
use wasmtime::component::ResourceTable;
use wasmtime::{Engine, Store};
use wasmtime_wasi_http::WasiHttpCtx;

pub use super::plugin_loader::bindings::cosmox::plugin::context as bindings_context;
pub use super::plugin_loader::bindings::cosmox::plugin::cosmox_types as bindings_cosmox_types;

use crate::{
    plugin_lifecycle::{PluginLifecycleHook, plugin_wasm_lifecycle},
    plugin_loader::{
        ComponentRunStates, CondRegistration, CosmoxPluginData, PluginLoadError, PluginLoader,
        bindings,
    },
    types::{
        LazyLoadPlugin, Plugin, PluginId, PluginName, PluginRaw, PluginWasmId, PluginWasmName,
        WasmComponent,
    },
};

use wasmtime_wasi::WasiCtxBuilder;

/// Errors related to plugin management and execution.
#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    #[error("Plugin '{0}' not found in the plugin manager.")]
    NotFound(String),

    #[error("Not authorized to manage plugins.")]
    Unauthorized,

    #[error("Plugin '{0}' is disabled.")]
    Disabled(String),

    #[error("Plugin '{0}' is already installed.")]
    AlreadyInstalled(String),

    #[error("Builtin plugin '{0}' cannot be uninstalled.")]
    BuiltinPlugin(String),

    #[error("Plugin failed to load: {0}")]
    LoadFailed(#[from] PluginLoadError),

    #[error("Wasm instantiation failed for '{0}': {1}")]
    WasmError(String, String),

    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("Failed to download from {url}. Remote HTTP status: {status}. Reason: {reason}")]
    HttpTransportError {
        url: Url,
        status: u16,
        reason: String,
    },

    #[error("Network transport connection lost for {url}. Details: {details}")]
    NetworkTransportError { url: Url, details: String },

    #[error("Stream transport abort. Details: {details}")]
    StreamTransportError { details: String },

    #[error("Local storage I/O system layer failure: {0}")]
    FileSystemError(String),

    #[error("Security block: Malicious relative path detected in tarball: {0}")]
    PathTraversalAttack(String),

    #[error("Plugin validation failed: {0}")]
    InvalidPluginPackage(String),

    /// Indicates an unexpected server-side issue.
    #[error("Internal server error: {0}")]
    InternalError(String),
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct PluginManagerState {
    enabled_plugins: Vec<PluginState>,
    #[serde(default)]
    plugin_configs: HashMap<PluginName, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginState {
    pub name: PluginName,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PluginWasmState {
    pub name: PluginWasmName,
}

/// Item returned by the plugin query API.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginQueryItem {
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub email: String,
    pub enabled: bool,
    /// "builtin" | "external" | "invalid"
    pub plugin_type: String,
    /// Error message when the plugin is in invalid state.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginConfig {
    pub id: String,
    pub name: String,
    pub settings: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginHealth {
    pub status: String,
    pub message: Option<String>,
    pub metrics: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotifyReport {
    pub succeeded: usize,
    pub errors: Vec<String>,
    /// True when a cancellation token interrupted dispatch or a running guest call.
    pub cancelled: bool,
}

/// Classification of a dispatch result, independent of the caller's domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DispatchOutcome {
    /// No listener was registered for the event.
    NoListeners,
    /// Every registered listener succeeded.
    Completed,
    /// Some listeners succeeded and some failed.
    Partial {
        succeeded: usize,
        errors: Vec<String>,
    },
    /// Every registered listener failed.
    Failed { errors: Vec<String> },
    /// A cancellation token interrupted dispatch.
    Cancelled,
}

impl NotifyReport {
    /// Classify the raw report into a dispatch outcome.
    pub fn outcome(&self) -> DispatchOutcome {
        if self.cancelled {
            return DispatchOutcome::Cancelled;
        }
        if self.errors.is_empty() {
            return if self.succeeded == 0 {
                DispatchOutcome::NoListeners
            } else {
                DispatchOutcome::Completed
            };
        }
        if self.succeeded == 0 {
            DispatchOutcome::Failed {
                errors: self.errors.clone(),
            }
        } else {
            DispatchOutcome::Partial {
                succeeded: self.succeeded,
                errors: self.errors.clone(),
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct PluginManager {
    /// wasm runtime engine
    pub engine: Engine,

    pub supported_media_types: HashSet<String>,

    pub plugin_loader: PluginLoader,

    pub stat: PluginManagerState,
}

/// A long-lived Store and its component instance.
///
/// The Store alone is not enough: component linear memory and globals belong to
/// the instance, so both must be kept and reused together.
struct WasmPluginInstance {
    store: Store<ComponentRunStates>,
    instance: bindings::PluginHostWorld,
}

/// One long-lived instance slot per wasm component.
///
/// The slot is kept in the map for as long as the component is loaded. A failed
/// or trapped instance is cleared in place so the next call can rebuild it and
/// replay its lifecycle. Removing the slot marks in-flight callers inactive.
struct PluginInstanceSlot {
    active: AtomicBool,
    instance: Arc<AsyncMutex<Option<WasmPluginInstance>>>,
}

static PLUGIN_INSTANCES: LazyLock<Mutex<HashMap<PluginWasmId, Arc<PluginInstanceSlot>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

static PLUGIN_MANAGER: LazyLock<RwLock<PluginManager>> = LazyLock::new(|| {
    let mut config = wasmtime::Config::new();
    config.wasm_component_model(true);
    config.wasm_component_model_async(true);

    let engine = Engine::new(&config).unwrap();
    let plugin_loader = PluginLoader::new(engine.clone());

    RwLock::new(PluginManager {
        engine,
        plugin_loader,
        supported_media_types: HashSet::<String>::new(),
        stat: PluginManagerState::default(),
    })
});

/// Install a process-wide rustls crypto provider.
///
/// `wasmtime-wasi-http` enables rustls' `ring` feature while reqwest enables
/// `aws-lc-rs`; when both features are present rustls cannot choose a default
/// provider on its own and panics on the first TLS connection. Install
/// aws-lc-rs once so both the host HTTP client and WASI HTTP use a
/// deterministic provider.
fn install_rustls_provider() {
    static INSTALL: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    INSTALL.get_or_init(|| {
        if rustls::crypto::aws_lc_rs::default_provider()
            .install_default()
            .is_err()
        {
            log::debug!("rustls CryptoProvider already installed");
        }
    });
}

/// Plugin Manager
///
/// Plugin Manager lifecycle:
///
/// ```text
///   uninit
///     │
///     ▼
///   load_plugin_manager_stat ──────► read persisted state
///     │
///     ▼
///   _init { load_enabled_plugins }
///                     │
///                     ├──► discover plugins (filesystem + builtin)
///                     ├──► filter by enabled_plugins
///                     ├──► alloc plugin IDs
///                     ├──► finalize_dependency_all
///                     │       ├──► resolve deps / conflicts
///                     │       └──► build reverse_dep map
///                     ├──► dependencies_analyzer
///                     │       └──► topological sort (Kahn) ──► parallel batches
///                     └──► for each batch:
///                             ├──► load_wasm (+ jit compile) ──► external
///                             ├──► run ──────► builtin
///                             └──► register_plugin (bind events)
///     │
///     ▼
///   lifecycle_manager
///          │
///          └──► for each loaded plugin:
///                  ├──► create one long-lived Store + instance
///                  ├──► run on_load / on_enable
///                  └──► reuse that instance for events and commands
/// ```
///
/// Plugin state lifecycle:
///
/// ```text
///   install ──────► enable ──────► load ──────► event dispatch ──────► disable ──────► unload ──────► uninstall
/// ```
// # Lock discipline
//
// The global [`PLUGIN_MANAGER`] is protected by an `RwLock` to allow
// concurrent readers. All access MUST follow these rules:
//
// 1. **Release the global lock before Wasm/plugin execution**: The
//    `PLUGIN_MANAGER` lock (read or write) MUST be released before entering
//    Wasm execution context (e.g., `call_on_event`, `instantiate_async`).
//    Holding it across a Wasm call can cause deadlock when the plugin calls
//    back into the host (e.g., `unregister_event_listener` through
//    [`Self::unbind_event_from_wasm`]). The per-instance async mutex in
//    `PluginInstanceSlot` is intentionally held across guest calls to serialize
//    access to one Store/instance; host callbacks must not re-enter the same
//    instance while that lock is held.
//
// 2. **Async functions should not use `&self`/`&mut self`**: Holding a
//    borrow across `.await` causes cross-await borrow issues (lifetime
//    violations). Use associated functions (no `&self`) and explicitly
//    acquire/release locks within the function body.
//
// 3. **Keep lock scopes narrow**: Always use a block `{ ... }` to bound
//    the lock scope. Never hold a lock longer than needed.
impl PluginManager {
    /// Acquire a read lock on `PLUGIN_MANAGER`.
    ///
    /// The guard MUST be dropped before entering any Wasm or plugin
    /// execution context (see lock discipline above).
    #[inline]
    pub fn get_plugin_manager() -> RwLockReadGuard<'static, PluginManager> {
        PLUGIN_MANAGER.read().unwrap()
    }

    /// Acquire a write lock on `PLUGIN_MANAGER`.
    ///
    /// The guard MUST be dropped before entering any Wasm or plugin
    /// execution context or before any `.await` point.
    #[inline]
    pub fn get_plugin_manager_mut() -> RwLockWriteGuard<'static, PluginManager> {
        PLUGIN_MANAGER.write().unwrap()
    }

    /// Initialize the plugin manager.
    ///
    /// Loads persisted plugin state, initializes all enabled plugins
    /// (dependency resolution + wasm compilation), then starts the
    /// runtime event loop for each wasm component.
    pub async fn init() {
        install_rustls_provider();
        {
            let plugin_manager_stat = PluginManager::load_plugin_manager_stat().await.unwrap();

            let mut plugin_manager = PluginManager::get_plugin_manager_mut();

            plugin_manager.stat = plugin_manager_stat;

            plugin_manager._init();

            log::info!("initialized plugin manager");
        } // Leaving the life cycle of `plugin_manager`

        // The lock of `plugin_manager` has been released
        // PluginManager::lifecycle_manager();
        // let local_set = LocalSet::new();
        // let fut = local_set
        //   .run_until(async {
        // tokio::task::spawn_local(PluginManager::lifecycle_manager()).await
        // });
        PluginManager::lifecycle_manager().await
    }

    /// Internal initialization: load all enabled plugins.
    fn _init(&mut self) {
        let enabled_plugins: HashSet<PluginName> =
            HashSet::from_iter(self.stat.enabled_plugins.iter().map(|x| x.name.clone()));

        let plugin_path = &Configuration::get_global_configuration().cosmox.plugin.path;

        let external_lz_plugins = self.plugin_loader.pre_load_external_plugins(plugin_path);
        let builtin_lz_plugins = self.plugin_loader.pre_load_builtin_plugins();

        let mut register_names = |new: Vec<LazyLoadPlugin>| {
            let start = self.plugin_loader.lazy_load_plugins_list.len();
            for (i, lz) in new.iter().enumerate() {
                let name = match lz {
                    LazyLoadPlugin::BuiltinPlugin { name, .. }
                    | LazyLoadPlugin::ExternalPlugin { name, .. }
                    | LazyLoadPlugin::InvalidPlugin { name, .. } => name.clone(),
                };
                self.plugin_loader
                    .lazy_load_plugins_names
                    .insert(name, start + i);
            }
            self.plugin_loader.lazy_load_plugins_list.extend(new);
        };

        register_names(external_lz_plugins);
        register_names(builtin_lz_plugins);

        let _plugins = self.plugin_loader.load_enabled_plugins(enabled_plugins);
    }

    /// Initialize a wasmtime Store for a given wasm component.
    ///
    /// Sets up WASI context, HTTP context, resource table, and plugin
    /// data (binding events, IDs).
    ///
    /// # Arguments
    /// * `engine` - Wasmtime engine.
    /// * `wasm_component` - The compiled wasm component to create a store for.
    ///
    /// # Returns
    /// * `Store<ComponentRunStates>` - Initialized store with full runtime context.
    fn init_wasm_store_fn(
        engine: Engine,
        wasm_component: WasmComponent,
    ) -> Store<ComponentRunStates> {
        // log::trace!("[Thread '{}' (ID: {:?})] Lazily initializing Store for ServiceKey {}. Cache size: {}",
        // current_thread_name, current_thread_id, task_service_key, cache_size);

        let wasi = WasiCtxBuilder::new().inherit_stdio().inherit_args().build();
        let state = ComponentRunStates {
            wasi_ctx: wasi,
            wasi_http_ctx: WasiHttpCtx::new(),
            resource_table: ResourceTable::new(),
            plugin_data: CosmoxPluginData {
                bind_events: Mutex::new(Vec::with_capacity(32)),
                plugin_id: wasm_component.plugin_id,
                wasm_id: wasm_component.id,
                name: wasm_component.name.clone(),
            },
        };
        Store::new(&engine, state)
    }

    fn instance_slot(wasm_id: PluginWasmId) -> Arc<PluginInstanceSlot> {
        PLUGIN_INSTANCES
            .lock()
            .unwrap()
            .entry(wasm_id)
            .or_insert_with(|| {
                Arc::new(PluginInstanceSlot {
                    active: AtomicBool::new(true),
                    instance: Arc::new(AsyncMutex::new(None)),
                })
            })
            .clone()
    }

    fn remove_instance_slot(wasm_id: PluginWasmId) {
        if let Some(slot) = PLUGIN_INSTANCES.lock().unwrap().remove(&wasm_id) {
            slot.active.store(false, Ordering::Release);
        }
    }

    fn remove_plugin_instances(plugin: &Plugin) {
        for wasm_component in Self::plugin_wasm_components(plugin) {
            Self::remove_instance_slot(wasm_component.id);
        }
    }

    /// Acquire the per-component instance slot and its async mutex.
    ///
    /// The returned guard serializes all guest calls for this component. The
    /// owned guard keeps the mutex alive even if the slot is removed while the
    /// caller is waiting.
    async fn lock_instance(
        wasm_component: &WasmComponent,
    ) -> Result<
        (
            Arc<PluginInstanceSlot>,
            OwnedMutexGuard<Option<WasmPluginInstance>>,
        ),
        PluginError,
    > {
        let slot = Self::instance_slot(wasm_component.id);
        let guard = slot.instance.clone().lock_owned().await;
        if !slot.active.load(Ordering::Acquire) {
            return Err(PluginError::WasmError(
                wasm_component.name.to_string(),
                "plugin instance is no longer active".to_string(),
            ));
        }
        Ok((slot, guard))
    }

    async fn instantiate_instance(
        wasm_component: &WasmComponent,
    ) -> Result<WasmPluginInstance, PluginError> {
        let engine = Self::get_wasm_engine();
        let mut store = Self::init_wasm_store_fn(engine, wasm_component.clone());
        let instance = bindings::PluginHostWorld::instantiate_async(
            &mut store,
            &wasm_component.component,
            &wasm_component.linker,
        )
        .await
        .map_err(|err| PluginError::WasmError(wasm_component.name.to_string(), err.to_string()))?;
        Ok(WasmPluginInstance { store, instance })
    }

    /// Create a fresh Store/instance and replay `on_load`/`on_enable` when the
    /// slot is empty. This is the recovery path after a trap or cancellation.
    async fn ensure_instance_ready(
        instance: &mut Option<WasmPluginInstance>,
        wasm_component: &WasmComponent,
    ) -> Result<(), PluginError> {
        if instance.is_some() {
            return Ok(());
        }

        let mut new_instance = Self::instantiate_instance(wasm_component).await?;
        let config = Self::config_data_for_plugin_id(wasm_component.plugin_id);
        if let Err(err) = plugin_wasm_lifecycle(
            &mut new_instance.store,
            &new_instance.instance,
            PluginLifecycleHook::Load,
            &config,
        )
        .await
        {
            return Err(PluginError::WasmError(wasm_component.name.to_string(), err));
        }
        if let Err(err) = plugin_wasm_lifecycle(
            &mut new_instance.store,
            &new_instance.instance,
            PluginLifecycleHook::Enable,
            &config,
        )
        .await
        {
            return Err(PluginError::WasmError(wasm_component.name.to_string(), err));
        }

        *instance = Some(new_instance);
        Ok(())
    }

    /// Initialize the long-lived instance for every loaded plugin.
    ///
    /// The read lock is released before lifecycle hooks run. Each wasm
    /// component keeps one Store and one component instance for its lifetime.
    async fn lifecycle_manager() {
        let plugins = {
            let plugin_manager = PluginManager::get_plugin_manager();
            plugin_manager.plugin_loader.get_plugins()
        };

        for plugin in plugins.iter() {
            if let Err(err) = Self::call_plugin_lifecycle(plugin, PluginLifecycleHook::Load).await {
                log::error!("Plugin {} load lifecycle failed: {err}", plugin.name());
                Self::remove_plugin_instances(plugin);
                continue;
            }
            if let Err(err) = Self::call_plugin_lifecycle(plugin, PluginLifecycleHook::Enable).await
            {
                log::error!("Plugin {} enable lifecycle failed: {err}", plugin.name());
                Self::remove_plugin_instances(plugin);
            }
        }
    }

    fn config_data_for_plugin(plugin: &PluginName) -> bindings_cosmox_types::ConfigData {
        let settings = {
            let plugin_manager = PluginManager::get_plugin_manager();
            plugin_manager
                .stat
                .plugin_configs
                .get(plugin)
                .cloned()
                .unwrap_or_else(|| "{}".to_string())
        };
        bindings_cosmox_types::ConfigData {
            id: plugin.to_string(),
            name: plugin.to_string(),
            settings,
        }
    }

    fn config_data_for_plugin_id(plugin_id: PluginId) -> bindings_cosmox_types::ConfigData {
        let name = {
            let plugin_manager = PluginManager::get_plugin_manager();
            plugin_manager
                .plugin_loader
                .get_plugin(plugin_id)
                .map(|plugin| plugin.name())
        };
        match name {
            Some(name) => Self::config_data_for_plugin(&name),
            None => bindings_cosmox_types::ConfigData {
                id: String::new(),
                name: String::new(),
                settings: "{}".to_string(),
            },
        }
    }

    async fn call_plugin_lifecycle(
        plugin: &Plugin,
        hook: PluginLifecycleHook,
    ) -> Result<(), PluginError> {
        let config = Self::config_data_for_plugin(&plugin.name());

        for wasm_component in Self::plugin_wasm_components(plugin) {
            let (_slot, mut guard) = Self::lock_instance(&wasm_component).await?;
            match hook {
                PluginLifecycleHook::Load => {
                    if guard.is_some() {
                        continue;
                    }
                    let mut instance = Self::instantiate_instance(&wasm_component).await?;
                    if let Err(err) = plugin_wasm_lifecycle(
                        &mut instance.store,
                        &instance.instance,
                        hook,
                        &config,
                    )
                    .await
                    {
                        return Err(PluginError::WasmError(wasm_component.name.to_string(), err));
                    }
                    *guard = Some(instance);
                }
                PluginLifecycleHook::Enable => {
                    let Some(instance) = guard.as_mut() else {
                        return Err(PluginError::WasmError(
                            wasm_component.name.to_string(),
                            "plugin instance is not loaded".to_string(),
                        ));
                    };
                    if let Err(err) = plugin_wasm_lifecycle(
                        &mut instance.store,
                        &instance.instance,
                        hook,
                        &config,
                    )
                    .await
                    {
                        *guard = None;
                        return Err(PluginError::WasmError(wasm_component.name.to_string(), err));
                    }
                }
                PluginLifecycleHook::Disable => {
                    if let Some(instance) = guard.as_mut()
                        && let Err(err) = plugin_wasm_lifecycle(
                            &mut instance.store,
                            &instance.instance,
                            hook,
                            &config,
                        )
                        .await
                    {
                        log::error!("Plugin {} disable lifecycle failed: {err}", plugin.name());
                    }
                }
                PluginLifecycleHook::Unload => {
                    if let Some(instance) = guard.as_mut()
                        && let Err(err) = plugin_wasm_lifecycle(
                            &mut instance.store,
                            &instance.instance,
                            hook,
                            &config,
                        )
                        .await
                    {
                        log::error!("Plugin {} unload lifecycle failed: {err}", plugin.name());
                    }
                    *guard = None;
                    Self::remove_instance_slot(wasm_component.id);
                }
            }
        }

        Ok(())
    }

    async fn rollback_enable(plugin: &PluginName) {
        if let Ok(plugin_handle) = Self::get_loaded_plugin(plugin) {
            if let Err(err) =
                Self::call_plugin_lifecycle(&plugin_handle, PluginLifecycleHook::Unload).await
            {
                log::error!("Failed to unload plugin {plugin} during rollback: {err}");
            }
            Self::remove_plugin_instances(&plugin_handle);
        }
        {
            let mut plugin_manager = PluginManager::get_plugin_manager_mut();
            plugin_manager.plugin_loader.unload_plugin(plugin);
            plugin_manager
                .stat
                .enabled_plugins
                .retain(|state| state.name != plugin.clone());
        }
        if let Err(err) = PluginManager::store_plugin_manager_stat().await {
            log::error!("Failed to persist plugin state after rollback: {err}");
        }
    }

    async fn extract_plugin<P: AsRef<Path>, D: AsRef<Path>>(
        archive_path: &P,
        dst_path: D,
    ) -> Result<PathBuf, PluginError> {
        let dst_path = dst_path.as_ref().to_path_buf();
        std::fs::create_dir_all(&dst_path)
            .inspect_err(|err| log::error!("{err}"))
            .map_err(|err| PluginError::FileSystemError(err.to_string()))?;

        cosmox_plugin_packager::unpack(archive_path, dst_path)
            .inspect_err(|err| log::error!("{err}"))
            .map_err(|err| PluginError::InvalidPluginPackage(err.to_string()))
    }

    pub async fn install_plugin_from_url(url: Url) -> Result<(), PluginError> {
        let resp = reqwest::get(url.clone())
            .await
            .inspect_err(|err| log::error!("{err}"))
            .map_err(|err| PluginError::NetworkTransportError {
                url: url.clone(),
                details: err.to_string(),
            })?;

        if resp.status().is_success() {
            PluginManager::install_plugin_from_stream(resp.bytes_stream()).await
        } else {
            Err(PluginError::HttpTransportError {
                url,
                status: resp.status().as_u16(),
                reason: resp.status().to_string(),
            })
        }
    }

    pub async fn install_plugin_from_stream<S, E>(mut payload: S) -> Result<(), PluginError>
    where
        S: StreamExt<Item = Result<Bytes, E>> + Unpin,
        E: std::fmt::Display,
    {
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);

        let tmp_path = PathBuf::from(format!("/tmp/tmp_plugin_{}.tar.gz", timestamp));

        let mut file = File::create(&tmp_path)
            .await
            .inspect_err(|err| log::error!("{err}"))
            .map_err(|err| {
                PluginError::FileSystemError(format!("Failed to create tmp file: {}", err))
            })?;

        log::info!("Downloading plugin to staged path: {:?}", tmp_path);

        while let Some(chunk_result) = payload.next().await {
            let chunk = match chunk_result {
                Ok(chunk) => chunk,
                Err(err) => {
                    tokio::fs::remove_file(tmp_path)
                        .await
                        .inspect_err(|err| log::error!("{err}"))
                        .map_err(|err| PluginError::InternalError(err.to_string()))?;

                    return Err(PluginError::StreamTransportError {
                        details: err.to_string(),
                    });
                }
            };

            file.write_all(&chunk)
                .await
                .inspect_err(|err| log::error!("{err}"))
                .map_err(|err| {
                    PluginError::FileSystemError(format!("Failed to write chunk to disk: {}", err))
                })?;
        }

        file.flush()
            .await
            .inspect_err(|err| log::error!("{err}"))
            .map_err(|err| {
                PluginError::FileSystemError(format!("Failed to flush file: {}", err))
            })?;

        log::info!("Plugin tarball successfully saved at {:?}", tmp_path);

        let plugin_root = PathBuf::from(
            Configuration::get_global_configuration()
                .cosmox
                .plugin
                .path
                .as_str(),
        );
        let staging_root =
            plugin_root.join(format!(".staging-{}-{}", std::process::id(), timestamp));

        let staged_plugin_path = match PluginManager::extract_plugin(&tmp_path, &staging_root).await
        {
            Ok(path) => path,
            Err(err) => {
                let _ = tokio::fs::remove_file(&tmp_path).await;
                return Err(err);
            }
        };
        let _ = tokio::fs::remove_file(&tmp_path).await;

        log::info!("Unpack plugin archive successfully.");

        let registration = async {
            let (lz_plugin, final_path, name) = {
                let mut plugin_manager = PluginManager::get_plugin_manager_mut();
                let mut lz_plugin = plugin_manager
                    .plugin_loader
                    .pre_load_plugin_from_path(&staged_plugin_path)?;
                let name = lz_plugin.name().clone();

                if plugin_manager
                    .plugin_loader
                    .lazy_load_plugins_names
                    .contains_key(&name)
                {
                    return Err(PluginError::AlreadyInstalled(name.to_string()));
                }

                let final_path = plugin_root.join(name.to_string());
                if final_path.exists() {
                    return Err(PluginError::AlreadyInstalled(name.to_string()));
                }

                if let LazyLoadPlugin::ExternalPlugin { path, .. } = &mut lz_plugin {
                    *path = final_path.clone();
                }
                (lz_plugin, final_path, name)
            };

            tokio::fs::rename(&staged_plugin_path, &final_path).await?;

            let mut plugin_manager = PluginManager::get_plugin_manager_mut();
            plugin_manager.plugin_loader.register_lazy_plugin(lz_plugin);
            log::info!("Installed plugin {name}");

            Ok(())
        }
        .await;

        let _ = tokio::fs::remove_dir_all(&staging_root).await;
        registration
    }

    /// Uninstall a plugin and remove its files.
    pub async fn uninstall(plugin: PluginName) -> Result<(), PluginError> {
        let enabled = {
            let plugin_manager = PluginManager::get_plugin_manager();
            plugin_manager
                .stat
                .enabled_plugins
                .iter()
                .any(|state| state.name == plugin)
        };
        if enabled {
            PluginManager::disable(plugin.clone()).await?;
        }

        let lazy_plugin = {
            let mut plugin_manager = PluginManager::get_plugin_manager_mut();
            let Some(lazy_plugin) = plugin_manager.plugin_loader.get_lazy_plugin(&plugin) else {
                return Err(PluginError::NotFound(plugin.to_string()));
            };
            if matches!(lazy_plugin, LazyLoadPlugin::BuiltinPlugin { .. }) {
                return Err(PluginError::BuiltinPlugin(plugin.to_string()));
            }
            let lazy_plugin = plugin_manager
                .plugin_loader
                .remove_lazy_plugin(&plugin)
                .ok_or_else(|| PluginError::NotFound(plugin.to_string()))?;
            plugin_manager.stat.plugin_configs.remove(&plugin);
            lazy_plugin
        };

        let plugin_path = match lazy_plugin {
            LazyLoadPlugin::ExternalPlugin { path, .. } => path,
            LazyLoadPlugin::InvalidPlugin { .. } => PathBuf::from(
                Configuration::get_global_configuration()
                    .cosmox
                    .plugin
                    .path
                    .as_str(),
            )
            .join(plugin.to_string()),
            LazyLoadPlugin::BuiltinPlugin { .. } => {
                return Err(PluginError::BuiltinPlugin(plugin.to_string()));
            }
        };

        if plugin_path.exists() {
            tokio::fs::remove_dir_all(&plugin_path)
                .await
                .inspect_err(|err| log::error!("{err}"))
                .map_err(|err| PluginError::FileSystemError(err.to_string()))?;
        }

        PluginManager::store_plugin_manager_stat().await?;
        log::info!("Uninstalled plugin {plugin}");
        Ok(())
    }

    /// Check plugin health.
    pub async fn check(plugin: PluginName) -> Result<PluginHealth, PluginError> {
        let enabled = {
            let plugin_manager = PluginManager::get_plugin_manager();
            plugin_manager
                .stat
                .enabled_plugins
                .iter()
                .any(|state| state.name == plugin)
        };
        if !enabled {
            let exists = {
                let plugin_manager = PluginManager::get_plugin_manager();
                plugin_manager
                    .plugin_loader
                    .get_lazy_plugin(&plugin)
                    .is_some()
            };
            if !exists {
                return Err(PluginError::NotFound(plugin.to_string()));
            }
            return Ok(PluginHealth {
                status: "stopped".to_string(),
                message: Some("Plugin is disabled".to_string()),
                metrics: None,
            });
        }

        let plugin_handle = Self::get_loaded_plugin(&plugin)?;
        let wasm_components = Self::plugin_wasm_components(&plugin_handle);
        if wasm_components.is_empty() {
            return Ok(PluginHealth {
                status: "ok".to_string(),
                message: Some("Builtin plugin".to_string()),
                metrics: None,
            });
        }

        let mut status = "ok".to_string();
        let mut messages = Vec::new();
        let mut metrics = Vec::new();

        for wasm_component in wasm_components {
            let (_slot, mut guard) = Self::lock_instance(&wasm_component).await?;
            Self::ensure_instance_ready(&mut guard, &wasm_component).await?;

            let health = {
                let WasmPluginInstance { store, instance } =
                    guard.as_mut().expect("instance should be ready");
                instance
                    .cosmox_plugin_telemetry_reporter()
                    .call_get_health_status(store)
                    .await
            };
            let health = match health {
                Ok(health) => health,
                Err(err) => {
                    *guard = None;
                    return Err(PluginError::WasmError(
                        wasm_component.name.to_string(),
                        err.to_string(),
                    ));
                }
            };

            let component_status = match health.status {
                bindings_cosmox_types::PluginStatus::Ok => "ok",
                bindings_cosmox_types::PluginStatus::Warning => "warning",
                bindings_cosmox_types::PluginStatus::Error => "error",
                bindings_cosmox_types::PluginStatus::Stopped => "stopped",
            };
            if component_status == "error" {
                status = "error".to_string();
            } else if component_status == "warning" && status == "ok" {
                status = "warning".to_string();
            } else if component_status == "stopped" && status == "ok" {
                status = "stopped".to_string();
            }
            if let Some(message) = health.message {
                messages.push(message);
            }
            if let Some(component_metrics) = health.metrics {
                metrics.push(component_metrics);
            }
        }

        Ok(PluginHealth {
            status,
            message: (!messages.is_empty()).then(|| messages.join("; ")),
            metrics: (!metrics.is_empty()).then(|| metrics.join("; ")),
        })
    }

    pub async fn execute_command(
        plugin: PluginName,
        command_name: String,
        args: Vec<String>,
    ) -> Result<(), PluginError> {
        let plugin_handle = Self::get_loaded_plugin(&plugin)?;
        let wasm_components = Self::plugin_wasm_components(&plugin_handle);
        if wasm_components.is_empty() {
            return Err(PluginError::WasmError(
                plugin.to_string(),
                "Plugin has no wasm command handler".to_string(),
            ));
        }

        for wasm_component in wasm_components {
            let (_slot, mut guard) = Self::lock_instance(&wasm_component).await?;
            Self::ensure_instance_ready(&mut guard, &wasm_component).await?;

            let result = {
                let WasmPluginInstance { store, instance } =
                    guard.as_mut().expect("instance should be ready");
                instance
                    .cosmox_plugin_command_handler()
                    .call_execute_command(store, &command_name, &args)
                    .await
            };

            match result {
                Ok(bindings_cosmox_types::PluginResult::Ok) => {}
                Ok(bindings_cosmox_types::PluginResult::Err(err)) => {
                    return Err(PluginError::WasmError(wasm_component.name.to_string(), err));
                }
                Err(err) => {
                    *guard = None;
                    return Err(PluginError::WasmError(
                        wasm_component.name.to_string(),
                        err.to_string(),
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn get_config(plugin: PluginName) -> Result<PluginConfig, PluginError> {
        let plugin_manager = PluginManager::get_plugin_manager();
        if plugin_manager
            .plugin_loader
            .get_lazy_plugin(&plugin)
            .is_none()
        {
            return Err(PluginError::NotFound(plugin.to_string()));
        }
        let settings = plugin_manager
            .stat
            .plugin_configs
            .get(&plugin)
            .cloned()
            .unwrap_or_else(|| "{}".to_string());
        Ok(PluginConfig {
            id: plugin.to_string(),
            name: plugin.to_string(),
            settings,
        })
    }

    pub async fn set_config(plugin: PluginName, settings: String) -> Result<(), PluginError> {
        let plugin_handle = {
            let plugin_manager = PluginManager::get_plugin_manager();
            if plugin_manager
                .plugin_loader
                .get_lazy_plugin(&plugin)
                .is_none()
            {
                return Err(PluginError::NotFound(plugin.to_string()));
            }
            plugin_manager
                .plugin_loader
                .plugin_names
                .get(&plugin)
                .copied()
                .and_then(|id| plugin_manager.plugin_loader.get_plugin(id))
        };

        if let Some(plugin_handle) = plugin_handle {
            let config = bindings_cosmox_types::ConfigData {
                id: plugin.to_string(),
                name: plugin.to_string(),
                settings: settings.clone(),
            };
            Self::apply_plugin_config(&plugin_handle, &config).await?;
        }

        {
            let mut plugin_manager = PluginManager::get_plugin_manager_mut();
            plugin_manager
                .stat
                .plugin_configs
                .insert(plugin.clone(), settings);
        }
        Self::store_plugin_manager_stat().await?;
        log::info!("Updated configuration for plugin {plugin}");
        Ok(())
    }

    async fn apply_plugin_config(
        plugin: &Plugin,
        config: &bindings_cosmox_types::ConfigData,
    ) -> Result<(), PluginError> {
        for wasm_component in Self::plugin_wasm_components(plugin) {
            let (_slot, mut guard) = Self::lock_instance(&wasm_component).await?;
            Self::ensure_instance_ready(&mut guard, &wasm_component).await?;

            let result = {
                let WasmPluginInstance { store, instance } =
                    guard.as_mut().expect("instance should be ready");
                instance
                    .cosmox_plugin_configuration_manager()
                    .call_apply_new_config(store, config)
                    .await
            };

            match result {
                Ok(bindings_cosmox_types::PluginResult::Ok) => {}
                Ok(bindings_cosmox_types::PluginResult::Err(err)) => {
                    return Err(PluginError::WasmError(wasm_component.name.to_string(), err));
                }
                Err(err) => {
                    *guard = None;
                    return Err(PluginError::WasmError(
                        wasm_component.name.to_string(),
                        err.to_string(),
                    ));
                }
            }
        }
        Ok(())
    }

    fn get_loaded_plugin(plugin: &PluginName) -> Result<Plugin, PluginError> {
        let plugin_manager = PluginManager::get_plugin_manager();
        plugin_manager
            .plugin_loader
            .plugin_names
            .get(plugin)
            .copied()
            .and_then(|id| plugin_manager.plugin_loader.get_plugin(id))
            .ok_or_else(|| PluginError::NotFound(plugin.to_string()))
    }

    fn plugin_wasm_components(plugin: &Plugin) -> Vec<WasmComponent> {
        match plugin.as_ref() {
            PluginRaw::ExternalPlugin {
                wasm_extensions: Some(extensions),
                ..
            } => extensions.values().cloned().collect(),
            _ => Vec::new(),
        }
    }

    /// Enable a plugin by name.
    ///
    /// Loads the plugin and appends it to the enabled plugin state.
    /// No-op if the plugin is already enabled.
    ///
    /// # Arguments
    /// * `plugin` - Name of the plugin to enable.
    ///
    /// # Returns
    /// * `Ok(())` - Plugin enabled successfully.
    /// * `Err(PluginError)` - Load failure or state persistence error.
    #[inline]
    pub async fn enable(plugin: PluginName) -> Result<(), PluginError> {
        let loaded_plugin;
        {
            let mut plugin_manager = PluginManager::get_plugin_manager_mut();

            if plugin_manager
                .stat
                .enabled_plugins
                .iter()
                .any(|x| x.name == plugin)
            {
                log::warn!("Plugin {plugin} has been enabled.");
                return Ok(());
            }

            loaded_plugin = plugin_manager
                .plugin_loader
                .load_enabled_plugin(plugin.clone())?;

            plugin_manager.stat.enabled_plugins.push(PluginState {
                name: plugin.clone(),
            });
        }

        if let Err(err) =
            Self::call_plugin_lifecycle(&loaded_plugin, PluginLifecycleHook::Load).await
        {
            Self::rollback_enable(&plugin).await;
            return Err(err);
        }
        if let Err(err) =
            Self::call_plugin_lifecycle(&loaded_plugin, PluginLifecycleHook::Enable).await
        {
            Self::rollback_enable(&plugin).await;
            return Err(err);
        }

        loaded_plugin.enable();
        Self::store_plugin_manager_stat().await?;

        Ok(())
    }

    /// Disable and unload a plugin by name.
    ///
    /// Frees all wasm IDs, unbinds events, releases slot IDs, and
    /// removes the plugin from the enabled state.
    ///
    /// # Arguments
    /// * `plugin` - Name of the plugin to disable.
    ///
    /// # Returns
    /// * `Ok(())` - Plugin disabled successfully.
    /// * `Err(PluginError)` - Plugin not found.
    #[inline]
    pub async fn disable(plugin: PluginName) -> Result<(), PluginError> {
        let loaded_plugin = {
            let plugin_manager = PluginManager::get_plugin_manager();
            plugin_manager
                .plugin_loader
                .plugin_names
                .get(&plugin)
                .copied()
                .and_then(|id| plugin_manager.plugin_loader.get_plugin(id))
        };
        let Some(loaded_plugin) = loaded_plugin else {
            log::error!("Failed disable plugin {plugin}: Not found");
            return Err(PluginError::NotFound(plugin.to_string()));
        };

        if let Err(err) =
            Self::call_plugin_lifecycle(&loaded_plugin, PluginLifecycleHook::Disable).await
        {
            log::error!("Plugin {plugin} disable lifecycle failed: {err}");
        }
        if let Err(err) =
            Self::call_plugin_lifecycle(&loaded_plugin, PluginLifecycleHook::Unload).await
        {
            log::error!("Plugin {plugin} unload lifecycle failed: {err}");
        }

        {
            let mut plugin_manager = PluginManager::get_plugin_manager_mut();
            if plugin_manager
                .plugin_loader
                .unload_plugin(&plugin)
                .is_none()
            {
                return Err(PluginError::NotFound(plugin.to_string()));
            }
            plugin_manager
                .stat
                .enabled_plugins
                .retain(|x| x.name != plugin);
        }

        Self::store_plugin_manager_stat().await?;
        log::info!("Disabled plugin {plugin}");

        Ok(())
    }

    /// Reload a plugin from disk.
    ///
    /// Enabled plugins go through disable and enable so their lifecycle hooks
    /// run again. Disabled plugins only refresh their discovery metadata.
    pub async fn reload(plugin: PluginName) -> Result<(), PluginError> {
        let enabled = {
            let plugin_manager = PluginManager::get_plugin_manager();
            plugin_manager
                .stat
                .enabled_plugins
                .iter()
                .any(|state| state.name == plugin)
        };

        if enabled {
            Self::disable(plugin.clone()).await?;
            return Self::enable(plugin).await;
        }

        let plugin_path = PathBuf::from(
            Configuration::get_global_configuration()
                .cosmox
                .plugin
                .path
                .as_str(),
        )
        .join(plugin.to_string());
        {
            let mut plugin_manager = PluginManager::get_plugin_manager_mut();
            let lazy_plugin = plugin_manager
                .plugin_loader
                .pre_load_plugin_from_path(&plugin_path)?;
            if lazy_plugin.name() != &plugin {
                return Err(PluginError::NotFound(plugin.to_string()));
            }
            plugin_manager
                .plugin_loader
                .register_lazy_plugin(lazy_plugin);
        }
        Self::store_plugin_manager_stat().await?;

        Ok(())
    }

    /// Load persisted plugin manager state from disk.
    ///
    /// Reads `plugin_state.json` from the configured state path and
    /// deserializes it into `PluginManagerState`.
    /// Return the `PluginManagerState::default()` value if the `plugin_state.json` file is missing
    ///
    /// # Returns
    /// * `Ok(PluginManagerState)` - The loaded state.
    /// * `Err(PluginError)` - I/O or deserialization failure.
    pub async fn load_plugin_manager_stat() -> Result<PluginManagerState, PluginError> {
        let state_path =
            PathBuf::from(&Configuration::get_global_configuration().cosmox.state.path)
                .join("plugin_state.json");

        if fs::exists(&state_path).is_ok_and(|x| !x) {
            return Ok(PluginManagerState::default());
        }

        let mut file = File::open(state_path)
            .await
            .inspect_err(|err| log::error!("{err}"))
            .map_err(|err| PluginError::FileSystemError(err.to_string()))?;
        let mut buf = Vec::with_capacity(512);

        let _ = file
            .read_to_end(&mut buf)
            .await
            .inspect_err(|err| log::error!("{err}"))
            .map_err(|err| PluginError::FileSystemError(err.to_string()))?;

        serde_json::from_slice(buf.as_slice())
            .inspect_err(|err| log::error!("{err}"))
            .map_err(|err| PluginError::InternalError(err.to_string()))
    }

    /// Persist plugin manager state to disk.
    ///
    /// Serializes the current `PluginManagerState` to `plugin_state.json`
    /// in the configured state directory.
    ///
    /// # Returns
    /// * `Ok(())` - State saved successfully.
    /// * `Err(PluginError)` - I/O or serialization failure.
    pub async fn store_plugin_manager_stat() -> Result<(), PluginError> {
        let stat = PluginManager::get_plugin_manager().stat.clone();
        let state_path =
            PathBuf::from(&Configuration::get_global_configuration().cosmox.state.path);

        fs::create_dir_all(&state_path)
            .inspect_err(|err| log::error!("{err}"))
            .map_err(|err| PluginError::FileSystemError(err.to_string()))?;

        let mut file = File::create(state_path.join("plugin_state.json"))
            .await
            .inspect_err(|err| log::error!("{err}"))
            .map_err(|err| PluginError::FileSystemError(err.to_string()))?;

        file.write(serde_json::to_vec(&stat).unwrap().as_slice())
            .await
            .inspect_err(|err| log::error!("{err}"))
            .map_err(|err| PluginError::InternalError(err.to_string()))?;
        Ok(())
    }

    /// Query available UI extensions (placeholder).
    pub fn query_ui_extensions() {}

    /// Query all plugins and return their management info.
    ///
    /// Merges the lazy-load discovery list (all plugins found on disk/builtin)
    /// with the currently enabled (loaded) set to produce a complete picture.
    pub fn query_plugins() -> Vec<PluginQueryItem> {
        let pm = Self::get_plugin_manager();
        let mut items = Vec::with_capacity(pm.plugin_loader.lazy_load_plugins_list.len());

        for lz in &pm.plugin_loader.lazy_load_plugins_list {
            match lz {
                LazyLoadPlugin::BuiltinPlugin {
                    name,
                    version,
                    description,
                } => items.push(PluginQueryItem {
                    name: name.to_string(),
                    version: version.to_string(),
                    description: description.clone(),
                    author: String::new(),
                    email: String::new(),
                    enabled: pm.plugin_loader.plugin_names.contains_key(name),
                    plugin_type: "builtin".to_string(),
                    error: None,
                }),
                LazyLoadPlugin::ExternalPlugin {
                    name,
                    version,
                    description,
                    author,
                    email,
                    ..
                } => items.push(PluginQueryItem {
                    name: name.to_string(),
                    version: version.to_string(),
                    description: description.clone(),
                    author: author.clone(),
                    email: email.clone(),
                    enabled: pm.plugin_loader.plugin_names.contains_key(name),
                    plugin_type: "external".to_string(),
                    error: None,
                }),
                LazyLoadPlugin::InvalidPlugin { name, error } => items.push(PluginQueryItem {
                    name: name.to_string(),
                    version: String::new(),
                    description: String::new(),
                    author: String::new(),
                    email: String::new(),
                    enabled: false,
                    plugin_type: "invalid".to_string(),
                    error: Some(error.to_string()),
                }),
            }
        }

        items
    }

    /// Fingerprint of enabled external plugins and their persisted settings. Used
    /// by the scanner to invalidate cached item scrape states when an enabled
    /// external plugin version or setting changes.
    pub fn enabled_external_plugin_signature() -> String {
        let pm = Self::get_plugin_manager();
        let mut parts: Vec<String> = Vec::new();
        for name in pm.plugin_loader.plugin_names.keys() {
            if let Some(lz) = pm.plugin_loader.lazy_load_plugins_list.iter().find(
                |lz| matches!(lz, LazyLoadPlugin::ExternalPlugin { name: n, .. } if n == name),
            ) && let LazyLoadPlugin::ExternalPlugin { version, .. } = lz
            {
                let settings = pm
                    .stat
                    .plugin_configs
                    .get(name)
                    .map(String::as_str)
                    .unwrap_or("{}");
                parts.push(format!("{}\0{}\0{}", name, version, settings));
            }
        }
        parts.sort();
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        parts.hash(&mut hasher);
        format!("{:016x}", hasher.finish())
    }

    /// Dispatch events to registered handlers (placeholder).
    pub fn event_dispatcher() {}

    /// Notify all wasm components registered for a given event.
    ///
    /// Encodes the event payload, resolves the registered components,
    /// initializes their long-lived instances, and dispatches the event to each
    /// component sequentially.
    ///
    /// # Arguments
    /// * `event` - The event to dispatch.
    /// * `event_context_provider` - Closure that builds an `EventContext` from each store.
    ///
    /// # Returns
    /// * `Ok(NotifyReport)` - How many listeners succeeded and which failed.
    /// * `Err(anyhow::Error)` - Event encoding failure.
    pub async fn notify_all<F>(
        event: Arc<cosmox_api::event::Event>,
        event_context_provider: F,
    ) -> Result<NotifyReport>
    where
        F: Fn(&mut Store<ComponentRunStates>) -> bindings_context::EventContext,
    {
        Self::notify_all_with_cancel(event, event_context_provider, None).await
    }

    /// Dispatch an event to all matching plugins. When `cancel` becomes `true`,
    /// in-flight async guest calls are dropped, their instances are discarded,
    /// and dispatch stops immediately.
    pub async fn notify_all_with_cancel<F>(
        event: Arc<cosmox_api::event::Event>,
        event_context_provider: F,
        cancel: Option<tokio::sync::watch::Receiver<bool>>,
    ) -> Result<NotifyReport>
    where
        F: Fn(&mut Store<ComponentRunStates>) -> bindings_context::EventContext,
    {
        log::debug!("notify all message by event{event:?}");
        let current_task_name = "notify event";

        let dispatch_cond = Cond::from(event.as_ref().clone());
        let event_key = event.into_key();

        let matching_registrations = {
            let plugin_manager = PluginManager::get_plugin_manager();
            let registrations = match plugin_manager
                .plugin_loader
                .event_map_to_wasm_components
                .get(&event_key)
            {
                Some(regs) => regs,
                None => return Ok(NotifyReport::default()),
            };

            registrations
                .iter()
                .filter(|reg| reg.cond.matches(&dispatch_cond))
                .cloned()
                .collect::<Vec<CondRegistration>>()
        };

        if matching_registrations.is_empty() {
            log::debug!("No cond-matching listeners for event {event:?}");
            return Ok(NotifyReport::default());
        }

        let payload = match event.encode() {
            Ok(payload) => payload,
            Err(err) => return Err(anyhow!("Event encode error by {err}")),
        };

        let mut succeeded_count: usize = 0;
        let mut errors: Vec<String> = Vec::new();
        for registration in &matching_registrations {
            if cancel.as_ref().is_some_and(|rx| *rx.borrow()) {
                return Ok(NotifyReport {
                    succeeded: succeeded_count,
                    errors,
                    cancelled: true,
                });
            }
            let wasm_id = registration.wasm_id;
            let payload = payload.clone();

            let current_wasm_component = {
                let plugin_manager = PluginManager::get_plugin_manager();
                plugin_manager.plugin_loader.get_wasm_compoent(wasm_id)
            };

            let Some(current_wasm_component) = current_wasm_component else {
                log::error!("Wasm component {wasm_id} not found for event dispatch");
                errors.push(format!("wasm component {wasm_id} not found"));
                continue;
            };

            let task_service_key = current_wasm_component.id;
            let (_slot, mut guard) = match Self::lock_instance(&current_wasm_component).await {
                Ok(value) => value,
                Err(err) => {
                    let msg = format!("lock plugin instance {task_service_key} failed: {err}");
                    log::error!("{msg}");
                    errors.push(msg);
                    continue;
                }
            };
            if let Err(err) = Self::ensure_instance_ready(&mut guard, &current_wasm_component).await
            {
                let msg = format!("initialize plugin instance {task_service_key} failed: {err}");
                log::error!("{msg}");
                errors.push(msg);
                continue;
            }
            log::debug!("call on_event wasm = {current_wasm_component:?}");

            let result = {
                let WasmPluginInstance { store, instance } =
                    guard.as_mut().expect("instance should be ready");
                let event_context = event_context_provider(store);
                let call_fut = async {
                    store
                        .run_concurrent(async |accessor| {
                            instance
                                .cosmox_plugin_host_notifier()
                                .call_on_event(accessor, payload.clone(), event_context)
                                .await
                        })
                        .await?
                };
                tokio::pin!(call_fut);
                match cancel.as_ref() {
                    Some(cancel_rx) => {
                        let mut cancel_rx = cancel_rx.clone();
                        tokio::select! {
                            res = &mut call_fut => Some(res),
                            _ = async {
                                while !*cancel_rx.borrow() {
                                    if cancel_rx.changed().await.is_err() {
                                        break;
                                    }
                                }
                            } => None,
                        }
                    }
                    None => Some(call_fut.await),
                }
            };
            let Some(result) = result else {
                // A cancelled guest call may leave partial state behind.
                *guard = None;
                return Ok(NotifyReport {
                    succeeded: succeeded_count,
                    errors,
                    cancelled: true,
                });
            };

            match result {
                Ok(bindings_cosmox_types::PluginResult::Ok) => {
                    log::debug!(
                        "[Host] Wasm task '{current_task_name}' service {task_service_key} completed"
                    );
                    succeeded_count += 1;
                }
                Ok(bindings_cosmox_types::PluginResult::Err(err)) => {
                    let msg = format!("plugin wasm {task_service_key} returned error: {err}");
                    log::error!("{msg}");
                    errors.push(msg);
                }
                Err(err) => {
                    let msg = format!("plugin wasm {task_service_key} trapped: {err}");
                    log::error!("{msg}");
                    errors.push(msg);
                    *guard = None;
                }
            }
        }
        Ok(NotifyReport {
            succeeded: succeeded_count,
            errors,
            cancelled: false,
        })
    }

    /// Register a wasm component as a listener for an event.
    ///
    /// When the event fires, the wasm component's handler will be invoked.
    ///
    /// # Arguments
    /// * `event` - The event key to listen for.
    /// * `wasm_id` - ID of the wasm component to register.
    ///
    /// # Returns
    /// * `Ok(())` - Registration successful.
    /// * `Err(anyhow::Error)` - Wasm component not found.
    #[inline]
    pub fn bind_event_for_wasm(
        event: cosmox_api::event::EventKey,
        wasm_id: PluginWasmId,
        cond: Cond,
    ) -> Result<()> {
        let mut plugin_manager = PluginManager::get_plugin_manager_mut();
        if plugin_manager
            .plugin_loader
            .get_wasm_compoent(wasm_id)
            .is_some()
        {
            let registrations = plugin_manager
                .plugin_loader
                .event_map_to_wasm_components
                .entry(event)
                .or_default();
            if !registrations
                .iter()
                .any(|reg| reg.wasm_id == wasm_id && reg.cond == cond)
            {
                registrations.push(CondRegistration { wasm_id, cond });
            }
            Ok(())
        } else {
            Err(anyhow!("Not found wasm component by id {wasm_id}"))
        }
    }

    /// Remove a wasm component from an event's listener list.
    ///
    /// After unbinding, the wasm component will no longer receive
    /// notifications for the event.
    ///
    /// # Arguments
    /// * `event` - The event key to unbind from.
    /// * `wasm_id` - ID of the wasm component to remove.
    ///
    /// # Returns
    /// * `Ok(())` - Unbind successful (no-op if not found).
    /// * `Err(anyhow::Error)` - Plugin manager lock failure.
    #[inline]
    pub fn unbind_event_from_wasm(
        event: cosmox_api::event::EventKey,
        wasm_id: PluginWasmId,
        cond: Cond,
    ) -> Result<()> {
        let mut plugin_manager = PluginManager::get_plugin_manager_mut();
        plugin_manager
            .plugin_loader
            .event_map_to_wasm_components
            .entry(event)
            .and_modify(|regs| {
                regs.retain(|reg| reg.wasm_id != wasm_id || reg.cond != cond);
            });
        Ok(())
    }

    /// Add media types to cosmox.
    ///
    /// # Arguments
    /// * `media_types` - A list of media type strings to register.
    ///
    /// # Returns
    /// * `Ok(())` - Media types added successfully.
    /// * `Err(bindings_cosmox_types::MediaTypeError)` - Validation or persistence failure.
    pub async fn push_media_types(
        media_types: Vec<String>,
    ) -> Result<(), bindings_cosmox_types::MediaTypeError> {
        // Validate and update in-memory cache (holding lock briefly)
        {
            let mut plugin_manager = PluginManager::get_plugin_manager_mut();
            for media_type in media_types.iter() {
                if media_type.len() > 32
                    || media_type
                        .chars()
                        .any(|x| !ascii_letters_number_separators().contains(x))
                {
                    return Err(bindings_cosmox_types::MediaTypeError::InvalidFormat(
                        format!(
                            r#"
            At `{media_type}`:
            The `media_type` length must not exceed 32 characters.
            It can only contain alphanumeric characters (A-Z, a-z, 0-9), as well as spaces, underscores, and hyphens.
            "#
                        ),
                    ));
                } else if plugin_manager.supported_media_types.contains(media_type) {
                    return Err(bindings_cosmox_types::MediaTypeError::AlreadyExists(
                        format!("Type `{media_type}` already exists."),
                    ));
                }
            }

            if media_types.is_empty() {
                return Ok(());
            }

            for media_type in &media_types {
                plugin_manager
                    .supported_media_types
                    .insert(media_type.clone());
            }
        }

        if let Err(err) =
            cosmox_backend_data::services::libraries_service::add_media_types(media_types).await
        {
            log::error!("Failed to persist media types: {err}");
        }

        Ok(())
    }

    /// Get the wasmtime runtime engine.
    ///
    /// # Example
    /// ```rust
    /// use cosmox_plugin_manager::plugin_manager::PluginManager;
    /// let engine = PluginManager::get_wasm_engine();
    /// ```
    #[inline]
    pub fn get_wasm_engine() -> Engine {
        PluginManager::get_plugin_manager().engine.clone()
    }

    /// Get the set of MIME types supported by installed plugins.
    ///
    /// # Returns
    /// * `Arc<HashSet<String>>` - Set of supported media type strings.
    pub fn get_supported_media_types() -> Arc<HashSet<String>> {
        Arc::new(
            PluginManager::get_plugin_manager()
                .supported_media_types
                .clone(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_manager_entity() {
        println!("{:#?}", PluginManager::get_plugin_manager());
    }

    #[tokio::test]
    async fn instance_slot_is_reused_per_wasm_component() {
        let engine = PluginManager::get_wasm_engine();
        let mut loader = PluginLoader::new(engine);
        let component = loader
            .load_wasm(
                PluginId::new(0),
                "tests/cosmox_plugin_example/wasm/cosmox_plugin_example.wasm",
            )
            .unwrap();

        let (first_slot, mut first_guard) = PluginManager::lock_instance(&component).await.unwrap();
        assert!(first_guard.is_none());
        *first_guard = Some(
            PluginManager::instantiate_instance(&component)
                .await
                .unwrap(),
        );
        let first_instance = first_guard.as_ref().unwrap() as *const WasmPluginInstance;
        drop(first_guard);

        let (second_slot, second_guard) = PluginManager::lock_instance(&component).await.unwrap();
        assert!(Arc::ptr_eq(&first_slot, &second_slot));
        assert_eq!(
            first_instance,
            second_guard.as_ref().unwrap() as *const WasmPluginInstance
        );
        drop(second_guard);

        PluginManager::remove_instance_slot(component.id);
        assert!(!first_slot.active.load(Ordering::Acquire));
    }

    #[test]
    fn notify_report_classifies_dispatch_outcomes() {
        let completed = NotifyReport {
            succeeded: 2,
            errors: vec![],
            cancelled: false,
        };
        assert_eq!(completed.outcome(), DispatchOutcome::Completed);

        let no_listeners = NotifyReport {
            succeeded: 0,
            errors: vec![],
            cancelled: false,
        };
        assert_eq!(no_listeners.outcome(), DispatchOutcome::NoListeners);

        let partial = NotifyReport {
            succeeded: 1,
            errors: vec!["plugin b failed".to_string()],
            cancelled: false,
        };
        assert_eq!(
            partial.outcome(),
            DispatchOutcome::Partial {
                succeeded: 1,
                errors: vec!["plugin b failed".to_string()],
            }
        );

        let failed = NotifyReport {
            succeeded: 0,
            errors: vec!["plugin a failed".to_string()],
            cancelled: false,
        };
        assert_eq!(
            failed.outcome(),
            DispatchOutcome::Failed {
                errors: vec!["plugin a failed".to_string()],
            }
        );

        let cancelled = NotifyReport {
            succeeded: 1,
            errors: vec!["plugin a failed".to_string()],
            cancelled: true,
        };
        assert_eq!(cancelled.outcome(), DispatchOutcome::Cancelled);
    }
}
