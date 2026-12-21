//! Home user folder storage client, cache, path safety validation, and POSIX permissions.

use std::{
    fmt,
    path::{Component, Path, PathBuf},
    sync::LazyLock,
    time::{Duration, Instant},
};

use dashmap::DashMap;
use reqwest::{StatusCode, header};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    CONFIG,
    db::{
        DbConn,
        models::{HubUser, UserId},
    },
    nomidocloud::hub::mode,
};

const STORAGE_CACHE_TTL: Duration = Duration::from_secs(60);
const FETCH_TIMEOUT: Duration = Duration::from_secs(5);

/// C-1 `?app=` id: Home resolves password's per-app `app_path` (`home_subdir` `apps/vault`, F-10 D-2).
const HOME_APP_ID: &str = "password";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeStorageInfo {
    pub path: String,
    /// Per-app path from C-1 (`<path>/<home_subdir>`); omitted by pre-F-10 Homes.
    #[serde(default)]
    pub app_path: Option<String>,
    #[serde(default)]
    pub read_only: bool,
}

impl HomeStorageInfo {
    /// Validated per-app storage root: C-1 `app_path` when present, else legacy `<path>/password`.
    pub fn app_root(&self) -> Result<std::borrow::Cow<'_, str>, HomeStorageError> {
        match &self.app_path {
            Some(app_path) => Ok(std::borrow::Cow::Borrowed(validate_storage_path(app_path)?)),
            None => Ok(std::borrow::Cow::Owned(format!("{}/password", validate_storage_path(&self.path)?))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeStorageKind {
    Attachments,
    Sends,
}

impl HomeStorageKind {
    #[must_use]
    pub const fn dir_name(self) -> &'static str {
        match self {
            Self::Attachments => "attachments",
            Self::Sends => "sends",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HomeStorageError {
    UnknownUser,
    InvalidApp,
    ReadOnly,
    Unavailable(String),
    InvalidPath(String),
}

impl fmt::Display for HomeStorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownUser => f.write_str("Unknown Home user"),
            Self::InvalidApp => f.write_str("App not installed on Home (INVALID_APP)"),
            Self::ReadOnly => f.write_str("User storage is currently read-only"),
            Self::Unavailable(msg) => write!(f, "Home storage unavailable: {msg}"),
            Self::InvalidPath(msg) => write!(f, "Invalid Home storage path: {msg}"),
        }
    }
}

impl std::error::Error for HomeStorageError {}

impl From<HomeStorageError> for crate::Error {
    fn from(err: HomeStorageError) -> Self {
        match err {
            HomeStorageError::ReadOnly => storage_read_only_error(),
            HomeStorageError::UnknownUser => Self::new_msg("Home user not found").with_code(404),
            HomeStorageError::InvalidApp => Self::new("App not installed on Home", "INVALID_APP").with_code(502),
            HomeStorageError::InvalidPath(msg) => Self::new("Invalid user storage path", msg).with_code(502),
            HomeStorageError::Unavailable(msg) => Self::new("Home storage unavailable", msg).with_code(503),
        }
    }
}

/// Returns the canonical HTTP 503 error payload for read-only Home storage mutations.
#[must_use]
pub fn storage_read_only_error() -> crate::Error {
    crate::Error::from((
        "STORAGE_READ_ONLY",
        json!({
            "error": "STORAGE_READ_ONLY",
            "message": "User storage is currently read-only"
        }),
    ))
    .with_code(503)
}

#[derive(Debug, Clone)]
struct CachedStorage {
    info: HomeStorageInfo,
    fetched_at: Instant,
}

static STORAGE_CACHE: LazyLock<DashMap<String, CachedStorage>> = LazyLock::new(DashMap::new);

static HOME_HTTP_CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    drop(rustls::crypto::ring::default_provider().install_default());
    let mut headers = header::HeaderMap::new();
    headers.insert(header::USER_AGENT, header::HeaderValue::from_static("NomidocloudPassword"));
    reqwest::Client::builder()
        .default_headers(headers)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(FETCH_TIMEOUT)
        .build()
        .expect("Failed to build Home storage HTTP client")
});

/// Validates a strict hyphenated UUID string and returns its canonical lowercase form.
#[must_use]
pub fn validate_uuid(raw: &str) -> Option<String> {
    let parsed = uuid::Uuid::parse_str(raw).ok()?;
    let canonical = parsed.hyphenated().to_string();
    if raw.eq_ignore_ascii_case(&canonical) {
        Some(canonical)
    } else {
        None
    }
}

/// Validates a storage root path returned by Home: must be absolute, non-root, and free of
/// traversal (`..`/`.`), control characters, `?`, `#`, and backslashes.
pub fn validate_storage_path(raw: &str) -> Result<&str, HomeStorageError> {
    if raw.is_empty() || !raw.starts_with('/') {
        return Err(HomeStorageError::InvalidPath("path must be absolute".to_owned()));
    }
    if raw.chars().any(|c| c.is_control() || matches!(c, '?' | '#' | '\\')) {
        return Err(HomeStorageError::InvalidPath("path contains forbidden characters".to_owned()));
    }
    if raw.contains("..") || raw.split('/').any(|seg| seg == "." || seg == "..") {
        return Err(HomeStorageError::InvalidPath("path contains traversal segments".to_owned()));
    }
    if raw.trim_end_matches('/').is_empty() {
        return Err(HomeStorageError::InvalidPath("path cannot be filesystem root".to_owned()));
    }
    let mut has_normal = false;
    for comp in Path::new(raw).components() {
        match comp {
            Component::RootDir => {}
            Component::Normal(_) => has_normal = true,
            _ => return Err(HomeStorageError::InvalidPath("path contains invalid components".to_owned())),
        }
    }
    if !has_normal {
        return Err(HomeStorageError::InvalidPath("path has no directory segment".to_owned()));
    }
    Ok(raw)
}

fn validate_child_segment(seg: &str) -> Result<&str, HomeStorageError> {
    if seg.is_empty()
        || seg == "."
        || seg == ".."
        || seg.contains("..")
        || seg.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | '?' | '#'))
    {
        return Err(HomeStorageError::InvalidPath("invalid child path segment".to_owned()));
    }
    let mut comps = Path::new(seg).components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) => Ok(seg),
        _ => Err(HomeStorageError::InvalidPath("invalid child path segment".to_owned())),
    }
}

/// Builds `<app_root>/{attachments|sends}/<parent_id>/<file_id>` after validating all components.
/// `app_root` is the C-1 `app_path` (e.g. `.../homes/<uuid>/apps/vault`), see `HomeStorageInfo::app_root`.
pub fn app_subdir(
    app_root: &str,
    kind: HomeStorageKind,
    parent_id: &str,
    file_id: &str,
) -> Result<PathBuf, HomeStorageError> {
    let base = validate_storage_path(app_root)?;
    let parent = validate_child_segment(parent_id)?;
    let file = validate_child_segment(file_id)?;

    let mut path = PathBuf::from(base);
    path.push(kind.dir_name());
    path.push(parent);
    path.push(file);
    Ok(path)
}

pub fn ensure_writable(info: &HomeStorageInfo) -> Result<(), HomeStorageError> {
    if info.read_only {
        Err(HomeStorageError::ReadOnly)
    } else {
        Ok(())
    }
}

fn validate_home_internal_url(raw_url: &str) -> Result<url::Url, HomeStorageError> {
    let parsed = url::Url::parse(raw_url.trim())
        .map_err(|_| HomeStorageError::Unavailable("invalid HOME_INTERNAL_URL".to_owned()))?;
    if parsed.host().is_none() || !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(HomeStorageError::Unavailable("invalid HOME_INTERNAL_URL".to_owned()));
    }
    let scheme_ok = match parsed.scheme() {
        "https" => true,
        "http" => mode::is_home_or_loopback_http(&parsed),
        _ => false,
    };
    if !scheme_ok {
        return Err(HomeStorageError::Unavailable("HOME_INTERNAL_URL scheme not allowed".to_owned()));
    }
    Ok(parsed)
}

async fn fetch_storage_from_url(base_url: &str, uid: &str) -> Result<HomeStorageInfo, HomeStorageError> {
    let parsed_base = validate_home_internal_url(base_url)?;
    // C-1 (F-10): `?app=password` makes Home return the per-app `app_path` (`apps/vault`).
    let url = format!(
        "{}/internal/users/{uid}/storage?app={HOME_APP_ID}",
        parsed_base.as_str().trim_end_matches('/')
    );
    let response = HOME_HTTP_CLIENT.get(url).send().await.map_err(|_| {
        warn!("Home storage fetch failed: request error");
        HomeStorageError::Unavailable("request error".to_owned())
    })?;
    let status = response.status();
    if status.is_redirection() {
        warn!("Home storage fetch failed: redirect rejected ({status})");
        return Err(HomeStorageError::Unavailable("redirect rejected".to_owned()));
    }
    if status == StatusCode::NOT_FOUND {
        return Err(HomeStorageError::UnknownUser);
    }
    if status == StatusCode::BAD_REQUEST {
        // C-1 / E4: 400 INVALID_APP when the app is uninstalled or unknown on the Home.
        let body = response.text().await.unwrap_or_default();
        let code = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_owned));
        if code.as_deref() == Some("INVALID_APP") {
            warn!("Home storage fetch failed: INVALID_APP");
            return Err(HomeStorageError::InvalidApp);
        }
        warn!("Home storage fetch failed: HTTP status {}", status.as_u16());
        return Err(HomeStorageError::Unavailable(format!("HTTP {}", status.as_u16())));
    }
    if !status.is_success() {
        warn!("Home storage fetch failed: HTTP status {}", status.as_u16());
        return Err(HomeStorageError::Unavailable(format!("HTTP {}", status.as_u16())));
    }
    let info: HomeStorageInfo = response.json().await.map_err(|_| {
        warn!("Home storage fetch failed: invalid response payload");
        HomeStorageError::Unavailable("invalid storage payload".to_owned())
    })?;
    validate_storage_path(&info.path)?;
    if let Some(app_path) = &info.app_path {
        validate_storage_path(app_path)?;
    }
    Ok(info)
}

async fn resolve_with_cache_and_url(
    cache: &DashMap<String, CachedStorage>,
    base_url: &str,
    uid: &str,
    now: Instant,
) -> Result<HomeStorageInfo, HomeStorageError> {
    if let Some(entry) = cache.get(uid)
        && now.saturating_duration_since(entry.fetched_at) < STORAGE_CACHE_TTL
    {
        return Ok(entry.info.clone());
    }
    match fetch_storage_from_url(base_url, uid).await {
        Ok(info) => {
            cache.insert(
                uid.to_owned(),
                CachedStorage {
                    info: info.clone(),
                    fetched_at: Instant::now(),
                },
            );
            Ok(info)
        }
        Err(HomeStorageError::UnknownUser) => {
            cache.remove(uid);
            Err(HomeStorageError::UnknownUser)
        }
        Err(e) => Err(e),
    }
}

/// Resolves Home user storage for `user_uuid` when running in Home mode.
/// Returns `Ok(None)` outside Home mode.
pub async fn resolve_user_storage(
    user_uuid: &UserId,
    conn: &DbConn,
) -> Result<Option<HomeStorageInfo>, HomeStorageError> {
    if !CONFIG.is_home_mode() {
        return Ok(None);
    }
    let hub_user = HubUser::find_by_user(user_uuid, conn).await;
    let raw_uid = hub_user.as_ref().map_or(&**user_uuid, |h| h.hub_sub.as_str());
    let uid = validate_uuid(raw_uid).ok_or(HomeStorageError::UnknownUser)?;
    let info = resolve_with_cache_and_url(&STORAGE_CACHE, &CONFIG.home_internal_url(), &uid, Instant::now()).await?;
    Ok(Some(info))
}

/// Removes a user's cached storage entry without performing an HTTP fetch.
pub fn invalidate_cached(user_uuid: &str) {
    if let Some(uid) = validate_uuid(user_uuid) {
        STORAGE_CACHE.remove(&uid);
    }
}

/// Invalidates the cached storage entry for `user_uuid` and triggers a best-effort refresh.
pub async fn invalidate_and_refresh(user_uuid: &str) {
    let Some(uid) = validate_uuid(user_uuid) else {
        return;
    };
    STORAGE_CACHE.remove(&uid);
    if CONFIG.is_home_mode()
        && let Err(e) = resolve_with_cache_and_url(&STORAGE_CACHE, &CONFIG.home_internal_url(), &uid, Instant::now()).await
    {
        debug!("Best-effort Home storage refresh skipped: {e}");
    }
}

fn set_mode_0750(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o750))?;
    }
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// Creates `dir` (and any missing parents) with POSIX mode `0o750` applied at creation time.
/// A directory that already existed is chmod-ed as a fallback.
pub fn ensure_dir_0750(dir: &Path) -> std::io::Result<()> {
    let existed = dir.is_dir();
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o750);
    }
    builder.create(dir)?;
    if existed {
        set_mode_0750(dir)?;
    }
    Ok(())
}

/// Open options that create a file with POSIX mode `0o640` at creation time.
/// With `overwrite` an existing file is truncated, otherwise creation must be exclusive.
#[must_use]
pub fn file_open_options_0640(overwrite: bool) -> std::fs::OpenOptions {
    let mut options = std::fs::OpenOptions::new();
    options.write(true);
    if overwrite {
        options.create(true).truncate(true);
    } else {
        options.create_new(true);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o640);
    }
    options
}

/// Applies POSIX mode `0o640` to `file` (fallback for files that existed before the write).
pub fn set_file_0640(file: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o640))?;
    }
    #[cfg(not(unix))]
    let _ = file;
    Ok(())
}


#[cfg(test)]
mod tests;
