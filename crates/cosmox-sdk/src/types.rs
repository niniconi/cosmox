use chrono::{DateTime, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use url::Url;

pub use cosmox_api::extend::{ExtendError, MetadataExtend};
pub use cosmox_api::metadata::{Metadata, MetadataType};
pub use cosmox_sdui::{UiAction, UiContributionDocument, UiDocument, UiNode, UiValue};

// -- API Envelope --

#[derive(Debug, Deserialize)]
pub struct Message<T> {
    pub code: String,
    pub message: String,
    pub status: String,
    pub datetime: DateTime<Utc>,
    #[serde(flatten)]
    pub payload: Option<MessagePayload<T>>,
    pub pagination: Option<Pagination>,
}

#[derive(Debug, Deserialize)]
pub enum MessagePayload<T> {
    #[serde(rename = "errors")]
    Error(Vec<T>),
    #[serde(rename = "data")]
    Data(T),
}

#[derive(Debug, Deserialize)]
pub struct Pagination {
    pub total_items: u64,
    pub total_pages: u64,
    pub current_page: u64,
    pub page_size: u64,
    pub next_page_url: String,
    pub prev_page_url: String,
}

// -- Auth --

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UserLoginIdent {
    Username(String),
    Email(String),
}

#[derive(Debug, Serialize)]
pub struct UserLogin {
    #[serde(flatten)]
    pub ident: UserLoginIdent,
    pub password: String,
}

// -- System --

#[derive(Debug, Deserialize)]
pub struct SystemInfo {
    pub os: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub is_first_boot: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemLogRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<LogLevel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyword: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SystemLogResponse {
    pub file: String,
    pub total: usize,
    pub logs: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct LogFileInfo {
    pub name: String,
    pub date: String,
    pub size: u64,
}

// -- User --

#[derive(Debug, Deserialize)]
pub struct User {
    pub uid: u64,
    pub username: String,
    pub email: Option<String>,
    pub nickname: Option<String>,
    pub avatar: Option<u64>,
    pub create_datetime: NaiveDateTime,
    pub last_update_datetime: NaiveDateTime,
}

#[derive(Debug, Serialize)]
pub struct UserSignUp {
    pub username: String,
    pub password: String,
    pub confirm_password: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UserResp {
    pub uid: u64,
    pub username: String,
    pub email: Option<String>,
}

/// One device session, as returned by `GET /user/devices`. Mirrors
/// `DeviceSession` on the server side; `uid` identifies the owning user.
#[derive(Debug, Deserialize)]
pub struct DeviceSession {
    pub did: u64,
    pub uid: Option<u64>,
    pub user_agent: Option<String>,
    pub last_login_datetime: NaiveDateTime,
    pub last_login_ip: String,
}

/// Filter for `GET /user/devices` (admin/audit view, mirrors the server-side
/// `DeviceQueryRequest`). Mirrors the `page_helper`-generated fields of the
/// server struct.
#[derive(Debug, Serialize, Deserialize)]
pub struct DeviceQueryRequest {
    pub uid: Option<u64>,
    #[serde(rename = "sort_by")]
    pub sort: Option<String>,
    pub page: Option<u64>,
    #[serde(default = "default_page_size")]
    pub page_size: u64,
}

// -- Library --

#[derive(Debug, Deserialize)]
pub struct LibraryType {
    pub tid: u64,
    pub scan_mode: Option<String>,
    pub label: String,
}

#[derive(Debug, Deserialize)]
pub struct Library {
    pub lid: u64,
    pub name: Option<String>,
    pub description: Option<String>,
    pub r#type: u64,
    pub create_by_uid: u64,
    pub create_datetime: NaiveDateTime,
    pub last_update_datetime: NaiveDateTime,
}

#[derive(Debug, Deserialize)]
pub struct LibrariesRelatedTags {
    pub lrtid: u64,
    pub lid: u64,
    pub tid: u64,
}

#[derive(Debug, Deserialize)]
pub struct LibraryPath {
    pub lpid: u64,
    pub lid: u64,
    pub path: String,
}

#[derive(Debug, Serialize)]
pub struct LibraryAdd {
    pub name: String,
    pub description: Option<String>,
    pub r#type: u64,
    pub tags: Vec<u64>,
    pub library_paths: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct LibraryModify {
    pub name: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LibraryDeleteRequest {
    pub lid: u64,
}

// -- Tag --

#[derive(Debug, Deserialize)]
pub struct Tag {
    pub tid: u64,
    #[serde(rename = "text")]
    pub name: String,
    pub tgid: u64,
    pub create_datetime: NaiveDateTime,
}

#[derive(Debug, Serialize)]
pub struct TagAddRequest {
    pub label: String,
    pub tgid: u64,
}

// -- Tag Group --

#[derive(Debug, Deserialize)]
pub struct TagGroup {
    pub tgid: u64,
    #[serde(rename = "text")]
    pub name: String,
    pub create_datetime: NaiveDateTime,
}

#[derive(Debug, Serialize)]
pub struct TagGroupAddRequest {
    pub label: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TagGroupDeleteRequest {
    pub tgid: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TagGroupQueryRequest {
    pub tgid: Option<u64>,
    #[serde(rename = "sort_by")]
    pub sort: Option<String>,
    pub page: Option<u64>,
    #[serde(default = "default_page_size")]
    pub page_size: u64,
}

#[derive(Debug, Deserialize)]
pub struct TagCatalogEntry {
    pub group: TagGroup,
    pub tags: Vec<Tag>,
}

// -- Resource --

#[derive(Debug, Deserialize)]
pub struct Resource {
    pub rid: u64,
    pub name: Option<String>,
    pub description: Option<String>,
    pub lid: Option<u64>,
    pub create_datetime: NaiveDateTime,
    pub last_update_datetime: NaiveDateTime,
    pub level: u64,
    pub cover: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct ResourcesRelatedTags {
    pub rrtid: u64,
    pub rid: u64,
    pub tid: u64,
}

#[derive(Debug, Serialize)]
pub struct ResourceAddRequest {
    pub name: String,
    pub lid: u64,
    pub description: Option<String>,
    pub level: u64,
}

#[derive(Debug, Serialize)]
pub struct ResourceModifyRequest {
    pub name: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ResourceAddTagRequest {
    pub tags: Vec<u64>,
}

#[derive(Debug, Deserialize)]
pub struct ResourceDeleteRequest {
    pub rid: u64,
}

// -- Acl --

#[derive(Debug, Deserialize)]
pub struct Role {
    pub rid: u64,
    pub name: String,
    pub description: Option<String>,
    pub builtin: i8,
}

#[derive(Debug, Serialize)]
pub struct RoleAddRequest {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Permission {
    pub pid: u64,
    pub name: String,
    pub description: Option<String>,
    pub builtin: i8,
}

#[derive(Debug, Serialize)]
pub struct PermissionAddRequest {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RoleLinkPermissionAddRequest {
    pub rid: u64,
    pub pid: u64,
}

// -- User ACL --

#[derive(Debug, Serialize)]
pub struct UserRoleAddRequest {
    pub uid: u64,
    pub rid: u64,
}

// -- Init --

#[derive(Debug, Serialize)]
pub struct InitializeConfig {
    pub admin_password: String,
    pub admin_confirm_password: String,
}

#[derive(Debug, Deserialize)]
pub struct InitStatus {
    pub initialized: bool,
}

// -- Plugin --

#[derive(Debug, Serialize)]
pub enum InstallPlugin {
    Url(Url),
    Data(Vec<u8>),
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PluginQueryRequest {
    pub name: Option<String>,
    pub status: Option<String>,
    #[serde(rename = "plugin_type")]
    pub plugin_type: Option<String>,
    #[serde(rename = "sort_by")]
    pub sort: Option<String>,
    pub page: Option<u64>,
    #[serde(default = "default_page_size")]
    pub page_size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginConfig {
    pub id: String,
    pub name: String,
    pub settings: String,
}

#[derive(Debug, Serialize)]
pub struct PluginConfigRequest {
    pub settings: String,
}

#[derive(Debug, Serialize)]
pub struct PluginCommandRequest {
    pub name: String,
    #[serde(default)]
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginHealth {
    pub status: String,
    pub message: Option<String>,
    pub metrics: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginQueryItem {
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub email: String,
    pub enabled: bool,
    pub plugin_type: String,
    pub error: Option<String>,
}

// -- Scanner --

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanTaskMode {
    Scan,
    Refresh,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ScanTaskScope {
    All,
    Library { lid: u64 },
    Libraries { lids: Vec<u64> },
    Items { lid: u64, rids: Vec<u64> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanTaskAddRequest {
    pub mode: ScanTaskMode,
    pub scope: ScanTaskScope,
    pub force: bool,
    pub ttl_secs: Option<i64>,
}

impl Default for ScanTaskAddRequest {
    fn default() -> Self {
        Self {
            mode: ScanTaskMode::Scan,
            scope: ScanTaskScope::All,
            force: false,
            ttl_secs: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanTaskQueryRequest {
    pub lid: Option<u64>,
    pub status: Option<String>,
    pub mode: Option<ScanTaskMode>,
    pub scope: Option<String>,
    #[serde(rename = "sort_by")]
    pub sort: Option<String>,
    pub page: Option<u64>,
    #[serde(default = "default_page_size")]
    pub page_size: u64,
}

impl Default for ScanTaskQueryRequest {
    fn default() -> Self {
        Self {
            lid: None,
            status: None,
            mode: None,
            scope: None,
            sort: None,
            page: None,
            page_size: default_page_size(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScanRun {
    pub id: u64,
    pub task_id: u64,
    pub lid: u64,
    pub status: String,
    pub stage: String,
    pub discovered_count: u64,
    pub added_count: u64,
    pub updated_count: u64,
    pub unchanged_count: u64,
    pub removed_count: u64,
    pub scraped_count: u64,
    pub started_at: Option<NaiveDateTime>,
    pub finished_at: Option<NaiveDateTime>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScanTask {
    pub id: u64,
    pub mode: ScanTaskMode,
    pub scope: ScanTaskScope,
    pub force: bool,
    pub ttl_secs: Option<i64>,
    pub status: String,
    pub stage: String,
    pub current_lid: Option<u64>,
    pub discovered_count: u64,
    pub added_count: u64,
    pub updated_count: u64,
    pub unchanged_count: u64,
    pub removed_count: u64,
    pub scraped_count: u64,
    pub cancel_requested: bool,
    pub started_at: Option<NaiveDateTime>,
    pub finished_at: Option<NaiveDateTime>,
    pub last_error: Option<String>,
    pub runs: Vec<ScanRun>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScannerInfo {
    pub available: bool,
    pub version: Option<String>,
}

// -- Metadata --

/// The root of a metadata query: a concrete node id, or the tree root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetadataQueryKey {
    /// Query a concrete node by id.
    Id(u64),
    /// Query the root of the metadata tree.
    Root,
}

// -- File --

#[derive(Debug, Deserialize)]
pub struct PushResponse {
    pub pmid: u64,
    pub uploaded_size: u64,
}

// -- Query params (page_helper) --

#[derive(Debug, Serialize, Deserialize)]
pub struct UserQueryRequest {
    pub status: Option<String>,
    pub role: Option<String>,
    pub search: Option<String>,
    #[serde(rename = "sort_by")]
    pub sort: Option<String>,
    pub page: Option<u64>,
    #[serde(default = "default_page_size")]
    pub page_size: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TagQueryRequest {
    pub tid: Option<u64>,
    #[serde(rename = "sort_by")]
    pub sort: Option<String>,
    pub page: Option<u64>,
    #[serde(default = "default_page_size")]
    pub page_size: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ResourceQueryRequest {
    pub lid: u64,
    pub level: Option<u64>,
    pub min_level: Option<u64>,
    pub max_level: Option<u64>,
    #[serde(rename = "sort_by")]
    pub sort: Option<String>,
    pub page: Option<u64>,
    #[serde(default = "default_page_size")]
    pub page_size: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LibraryQueryRequest {
    #[serde(rename = "sort_by")]
    pub sort: Option<String>,
    pub page: Option<u64>,
    #[serde(default = "default_page_size")]
    pub page_size: u64,
}

fn default_page_size() -> u64 {
    40
}

// -- Search --

#[derive(Debug, Serialize)]
pub struct SearchRequest {
    pub keyword: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lid: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_create_datetime: Option<NaiveDateTime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_create_datetime: Option<NaiveDateTime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_last_update_datetime: Option<NaiveDateTime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_last_update_datetime: Option<NaiveDateTime>,
    #[serde(rename = "sort_by", skip_serializing_if = "Option::is_none")]
    pub sort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<u64>,
    #[serde(default = "default_page_size")]
    pub page_size: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_type_is_a_required_number() {
        let library: Library = serde_json::from_str(
            r#"{"lid":1,"name":null,"description":null,"type":2,"create_by_uid":3,"create_datetime":"2026-01-01T00:00:00","last_update_datetime":"2026-01-01T00:00:00"}"#,
        )
        .unwrap();
        assert_eq!(library.r#type, 2);
    }

    #[test]
    fn role_and_permission_expose_builtin() {
        let role: Role =
            serde_json::from_str(r#"{"rid":1,"name":"admin","description":null,"builtin":1}"#)
                .unwrap();
        assert_eq!(role.builtin, 1);

        let permission: Permission =
            serde_json::from_str(r#"{"pid":2,"name":"User.View","description":null,"builtin":0}"#)
                .unwrap();
        assert_eq!(permission.builtin, 0);
    }

    #[test]
    fn resources_related_tags_include_rrtid() {
        let relation: ResourcesRelatedTags =
            serde_json::from_str(r#"{"rrtid":1,"rid":2,"tid":3}"#).unwrap();
        assert_eq!(relation.rrtid, 1);
        assert_eq!(relation.rid, 2);
        assert_eq!(relation.tid, 3);
    }

    #[test]
    fn scan_run_parses_naive_datetimes() {
        let run: ScanRun = serde_json::from_str(
            r#"{"id":1,"task_id":2,"lid":3,"status":"queued","stage":"queued","discovered_count":0,"added_count":0,"updated_count":0,"unchanged_count":0,"removed_count":0,"scraped_count":0,"started_at":"2026-01-01T00:00:00","finished_at":null,"last_error":null}"#,
        )
        .unwrap();
        assert_eq!(
            run.started_at,
            Some(NaiveDateTime::new(
                chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
                chrono::NaiveTime::MIN,
            ))
        );
        assert!(run.finished_at.is_none());
    }

    #[test]
    fn request_types_match_backend_shapes() {
        let query = ScanTaskQueryRequest::default();
        assert_eq!(query.page_size, 40);

        let search = SearchRequest {
            keyword: "x".to_string(),
            tags: None,
            lid: None,
            before_create_datetime: Some(
                NaiveDateTime::parse_from_str("2026-01-01T00:00:00", "%Y-%m-%dT%H:%M:%S").unwrap(),
            ),
            after_create_datetime: None,
            before_last_update_datetime: None,
            after_last_update_datetime: None,
            sort: None,
            page: None,
            page_size: 40,
        };
        let value = serde_json::to_value(&search).unwrap();
        assert_eq!(value["before_create_datetime"], "2026-01-01T00:00:00");

        let command = PluginCommandRequest {
            name: "cmd".to_string(),
            args: vec![],
        };
        let value = serde_json::to_value(&command).unwrap();
        assert_eq!(value["args"], serde_json::json!([]));

        let tag_request = ResourceAddTagRequest { tags: vec![1, 2] };
        let value = serde_json::to_value(&tag_request).unwrap();
        assert_eq!(value["tags"], serde_json::json!([1, 2]));
    }
}
