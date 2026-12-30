use std::pin::Pin;

/// Shorthand for a pinned, boxed future returned by API methods.
///
/// `reqwest`'s browser response is not `Send`, so wasm futures cannot carry the
/// native `Send` bound.
#[cfg(not(target_family = "wasm"))]
type ApiFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, SdkError>> + Send + 'a>>;

#[cfg(target_family = "wasm")]
type ApiFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, SdkError>> + 'a>>;

use crate::types::{
    DeviceQueryRequest, DeviceSession, InitStatus, InitializeConfig, InstallPlugin,
    LibrariesRelatedTags, Library, LibraryAdd, LibraryDeleteRequest, LibraryModify, LibraryPath,
    LibraryQueryRequest, LibraryType, LogFileInfo, Metadata, MetadataExtend, MetadataQueryKey,
    Permission, PermissionAddRequest, PluginConfig, PluginHealth, PluginQueryItem,
    PluginQueryRequest, PushResponse, Resource, ResourceAddRequest, ResourceModifyRequest,
    ResourceQueryRequest, ResourcesRelatedTags, Role, RoleAddRequest, RoleLinkPermissionAddRequest,
    ScanTask, ScanTaskAddRequest, ScanTaskQueryRequest, ScannerInfo, SearchRequest, SystemInfo,
    SystemLogRequest, SystemLogResponse, Tag, TagAddRequest, TagCatalogEntry, TagGroup,
    TagGroupAddRequest, TagGroupDeleteRequest, TagGroupQueryRequest, TagQueryRequest,
    UiContributionDocument, User, UserLogin, UserQueryRequest, UserResp, UserRoleAddRequest,
    UserSignUp,
};

pub use error::SdkError;

#[cfg(feature = "direct")]
pub use transport::direct::DirectApi;
#[cfg(feature = "ipc")]
pub use transport::ipc::IpcApi;
#[cfg(feature = "web")]
pub use transport::web::HttpApi;

#[cfg(feature = "ffi")]
pub mod ffi;

#[cfg(any(feature = "web", feature = "ipc", feature = "direct"))]
pub(crate) mod transport;

pub(crate) mod error;
pub mod types;

/// Create a client for the given transport.
///
/// `server_url` is the address selected by the user, e.g.
/// `https://example.com:8443/cosmox`. The HTTP transport preserves the scheme,
/// port and deployment path and appends `/api` to the path.
#[cfg(any(feature = "web", feature = "ipc", feature = "direct"))]
pub fn create_client<T: Api>(server_url: &str) -> Result<T, SdkError> {
    T::new(server_url)
}

pub trait Api {
    fn new(server_url: &str) -> Result<Self, SdkError>
    where
        Self: Sized;

    fn set_token(&mut self, token: String);
    fn get_token(&self) -> Option<String>;
    fn logout(&mut self);
    fn login(&mut self, payload: UserLogin) -> ApiFuture<'_, ()>;

    fn system_info(&self) -> ApiFuture<'_, SystemInfo>;
    fn system_about(&self) -> ApiFuture<'_, String>;
    fn system_log(&self, params: SystemLogRequest) -> ApiFuture<'_, SystemLogResponse>;
    fn system_log_files(&self) -> ApiFuture<'_, Vec<LogFileInfo>>;
    fn system_restart(&self) -> ApiFuture<'_, ()>;
    fn system_shutdown(&self) -> ApiFuture<'_, ()>;
    fn system_delete_all(&self) -> ApiFuture<'_, ()>;

    fn user_get(&self, uid: u64) -> ApiFuture<'_, User>;
    fn user_query(&self, params: UserQueryRequest) -> ApiFuture<'_, Vec<User>>;
    fn user_register(&self, payload: UserSignUp) -> ApiFuture<'_, UserResp>;
    fn user_delete(&self, uid: u64) -> ApiFuture<'_, ()>;
    fn user_role_add(&self, payload: UserRoleAddRequest) -> ApiFuture<'_, ()>;
    fn user_query_devices(&self, params: DeviceQueryRequest) -> ApiFuture<'_, Vec<DeviceSession>>;
    fn logout_device(&self, did: u64) -> ApiFuture<'_, ()>;
    fn logout_user(&self, uid: u64) -> ApiFuture<'_, ()>;

    fn library_get(&self, lid: u64) -> ApiFuture<'_, Library>;
    fn library_query(&self, params: LibraryQueryRequest) -> ApiFuture<'_, Vec<Library>>;
    fn library_add(
        &self,
        payload: LibraryAdd,
    ) -> ApiFuture<'_, (Library, Vec<LibrariesRelatedTags>, Vec<LibraryPath>)>;
    fn library_modify(&self, lid: u64, payload: LibraryModify) -> ApiFuture<'_, ()>;
    fn library_delete(&self, payload: LibraryDeleteRequest) -> ApiFuture<'_, ()>;
    fn library_type_all(&self) -> ApiFuture<'_, Vec<LibraryType>>;

    fn tag_get(&self, tid: u64) -> ApiFuture<'_, Tag>;
    fn tag_add(&self, payload: TagAddRequest) -> ApiFuture<'_, u64>;
    fn tag_query(&self, params: TagQueryRequest) -> ApiFuture<'_, Vec<Tag>>;

    fn tag_group_get(&self, tgid: u64) -> ApiFuture<'_, TagGroup>;
    fn tag_group_add(&self, payload: TagGroupAddRequest) -> ApiFuture<'_, u64>;
    fn tag_group_delete(&self, payload: TagGroupDeleteRequest) -> ApiFuture<'_, ()>;
    fn tag_group_query(&self, params: TagGroupQueryRequest) -> ApiFuture<'_, Vec<TagGroup>>;
    fn tag_catalog(&self) -> ApiFuture<'_, Vec<TagCatalogEntry>>;

    fn resource_get(&self, rid: u64) -> ApiFuture<'_, Resource>;
    fn resource_query(&self, params: ResourceQueryRequest) -> ApiFuture<'_, Vec<Resource>>;
    fn resource_add(&self, payload: ResourceAddRequest) -> ApiFuture<'_, u64>;
    fn resource_modify(&self, rid: u64, payload: ResourceModifyRequest) -> ApiFuture<'_, ()>;
    fn resource_delete(&self, rid: u64) -> ApiFuture<'_, ()>;
    fn resource_add_tag(
        &self,
        rid: u64,
        tag_ids: Vec<u64>,
    ) -> ApiFuture<'_, Vec<ResourcesRelatedTags>>;

    fn acl_query_role(&self) -> ApiFuture<'_, Vec<Role>>;
    fn acl_query_permission(&self) -> ApiFuture<'_, Vec<Permission>>;
    fn acl_add_role(&self, payload: RoleAddRequest) -> ApiFuture<'_, ()>;
    fn acl_delete_role(&self, rid: u64) -> ApiFuture<'_, ()>;
    fn acl_add_permission(&self, payload: PermissionAddRequest) -> ApiFuture<'_, ()>;
    fn acl_delete_permission(&self, pid: u64) -> ApiFuture<'_, ()>;
    fn acl_add_permission_for_role(
        &self,
        payload: RoleLinkPermissionAddRequest,
    ) -> ApiFuture<'_, ()>;

    fn plugin_info(&self) -> ApiFuture<'_, String>;
    fn plugin_query(&self, params: PluginQueryRequest) -> ApiFuture<'_, Vec<PluginQueryItem>>;
    fn plugin_health(&self, name: String) -> ApiFuture<'_, PluginHealth>;
    fn plugin_get_config(&self, name: String) -> ApiFuture<'_, PluginConfig>;
    fn plugin_set_config(&self, name: String, settings: String) -> ApiFuture<'_, ()>;
    fn plugin_command(&self, name: String, command: String, args: Vec<String>)
    -> ApiFuture<'_, ()>;
    fn plugin_install(&self, payload: InstallPlugin) -> ApiFuture<'_, ()>;
    fn plugin_uninstall(&self, name: String) -> ApiFuture<'_, ()>;
    fn plugin_enable(&self, name: String) -> ApiFuture<'_, ()>;
    fn plugin_disable(&self, name: String) -> ApiFuture<'_, ()>;
    fn plugin_reload(&self, name: String) -> ApiFuture<'_, ()>;
    fn ui_contributions(&self, slot: String) -> ApiFuture<'_, Vec<UiContributionDocument>>;

    fn scanner_task_add(&self, payload: ScanTaskAddRequest) -> ApiFuture<'_, ScanTask>;
    fn scanner_task_get(&self, id: u64) -> ApiFuture<'_, ScanTask>;
    fn scanner_task_query(&self, params: ScanTaskQueryRequest) -> ApiFuture<'_, Vec<ScanTask>>;
    fn scanner_task_cancel(&self, id: u64) -> ApiFuture<'_, ScanTask>;
    fn scanner_info(&self) -> ApiFuture<'_, ScannerInfo>;

    fn metadata_query<T: MetadataExtend>(
        &self,
        root: MetadataQueryKey,
        depth: usize,
        lid: Option<u64>,
    ) -> ApiFuture<'_, Metadata<T>>;
    fn metadata_get<T: MetadataExtend>(&self, rid: u64) -> ApiFuture<'_, Metadata<T>>;

    fn path_sub_path(&self, path: String, show_hide: bool) -> ApiFuture<'_, Vec<String>>;
    fn initialize(&self, payload: InitializeConfig) -> ApiFuture<'_, InitStatus>;

    fn user_upload_avatar(&self, uid: u64, data: Vec<u8>) -> ApiFuture<'_, PushResponse>;
    fn item_push(&self, data: Vec<u8>) -> ApiFuture<'_, PushResponse>;
    fn item_pull(&self, id: u64) -> ApiFuture<'_, Vec<u8>>;
    fn search(&self, query: SearchRequest) -> ApiFuture<'_, Vec<Resource>>;
    fn openapi(&self) -> ApiFuture<'_, String>;
    fn docs(&self) -> ApiFuture<'_, String>;
}
