use std::sync::Mutex;

use chrono::NaiveDateTime;
use reqwest::header::{self, HeaderValue};
use url::Url;

use crate::{
    Api, ApiFuture,
    error::SdkError,
    types::{
        DeviceQueryRequest, DeviceSession, InitStatus, InitializeConfig, InstallPlugin,
        LibrariesRelatedTags, Library, LibraryAdd, LibraryDeleteRequest, LibraryModify,
        LibraryPath, LibraryQueryRequest, LibraryType, LogFileInfo, Message, MessagePayload,
        Metadata, MetadataExtend, MetadataQueryKey, Permission, PermissionAddRequest,
        PluginCommandRequest, PluginConfig, PluginConfigRequest, PluginHealth, PluginQueryItem,
        PluginQueryRequest, PushResponse, Resource, ResourceAddRequest, ResourceAddTagRequest,
        ResourceModifyRequest, ResourceQueryRequest, ResourcesRelatedTags, Role, RoleAddRequest,
        RoleLinkPermissionAddRequest, ScanTask, ScanTaskAddRequest, ScanTaskQueryRequest,
        ScannerInfo, SearchRequest, SystemInfo, SystemLogRequest, SystemLogResponse, Tag,
        TagAddRequest, TagCatalogEntry, TagGroup, TagGroupAddRequest, TagGroupDeleteRequest,
        TagGroupQueryRequest, TagQueryRequest, UiContributionDocument, User, UserLogin,
        UserQueryRequest, UserResp, UserRoleAddRequest, UserSignUp,
    },
};

/// Response header carrying the slid-renewed token. Mirrors the server-side
/// `NEW_TOKEN_HEADER` in `cosmox-adapter-web`.
const NEW_TOKEN_HEADER: &str = "X-New-Token";

pub struct HttpApi {
    base_url: String,
    client: reqwest::Client,
    token: Mutex<Option<String>>,
}

impl HttpApi {
    /// Build a client from the server URL selected by the user.
    ///
    /// The URL may be a bare origin (`https://example.com:8443`) or include a
    /// deployment prefix (`https://example.com/cosmox`). The `/api` suffix is
    /// added here, so callers may also pass an already-normalized API URL
    /// without duplicating it.
    pub fn new(server_url: &str) -> Result<Self, SdkError> {
        let base_url = normalize_api_base_url(server_url)?;
        Ok(Self {
            base_url,
            client: Self::build_client(),
            token: Mutex::new(None),
        })
    }

    /// The normalized API base URL, including the `/api` scope.
    pub fn api_url(&self) -> &str {
        &self.base_url
    }

    /// The server root used for resources that are served outside `/api`.
    pub fn root_url(&self) -> &str {
        self.base_url.strip_suffix("/api").unwrap_or(&self.base_url)
    }

    fn build_client() -> reqwest::Client {
        #[cfg(not(target_family = "wasm"))]
        {
            reqwest::Client::builder()
                .cookie_store(true)
                .build()
                .expect("reqwest Client::builder()")
        }
        // Browser cookies are managed by the browser and reqwest's cookie store
        // builder is native-only.
        #[cfg(target_family = "wasm")]
        {
            reqwest::Client::new()
        }
    }

    /// RFC 7235 `Authorization: Bearer <token>`. The server's token extractor
    /// accepts both this and a bare token, but bare is deprecated there.
    fn auth_header(&self) -> Option<HeaderValue> {
        let token = self.token.lock().unwrap();
        let value = token.as_deref().map(|t| format!("Bearer {t}"))?;
        HeaderValue::from_str(&value).ok()
    }

    /// Consume the server's sliding-renewal header: when the remaining
    /// lifetime drops below the threshold, the server re-signs the same jti
    /// and returns it in `X-New-Token`, which must replace the local token.
    fn refresh_token(&self, resp: &reqwest::Response) {
        let Some(new_token) = resp
            .headers()
            .get(NEW_TOKEN_HEADER)
            .and_then(|v| v.to_str().ok())
        else {
            return;
        };
        *self.token.lock().unwrap() = Some(new_token.to_string());
    }

    async fn get<T: serde::de::DeserializeOwned + std::fmt::Debug>(
        &self,
        path: &str,
    ) -> Result<T, SdkError> {
        let mut req = self.client.get(format!("{}{}", self.base_url, path));
        if let Some(h) = self.auth_header() {
            req = req.header(header::AUTHORIZATION, h);
        }
        let resp = req.send().await.map_err(classify_reqwest_error)?;
        let resp = check_status(resp).await?;
        self.refresh_token(&resp);
        let msg: Message<T> = resp
            .json()
            .await
            .map_err(|e| SdkError::SerdeError(e.to_string()))?;
        Self::extract(msg)
    }

    async fn get_query<T: serde::de::DeserializeOwned + std::fmt::Debug, Q: serde::Serialize>(
        &self,
        path: &str,
        query: &Q,
    ) -> Result<T, SdkError> {
        let mut req = self
            .client
            .get(format!("{}{}", self.base_url, path))
            .query(query);
        if let Some(h) = self.auth_header() {
            req = req.header(header::AUTHORIZATION, h);
        }
        let resp = req.send().await.map_err(classify_reqwest_error)?;
        let resp = check_status(resp).await?;
        self.refresh_token(&resp);
        let msg: Message<T> = resp
            .json()
            .await
            .map_err(|e| SdkError::SerdeError(e.to_string()))?;
        Self::extract(msg)
    }

    async fn post<T: serde::de::DeserializeOwned + std::fmt::Debug, B: serde::Serialize>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, SdkError> {
        let mut req = self
            .client
            .post(format!("{}{}", self.base_url, path))
            .json(body);
        if let Some(h) = self.auth_header() {
            req = req.header(header::AUTHORIZATION, h);
        }
        let resp = req.send().await.map_err(classify_reqwest_error)?;
        let resp = check_status(resp).await?;
        self.refresh_token(&resp);
        let msg: Message<T> = resp
            .json()
            .await
            .map_err(|e| SdkError::SerdeError(e.to_string()))?;
        Self::extract(msg)
    }

    async fn post_query<T: serde::de::DeserializeOwned + std::fmt::Debug>(
        &self,
        path: &str,
        query_string: &str,
    ) -> Result<T, SdkError> {
        let url = if query_string.is_empty() {
            format!("{}{}", self.base_url, path)
        } else {
            format!("{}{}?{}", self.base_url, path, query_string)
        };
        let mut req = self.client.post(&url);
        if let Some(h) = self.auth_header() {
            req = req.header(header::AUTHORIZATION, h);
        }
        let resp = req.send().await.map_err(classify_reqwest_error)?;
        let resp = check_status(resp).await?;
        self.refresh_token(&resp);
        let msg: Message<T> = resp
            .json()
            .await
            .map_err(|e| SdkError::SerdeError(e.to_string()))?;
        Self::extract(msg)
    }

    async fn post_path<T: serde::de::DeserializeOwned + std::fmt::Debug>(
        &self,
        path: &str,
    ) -> Result<T, SdkError> {
        let mut req = self.client.post(format!("{}{}", self.base_url, path));
        if let Some(h) = self.auth_header() {
            req = req.header(header::AUTHORIZATION, h);
        }
        let resp = req.send().await.map_err(classify_reqwest_error)?;
        let resp = check_status(resp).await?;
        self.refresh_token(&resp);
        let msg: Message<T> = resp
            .json()
            .await
            .map_err(|e| SdkError::SerdeError(e.to_string()))?;
        Self::extract(msg)
    }

    async fn post_binary<T: serde::de::DeserializeOwned + std::fmt::Debug>(
        &self,
        path: &str,
        body: Vec<u8>,
    ) -> Result<T, SdkError> {
        let mut req = self
            .client
            .post(format!("{}{}", self.base_url, path))
            .header(header::CONTENT_TYPE, "application/octet-stream")
            .body(body);
        if let Some(h) = self.auth_header() {
            req = req.header(header::AUTHORIZATION, h);
        }
        let resp = req.send().await.map_err(classify_reqwest_error)?;
        let resp = check_status(resp).await?;
        self.refresh_token(&resp);
        let msg: Message<T> = resp
            .json()
            .await
            .map_err(|e| SdkError::SerdeError(e.to_string()))?;
        Self::extract(msg)
    }

    async fn get_text(&self, path: &str) -> Result<String, SdkError> {
        let mut req = self.client.get(format!("{}{}", self.base_url, path));
        if let Some(h) = self.auth_header() {
            req = req.header(header::AUTHORIZATION, h);
        }
        let resp = req.send().await.map_err(classify_reqwest_error)?;
        let resp = check_status(resp).await?;
        self.refresh_token(&resp);
        resp.text()
            .await
            .map_err(|e| SdkError::Internal(e.to_string()))
    }

    async fn get_vec(&self, path: &str) -> Result<Vec<u8>, SdkError> {
        let mut req = self.client.get(format!("{}{}", self.base_url, path));
        if let Some(h) = self.auth_header() {
            req = req.header(header::AUTHORIZATION, h);
        }
        let resp = req.send().await.map_err(classify_reqwest_error)?;
        let resp = check_status(resp).await?;
        self.refresh_token(&resp);
        Ok(resp
            .bytes()
            .await
            .map_err(|e| SdkError::Internal(e.to_string()))?
            .to_vec())
    }

    fn extract<T: serde::de::DeserializeOwned + std::fmt::Debug>(
        msg: Message<T>,
    ) -> Result<T, SdkError> {
        match msg.payload {
            Some(MessagePayload::Data(data)) => Ok(data),
            Some(MessagePayload::Error(errs)) => {
                Err(SdkError::Internal(format!("API error: {errs:?}")))
            }
            // When no data field is present (e.g. unit `()` returns), try deserializing null.
            // This allows e.g. `extract::<()>(msg)` to succeed when the JSON has no "data" key.
            None => serde_json::from_value(serde_json::Value::Null)
                .map_err(|_| SdkError::Internal("API returned empty payload".into())),
        }
    }
}

fn normalize_api_base_url(address: &str) -> Result<String, SdkError> {
    let url = Url::parse(address.trim())
        .map_err(|e| SdkError::Internal(format!("Invalid server URL: {e}")))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(SdkError::Internal(format!(
            "Unsupported URL scheme '{}', expected http or https",
            url.scheme()
        )));
    }
    if url.host_str().is_none() {
        return Err(SdkError::Internal(
            "Server URL is missing a host".to_string(),
        ));
    }

    let origin = url.origin().ascii_serialization();
    let path = url.path().trim_end_matches('/');
    let prefix = path.strip_suffix("/api").unwrap_or(path);
    let prefix = prefix.trim_end_matches('/');
    Ok(format!("{origin}{prefix}/api"))
}

fn format_naive_datetime(value: &NaiveDateTime) -> String {
    value.to_string().replace(' ', "T")
}

fn build_search_query(params: &SearchRequest) -> String {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query.append_pair("keyword", &params.keyword);
    if let Some(tags) = &params.tags {
        for tag in tags {
            query.append_pair("tags", tag);
        }
    }
    if let Some(lid) = params.lid {
        query.append_pair("lid", &lid.to_string());
    }
    if let Some(value) = &params.before_create_datetime {
        query.append_pair("before_create_datetime", &format_naive_datetime(value));
    }
    if let Some(value) = &params.after_create_datetime {
        query.append_pair("after_create_datetime", &format_naive_datetime(value));
    }
    if let Some(value) = &params.before_last_update_datetime {
        query.append_pair("before_last_update_datetime", &format_naive_datetime(value));
    }
    if let Some(value) = &params.after_last_update_datetime {
        query.append_pair("after_last_update_datetime", &format_naive_datetime(value));
    }
    if let Some(sort) = &params.sort {
        query.append_pair("sort_by", sort);
    }
    if let Some(page) = params.page {
        query.append_pair("page", &page.to_string());
    }
    query.append_pair("page_size", &params.page_size.to_string());
    query.finish()
}

fn build_ui_contributions_query(slot: &str) -> String {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query.append_pair("slot", slot);
    query.finish()
}

fn build_page_query<T: serde::Serialize>(params: &T) -> String {
    let mut pairs: Vec<String> = Vec::new();
    if let Ok(serde_json::Value::Object(map)) = serde_json::to_value(params) {
        for (key, value) in map {
            match value {
                serde_json::Value::String(s) if !s.is_empty() => pairs.push(format!("{key}={s}")),
                serde_json::Value::Number(n) => pairs.push(format!("{key}={n}")),
                serde_json::Value::Bool(b) => pairs.push(format!("{key}={b}")),
                _ => {}
            }
        }
    }
    if pairs.is_empty() {
        String::new()
    } else {
        format!("?{}", pairs.join("&"))
    }
}

fn classify_reqwest_error(e: reqwest::Error) -> SdkError {
    #[cfg(not(target_family = "wasm"))]
    let connection_failure = e.is_connect() || e.is_timeout();
    #[cfg(target_family = "wasm")]
    let connection_failure = e.is_request() || e.is_timeout();

    if connection_failure {
        SdkError::ConnectionFailed(e.to_string())
    } else if let Some(status) = e.status() {
        if status.as_u16() == 401 {
            SdkError::Unauthenticated
        } else {
            SdkError::HttpError {
                status: status.as_u16() as i32,
                message: e.to_string(),
            }
        }
    } else {
        SdkError::Internal(e.to_string())
    }
}

async fn check_status(resp: reqwest::Response) -> Result<reqwest::Response, SdkError> {
    let status = resp.status().as_u16();
    if status == 401 {
        return Err(SdkError::Unauthenticated);
    }
    if status >= 400 {
        let message = error_message(resp).await;
        return Err(SdkError::HttpError {
            status: status as i32,
            message,
        });
    }
    Ok(resp)
}

async fn error_message(resp: reqwest::Response) -> String {
    let status = resp.status().as_u16();
    let body = resp.text().await.unwrap_or_default();
    error_message_from_body(status, &body)
}

fn error_message_from_body(status: u16, body: &str) -> String {
    if let Ok(message) = serde_json::from_str::<Message<serde_json::Value>>(body) {
        let mut parts = Vec::new();
        if !message.message.is_empty() {
            parts.push(message.message);
        }
        if let Some(MessagePayload::Error(errors)) = message.payload {
            parts.push(format!("{errors:?}"));
        }
        if !parts.is_empty() {
            return parts.join(": ");
        }
    }
    if body.is_empty() {
        format!("HTTP {status}")
    } else {
        body.to_string()
    }
}

impl Api for HttpApi {
    fn new(server_url: &str) -> Result<Self, SdkError> {
        HttpApi::new(server_url)
    }

    fn set_token(&mut self, token: String) {
        *self.token.lock().unwrap() = Some(token);
    }

    fn get_token(&self) -> Option<String> {
        self.token.lock().unwrap().clone()
    }

    fn logout(&mut self) {
        *self.token.lock().unwrap() = None;
    }

    fn login(&mut self, payload: UserLogin) -> ApiFuture<'_, ()> {
        Box::pin(async move {
            let token: String = self.post("/user/login", &payload).await?;
            *self.token.lock().unwrap() = Some(token);
            Ok(())
        })
    }

    fn system_info(&self) -> ApiFuture<'_, SystemInfo> {
        Box::pin(async move { self.get("/system/info").await })
    }

    fn system_about(&self) -> ApiFuture<'_, String> {
        Box::pin(async move { self.get("/system/about").await })
    }

    fn system_log(&self, params: SystemLogRequest) -> ApiFuture<'_, SystemLogResponse> {
        Box::pin(async move { self.get_query("/system/log", &params).await })
    }

    fn system_log_files(&self) -> ApiFuture<'_, Vec<LogFileInfo>> {
        Box::pin(async move { self.get("/system/log/files").await })
    }

    fn system_restart(&self) -> ApiFuture<'_, ()> {
        Box::pin(async move { self.post_path("/system/restart").await })
    }

    fn system_shutdown(&self) -> ApiFuture<'_, ()> {
        Box::pin(async move { self.post_path("/system/shutdown").await })
    }

    fn system_delete_all(&self) -> ApiFuture<'_, ()> {
        Box::pin(async move { self.post_path("/system/all/delete").await })
    }

    fn user_get(&self, uid: u64) -> ApiFuture<'_, User> {
        Box::pin(async move { self.get(&format!("/user/{uid}")).await })
    }

    fn user_query(&self, params: UserQueryRequest) -> ApiFuture<'_, Vec<User>> {
        Box::pin(async move {
            let qs = build_page_query(&params);
            self.get(&format!("/user/query{qs}")).await
        })
    }

    fn user_register(&self, payload: UserSignUp) -> ApiFuture<'_, UserResp> {
        Box::pin(async move { self.post("/user/register", &payload).await })
    }

    fn user_delete(&self, uid: u64) -> ApiFuture<'_, ()> {
        Box::pin(async move { self.post_query("/user/delete", &format!("uid={uid}")).await })
    }

    fn user_role_add(&self, payload: UserRoleAddRequest) -> ApiFuture<'_, ()> {
        Box::pin(async move { self.post("/user/role/add", &payload).await })
    }

    fn user_query_devices(&self, params: DeviceQueryRequest) -> ApiFuture<'_, Vec<DeviceSession>> {
        Box::pin(async move {
            let qs = build_page_query(&params);
            self.get(&format!("/user/devices{qs}")).await
        })
    }

    fn logout_device(&self, did: u64) -> ApiFuture<'_, ()> {
        Box::pin(async move { self.post_path(&format!("/user/devices/{did}/logout")).await })
    }

    fn logout_user(&self, uid: u64) -> ApiFuture<'_, ()> {
        Box::pin(async move { self.post_path(&format!("/user/{uid}/logout")).await })
    }

    fn library_get(&self, lid: u64) -> ApiFuture<'_, Library> {
        Box::pin(async move { self.get(&format!("/library/{lid}")).await })
    }

    fn library_query(&self, params: LibraryQueryRequest) -> ApiFuture<'_, Vec<Library>> {
        Box::pin(async move {
            let qs = build_page_query(&params);
            self.get(&format!("/library/query{qs}")).await
        })
    }

    fn library_add(
        &self,
        payload: LibraryAdd,
    ) -> ApiFuture<'_, (Library, Vec<LibrariesRelatedTags>, Vec<LibraryPath>)> {
        Box::pin(async move { self.post("/library/add", &payload).await })
    }

    fn library_modify(&self, lid: u64, payload: LibraryModify) -> ApiFuture<'_, ()> {
        Box::pin(async move { self.post(&format!("/library/{lid}/modify"), &payload).await })
    }

    fn library_delete(&self, payload: LibraryDeleteRequest) -> ApiFuture<'_, ()> {
        Box::pin(async move {
            self.post_query("/library/delete", &format!("lid={}", payload.lid))
                .await
        })
    }

    fn library_type_all(&self) -> ApiFuture<'_, Vec<LibraryType>> {
        Box::pin(async move { self.get("/library/types/all").await })
    }

    fn tag_get(&self, tid: u64) -> ApiFuture<'_, Tag> {
        Box::pin(async move { self.get(&format!("/tag/{tid}")).await })
    }

    fn tag_add(&self, payload: TagAddRequest) -> ApiFuture<'_, u64> {
        Box::pin(async move { self.post("/tag/add", &payload).await })
    }

    fn tag_query(&self, params: TagQueryRequest) -> ApiFuture<'_, Vec<Tag>> {
        Box::pin(async move {
            let qs = build_page_query(&params);
            self.get(&format!("/tag/query{qs}")).await
        })
    }

    fn tag_group_get(&self, tgid: u64) -> ApiFuture<'_, TagGroup> {
        Box::pin(async move { self.get(&format!("/tag/group/{tgid}")).await })
    }

    fn tag_group_add(&self, payload: TagGroupAddRequest) -> ApiFuture<'_, u64> {
        Box::pin(async move { self.post("/tag/group/add", &payload).await })
    }

    fn tag_group_delete(&self, payload: TagGroupDeleteRequest) -> ApiFuture<'_, ()> {
        Box::pin(async move {
            self.post_query("/tag/group/delete", &format!("tgid={}", payload.tgid))
                .await
        })
    }

    fn tag_group_query(&self, params: TagGroupQueryRequest) -> ApiFuture<'_, Vec<TagGroup>> {
        Box::pin(async move {
            let qs = build_page_query(&params);
            self.get(&format!("/tag/group/query{qs}")).await
        })
    }

    fn tag_catalog(&self) -> ApiFuture<'_, Vec<TagCatalogEntry>> {
        Box::pin(async move { self.get("/tag/catalog").await })
    }

    fn resource_get(&self, rid: u64) -> ApiFuture<'_, Resource> {
        Box::pin(async move { self.get(&format!("/resource/{rid}")).await })
    }

    fn resource_query(&self, params: ResourceQueryRequest) -> ApiFuture<'_, Vec<Resource>> {
        Box::pin(async move {
            let qs = build_page_query(&params);
            self.get(&format!("/resource/query{qs}")).await
        })
    }

    fn resource_add(&self, payload: ResourceAddRequest) -> ApiFuture<'_, u64> {
        Box::pin(async move { self.post("/resource/add", &payload).await })
    }

    fn resource_modify(&self, rid: u64, payload: ResourceModifyRequest) -> ApiFuture<'_, ()> {
        Box::pin(async move {
            self.post(&format!("/resource/{rid}/modify"), &payload)
                .await
        })
    }

    fn resource_delete(&self, rid: u64) -> ApiFuture<'_, ()> {
        Box::pin(async move {
            self.post_query("/resource/delete", &format!("rid={rid}"))
                .await
        })
    }

    fn resource_add_tag(
        &self,
        rid: u64,
        tag_ids: Vec<u64>,
    ) -> ApiFuture<'_, Vec<ResourcesRelatedTags>> {
        Box::pin(async move {
            self.post(
                &format!("/resource/{rid}/tag/add"),
                &ResourceAddTagRequest { tags: tag_ids },
            )
            .await
        })
    }

    fn acl_query_role(&self) -> ApiFuture<'_, Vec<Role>> {
        Box::pin(async move { self.get("/user/acl/query/role").await })
    }

    fn acl_query_permission(&self) -> ApiFuture<'_, Vec<Permission>> {
        Box::pin(async move { self.get("/user/acl/query/permission").await })
    }

    fn acl_add_role(&self, payload: RoleAddRequest) -> ApiFuture<'_, ()> {
        Box::pin(async move { self.post("/user/acl/role/add", &payload).await })
    }

    fn acl_delete_role(&self, rid: u64) -> ApiFuture<'_, ()> {
        Box::pin(async move {
            self.post_query("/user/acl/role/delete", &format!("rid={rid}"))
                .await
        })
    }

    fn acl_add_permission(&self, payload: PermissionAddRequest) -> ApiFuture<'_, ()> {
        Box::pin(async move { self.post("/user/acl/permission/add", &payload).await })
    }

    fn acl_delete_permission(&self, pid: u64) -> ApiFuture<'_, ()> {
        Box::pin(async move {
            self.post_query("/user/acl/permission/delete", &format!("pid={pid}"))
                .await
        })
    }

    fn acl_add_permission_for_role(
        &self,
        payload: RoleLinkPermissionAddRequest,
    ) -> ApiFuture<'_, ()> {
        Box::pin(async move { self.post("/user/acl/role/permission/add", &payload).await })
    }

    fn plugin_info(&self) -> ApiFuture<'_, String> {
        Box::pin(async move { self.get("/plugin/info").await })
    }

    fn plugin_query(&self, params: PluginQueryRequest) -> ApiFuture<'_, Vec<PluginQueryItem>> {
        Box::pin(async move {
            let qs = build_page_query(&params);
            self.get(&format!("/plugin/query{qs}")).await
        })
    }

    fn plugin_health(&self, name: String) -> ApiFuture<'_, PluginHealth> {
        Box::pin(async move { self.get(&format!("/plugin/{name}/health")).await })
    }

    fn plugin_get_config(&self, name: String) -> ApiFuture<'_, PluginConfig> {
        Box::pin(async move { self.get(&format!("/plugin/{name}/config")).await })
    }

    fn plugin_set_config(&self, name: String, settings: String) -> ApiFuture<'_, ()> {
        Box::pin(async move {
            self.post(
                &format!("/plugin/{name}/config"),
                &PluginConfigRequest { settings },
            )
            .await
        })
    }

    fn plugin_command(
        &self,
        name: String,
        command: String,
        args: Vec<String>,
    ) -> ApiFuture<'_, ()> {
        Box::pin(async move {
            self.post(
                &format!("/plugin/{name}/command"),
                &PluginCommandRequest {
                    name: command,
                    args,
                },
            )
            .await
        })
    }

    fn plugin_install(&self, payload: InstallPlugin) -> ApiFuture<'_, ()> {
        Box::pin(async move {
            match payload {
                InstallPlugin::Url(url) => {
                    self.post_query("/plugin/install", &format!("url={url}"))
                        .await
                }
                InstallPlugin::Data(data) => self.post_binary("/plugin/install", data).await,
            }
        })
    }

    fn plugin_uninstall(&self, name: String) -> ApiFuture<'_, ()> {
        Box::pin(async move { self.post_path(&format!("/plugin/{name}/uninstall")).await })
    }

    fn plugin_enable(&self, name: String) -> ApiFuture<'_, ()> {
        Box::pin(async move { self.post_path(&format!("/plugin/{name}/enable")).await })
    }

    fn plugin_disable(&self, name: String) -> ApiFuture<'_, ()> {
        Box::pin(async move { self.post_path(&format!("/plugin/{name}/disable")).await })
    }

    fn plugin_reload(&self, name: String) -> ApiFuture<'_, ()> {
        Box::pin(async move { self.post_path(&format!("/plugin/{name}/reload")).await })
    }

    fn ui_contributions(&self, slot: String) -> ApiFuture<'_, Vec<UiContributionDocument>> {
        Box::pin(async move {
            let query = build_ui_contributions_query(&slot);
            self.get(&format!("/ui/contributions?{query}")).await
        })
    }

    fn scanner_task_add(&self, payload: ScanTaskAddRequest) -> ApiFuture<'_, ScanTask> {
        Box::pin(async move { self.post("/scanner/task/add", &payload).await })
    }

    fn scanner_task_get(&self, id: u64) -> ApiFuture<'_, ScanTask> {
        Box::pin(async move { self.get(&format!("/scanner/task/{id}")).await })
    }

    fn scanner_task_query(&self, params: ScanTaskQueryRequest) -> ApiFuture<'_, Vec<ScanTask>> {
        Box::pin(async move {
            let qs = build_page_query(&params);
            self.get(&format!("/scanner/task/query{qs}")).await
        })
    }

    fn scanner_task_cancel(&self, id: u64) -> ApiFuture<'_, ScanTask> {
        Box::pin(async move { self.post_path(&format!("/scanner/task/{id}/cancel")).await })
    }

    fn scanner_info(&self) -> ApiFuture<'_, ScannerInfo> {
        Box::pin(async move { self.get("/scanner/info").await })
    }

    fn metadata_query<T: MetadataExtend>(
        &self,
        root: MetadataQueryKey,
        depth: usize,
        lid: Option<u64>,
    ) -> ApiFuture<'_, Metadata<T>> {
        Box::pin(async move {
            let root = match root {
                MetadataQueryKey::Id(rid) => rid.to_string(),
                MetadataQueryKey::Root => "root".to_string(),
            };
            let lid_query = lid.map(|lid| format!("&lid={lid}")).unwrap_or_default();
            self.get(&format!("/metadata/query/{root}?depth={depth}{lid_query}"))
                .await
        })
    }

    fn metadata_get<T: MetadataExtend>(&self, rid: u64) -> ApiFuture<'_, Metadata<T>> {
        Box::pin(async move { self.get(&format!("/metadata/{rid}")).await })
    }

    fn path_sub_path(&self, path: String, show_hide: bool) -> ApiFuture<'_, Vec<String>> {
        Box::pin(async move {
            self.get(&format!(
                "/scanner/path/list?path={path}&show_hide={show_hide}"
            ))
            .await
        })
    }

    fn initialize(&self, payload: InitializeConfig) -> ApiFuture<'_, InitStatus> {
        Box::pin(async move { self.post("/initialize", &payload).await })
    }

    fn search(&self, params: SearchRequest) -> ApiFuture<'_, Vec<Resource>> {
        Box::pin(async move {
            let qs = build_search_query(&params);
            self.get(&format!("/search?{qs}")).await
        })
    }

    fn openapi(&self) -> ApiFuture<'_, String> {
        Box::pin(async move { self.get_text("/openapi.yaml").await })
    }

    fn docs(&self) -> ApiFuture<'_, String> {
        Box::pin(async move { self.get_text("/docs").await })
    }

    fn user_upload_avatar(&self, uid: u64, data: Vec<u8>) -> ApiFuture<'_, PushResponse> {
        Box::pin(async move {
            self.post_binary(&format!("/user/{uid}/avatar/upload"), data)
                .await
        })
    }

    fn item_push(&self, data: Vec<u8>) -> ApiFuture<'_, PushResponse> {
        Box::pin(async move { self.post_binary("/item/push", data).await })
    }

    fn item_pull(&self, id: u64) -> ApiFuture<'_, Vec<u8>> {
        Box::pin(async move { self.get_vec(&format!("/item/{id}/pull")).await })
    }
}

#[cfg(test)]
mod tests {
    use super::normalize_api_base_url;

    #[test]
    fn empty_payload_extracts_unit() {
        let msg: crate::types::Message<()> = serde_json::from_str(
            r#"{"code":"200","message":"","status":"success","datetime":"2026-01-01T00:00:00Z","pagination":null}"#,
        )
        .unwrap();
        assert!(super::HttpApi::extract(msg).is_ok());
    }

    #[test]
    fn api_and_root_urls_are_derived_from_server_url() {
        let api = super::HttpApi::new("https://example.com/cosmox/").unwrap();
        assert_eq!(api.api_url(), "https://example.com/cosmox/api");
        assert_eq!(api.root_url(), "https://example.com/cosmox");
    }

    #[test]
    fn root_url_appends_api() {
        assert_eq!(
            normalize_api_base_url("http://localhost:8080").unwrap(),
            "http://localhost:8080/api"
        );
        assert_eq!(
            normalize_api_base_url("https://example.com/").unwrap(),
            "https://example.com/api"
        );
    }

    #[test]
    fn base_path_is_preserved_before_api() {
        assert_eq!(
            normalize_api_base_url("http://host:8080/baseUrl").unwrap(),
            "http://host:8080/baseUrl/api"
        );
        assert_eq!(
            normalize_api_base_url("https://example.com/cosmox/web/").unwrap(),
            "https://example.com/cosmox/web/api"
        );
    }

    #[test]
    fn existing_api_suffix_is_not_duplicated() {
        assert_eq!(
            normalize_api_base_url("http://localhost:8080/base/api/").unwrap(),
            "http://localhost:8080/base/api"
        );
        assert_eq!(
            normalize_api_base_url("http://localhost:8080/api").unwrap(),
            "http://localhost:8080/api"
        );
    }

    #[test]
    fn ipv6_and_default_ports_are_handled() {
        assert_eq!(
            normalize_api_base_url("https://[::1]/base").unwrap(),
            "https://[::1]/base/api"
        );
        assert_eq!(
            normalize_api_base_url("http://[::1]:9090/base").unwrap(),
            "http://[::1]:9090/base/api"
        );
    }

    #[test]
    fn non_http_scheme_is_rejected() {
        assert!(normalize_api_base_url("ftp://localhost/base").is_err());
        assert!(normalize_api_base_url("not a url").is_err());
    }

    #[test]
    fn naive_datetime_query_format_is_iso() {
        let value =
            chrono::NaiveDateTime::parse_from_str("2026-01-01 00:00:00", "%Y-%m-%d %H:%M:%S")
                .unwrap();
        assert_eq!(super::format_naive_datetime(&value), "2026-01-01T00:00:00");
    }

    #[test]
    fn error_message_uses_envelope_message_and_errors() {
        let body = r#"{"code":"400","message":"bad request","status":"failed","datetime":"2026-01-01T00:00:00Z","errors":["x"]}"#;
        let message = super::error_message_from_body(400, body);
        assert!(message.starts_with("bad request"));
        assert!(message.contains("x"));
    }

    #[test]
    fn error_message_falls_back_to_body_or_status() {
        assert_eq!(super::error_message_from_body(500, "plain"), "plain");
        assert_eq!(super::error_message_from_body(500, ""), "HTTP 500");
    }

    #[test]
    fn ui_contributions_query_encodes_slot() {
        assert_eq!(
            super::build_ui_contributions_query("library.view.content"),
            "slot=library.view.content"
        );
    }

    #[test]
    fn search_query_encodes_repeated_tags() {
        let params = crate::types::SearchRequest {
            keyword: "a b".to_string(),
            tags: Some(vec!["x y".to_string(), "z".to_string()]),
            lid: Some(7),
            before_create_datetime: None,
            after_create_datetime: None,
            before_last_update_datetime: None,
            after_last_update_datetime: None,
            sort: Some("rid".to_string()),
            page: Some(2),
            page_size: 40,
        };
        assert_eq!(
            super::build_search_query(&params),
            "keyword=a+b&tags=x+y&tags=z&lid=7&sort_by=rid&page=2&page_size=40"
        );
    }
}
