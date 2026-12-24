use wasmtime::Store;

use super::plugin_loader::bindings::cosmox::plugin::cosmox_types as bindings_cosmox_types;
use crate::{
    plugin_loader::{ComponentRunStates, bindings::PluginHostWorld},
    plugin_manager::PluginManager,
};

#[derive(Clone, Copy, Debug)]
pub enum PluginLifecycleHook {
    Load,
    Enable,
    Disable,
    Unload,
}

fn plugin_result(result: bindings_cosmox_types::PluginResult) -> Result<(), String> {
    match result {
        bindings_cosmox_types::PluginResult::Ok => Ok(()),
        bindings_cosmox_types::PluginResult::Err(err) => Err(err),
    }
}

pub async fn plugin_wasm_lifecycle(
    store: &mut Store<ComponentRunStates>,
    instance: &PluginHostWorld,
    hook: PluginLifecycleHook,
) -> Result<(), String> {
    match hook {
        PluginLifecycleHook::Load => {
            log::debug!("plugin lifecycle: load");

            let supported_media_types = instance
                .cosmox_plugin_configuration_manager()
                .call_supported_media_types(&mut *store)
                .await
                .unwrap_or_default();
            if let Err(err) = PluginManager::push_media_types(supported_media_types).await {
                log::error!("{err:?}");
            }

            let result = instance
                .cosmox_plugin_core_lifecycle()
                .call_on_load(
                    &mut *store,
                    &bindings_cosmox_types::ConfigData {
                        id: String::default(),
                        name: String::default(),
                        settings: String::default(),
                    },
                )
                .await
                .map_err(|err| err.to_string())?;
            plugin_result(result)
        }
        PluginLifecycleHook::Enable => {
            log::debug!("plugin lifecycle: enable");
            let result = instance
                .cosmox_plugin_core_lifecycle()
                .call_on_enable(&mut *store)
                .await
                .map_err(|err| err.to_string())?;
            plugin_result(result)
        }
        PluginLifecycleHook::Disable => {
            log::debug!("plugin lifecycle: disable");
            let result = instance
                .cosmox_plugin_core_lifecycle()
                .call_on_disable(&mut *store)
                .await
                .map_err(|err| err.to_string())?;
            plugin_result(result)
        }
        PluginLifecycleHook::Unload => {
            log::debug!("plugin lifecycle: unload");
            let result = instance
                .cosmox_plugin_core_lifecycle()
                .call_on_unload(&mut *store)
                .await
                .map_err(|err| err.to_string())?;
            plugin_result(result)
        }
    }
}
