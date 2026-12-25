//! The active catalogue: the snapshot shipped with the app, or a newer downloaded one once a
//! download source is set. A failed download leaves the active data intact.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, RwLock};
use std::time::Duration;

use baras_engine::effects::catalogue::{CATALOGUE_VERSION, Catalogue};
use baras_types::catalogue::CatalogueRefresh;
use reqwest::{Client, Response, StatusCode, Url, header};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use super::ServiceHandle;
use super::map_store::sha256_hex;

/// Where catalogue updates come from. `None`: only the shipped data is used and nothing is fetched
const API: Option<&str> = None;
const CACHE_LIMIT: usize = 32 * 1024 * 1024;
const MANIFEST_LIMIT: usize = 256 * 1024;
const FILE_LIMIT: usize = 4 * 1024 * 1024;
const DOWNLOAD_LIMIT: usize = 16 * 1024 * 1024;

#[derive(Debug, Deserialize, Serialize)]
struct Manifest {
    format: u32,
    data_version: String,
    files: BTreeMap<String, FileInfo>,
}

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
struct FileInfo {
    sha256: String,
    bytes: usize,
}

#[derive(Debug, Deserialize, Serialize)]
struct Snapshot {
    source: String,
    etag: Option<String>,
    manifest: Manifest,
    files: BTreeMap<String, toml::Table>,
}

#[derive(Deserialize)]
struct LegacySnapshot {
    source: String,
    etag: Option<String>,
    manifest: Manifest,
    files: BTreeMap<String, String>,
}

fn is_catalogue_file(path: &str) -> bool {
    let Some((folder, name)) = path.split_once('/') else {
        return false;
    };
    matches!(folder, "effects" | "talents")
        && name.strip_suffix(".json").is_some_and(|stem| {
            !stem.is_empty()
                && stem
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        })
}

impl Manifest {
    fn catalogue_files(&self) -> impl Iterator<Item = (&String, &FileInfo)> {
        self.files.iter().filter(|(path, _)| is_catalogue_file(path))
    }

    fn validate(&self) -> Result<(), String> {
        if self.format != CATALOGUE_VERSION || self.data_version.trim().is_empty() {
            return Err(format!("Unsupported catalogue manifest (format {})", self.format));
        }
        let mut total = 0;
        for (path, info) in self.catalogue_files() {
            if info.bytes == 0
                || info.bytes > FILE_LIMIT
                || info.sha256.len() != 64
                || !info.sha256.bytes().all(|c| c.is_ascii_hexdigit())
            {
                return Err(format!("Invalid size or SHA-256 for {path}"));
            }
            total += info.bytes;
            if total > DOWNLOAD_LIMIT {
                return Err("Catalogue snapshot exceeds the download limit".into());
            }
        }
        Ok(())
    }
}

impl FileInfo {
    fn matches(&self, body: &[u8]) -> bool {
        self.bytes == body.len() && sha256_hex(body).eq_ignore_ascii_case(&self.sha256)
    }

    fn convert(&self, path: &str, body: &[u8]) -> Result<toml::Table, String> {
        if !self.matches(body) {
            return Err(format!("Catalogue checksum or size did not match for {path}"));
        }
        serde_json::from_slice(body).map_err(|e| format!("Cannot convert {path} to TOML: {e}"))
    }
}

impl TryFrom<LegacySnapshot> for Snapshot {
    type Error = String;

    fn try_from(old: LegacySnapshot) -> Result<Self, Self::Error> {
        old.manifest.validate()?;
        let mut files = BTreeMap::new();
        for (path, info) in old.manifest.catalogue_files() {
            let body = old
                .files
                .get(path)
                .ok_or_else(|| format!("Missing catalogue file {path}"))?;
            files.insert(path.clone(), info.convert(path, body.as_bytes())?);
        }
        Ok(Self {
            source: old.source,
            etag: old.etag,
            manifest: old.manifest,
            files,
        })
    }
}

impl Snapshot {
    fn catalogue(&self) -> Result<Catalogue, String> {
        self.manifest.validate()?;
        let mut catalogue = Catalogue::default();
        for (path, _) in self.manifest.catalogue_files() {
            let body = self
                .files
                .get(path)
                .ok_or_else(|| format!("Missing catalogue file {path}"))?;
            catalogue.add_document(path, body.clone())?;
        }
        catalogue.validate()?;
        Ok(catalogue)
    }
}

/// `BARAS_CATALOGUE_URL`, else `API`; `None` when downloads are off
fn configured_url() -> Option<String> {
    std::env::var("BARAS_CATALOGUE_URL")
        .ok()
        .filter(|url| !url.trim().is_empty())
        .or_else(|| API.map(str::to_owned))
}

pub(crate) fn catalogue_downloads_enabled() -> bool {
    configured_url().is_some()
}

fn parse_url(raw: &str) -> Result<Url, String> {
    let url = Url::parse(&format!("{}/", raw.trim_end_matches('/'))).map_err(|e| e.to_string())?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if !(url.scheme() == "https" || url.scheme() == "http" && local)
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Catalogue URL must be an HTTPS directory or a local test server".into());
    }
    Ok(url)
}

/// Dotted version numbers compared as numbers; anything else is never newer
fn is_newer(version: &str, than: &str) -> bool {
    let parse = |v: &str| -> Option<Vec<u32>> { v.trim().split('.').map(|n| n.parse().ok()).collect() };
    parse(version).is_some_and(|v| parse(than).is_none_or(|t| v > t))
}

fn cache_path() -> Option<PathBuf> {
    baras_core::paths::definitions_dir().map(|p| p.join("catalogue-cache.toml"))
}

fn read_cache_text(path: &std::path::Path) -> Option<String> {
    if std::fs::metadata(path).ok()?.len() > CACHE_LIMIT as u64 {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

fn save_cache(path: &std::path::Path, snapshot: &Snapshot) -> Result<(), String> {
    let text = toml::to_string_pretty(snapshot).map_err(|e| e.to_string())?;
    if text.len() > CACHE_LIMIT {
        return Err("Catalogue snapshot exceeds the cache size limit".into());
    }
    baras_engine::atomic_write::write_atomic(path, text.as_bytes()).map_err(|e| e.to_string())
}

fn read_cache(url: &Url) -> Option<(Snapshot, Catalogue)> {
    let path = cache_path()?;
    let cached_toml = read_cache_text(&path).and_then(|text| toml::from_str::<Snapshot>(&text).ok());
    let should_migrate = cached_toml.is_none();
    let cached = cached_toml.or_else(|| {
        let text = read_cache_text(&path.with_extension("json"))?;
        let old = serde_json::from_str::<LegacySnapshot>(&text).ok()?;
        Snapshot::try_from(old).ok()
    })?;
    if cached.source != url.as_str() {
        return None;
    }
    let catalogue = cached
        .catalogue()
        .inspect_err(|error| tracing::warn!(%error, "Ignoring invalid catalogue cache"))
        .ok()?;
    if should_migrate && let Err(error) = save_cache(&path, &cached) {
        tracing::warn!(%error, "Cannot migrate catalogue cache to TOML");
    }
    Some((cached, catalogue))
}

/// The snapshot shipped with the app and its version
fn bundled(app: &AppHandle) -> &'static (String, Arc<Catalogue>) {
    static BUNDLED: OnceLock<(String, Arc<Catalogue>)> = OnceLock::new();
    BUNDLED.get_or_init(|| {
        app.path()
            .resolve("definitions/catalogue", tauri::path::BaseDirectory::Resource)
            .map_err(|e| e.to_string())
            .and_then(|dir| {
                let version = std::fs::read_to_string(dir.join("VERSION")).unwrap_or_default();
                Ok((version.trim().to_owned(), Arc::new(Catalogue::load_snapshot(&dir)?)))
            })
            .inspect_err(|error| tracing::error!(%error, "Cannot load bundled catalogue"))
            .unwrap_or_default()
    })
}

fn active(app: &AppHandle) -> &'static RwLock<Arc<Catalogue>> {
    static ACTIVE: OnceLock<RwLock<Arc<Catalogue>>> = OnceLock::new();
    ACTIVE.get_or_init(|| {
        let (version, shipped) = bundled(app);
        let cached = configured_url()
            .and_then(|raw| parse_url(&raw).ok())
            .and_then(|url| read_cache(&url))
            .filter(|(snapshot, _)| is_newer(&snapshot.manifest.data_version, version));
        RwLock::new(match cached {
            Some((_, mut catalogue)) => {
                catalogue.fill_descriptions(shipped);
                Arc::new(catalogue)
            }
            None => shipped.clone(),
        })
    })
}

pub(crate) fn load_catalogue(app: &AppHandle) -> Arc<Catalogue> {
    active(app).read().unwrap_or_else(|poison| poison.into_inner()).clone()
}

async fn read_body(response: Response, max: usize) -> Result<Vec<u8>, String> {
    let mut response = response.error_for_status().map_err(|e| e.to_string())?;
    if response.content_length().is_some_and(|n| n > max as u64) {
        return Err("Catalogue response exceeds the expected size".into());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if chunk.len() > max - body.len() {
            return Err("Catalogue response exceeds the expected size".into());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

async fn fetch_snapshot(client: &Client, url: &Url, old: Option<&Snapshot>) -> Result<Option<Snapshot>, String> {
    let mut request = client.get(url.join("index.json").map_err(|e| e.to_string())?);
    if let Some(etag) = old.and_then(|s| s.etag.as_ref()) {
        request = request.header(header::IF_NONE_MATCH, etag);
    }
    let manifest = request.send().await.map_err(|e| e.to_string())?;
    if manifest.status() == StatusCode::NOT_MODIFIED {
        return old
            .map(|_| None)
            .ok_or_else(|| "Catalogue server returned 304 without a cached snapshot".into());
    }
    let etag = manifest
        .headers()
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let manifest: Manifest = serde_json::from_slice(&read_body(manifest, MANIFEST_LIMIT).await?)
        .map_err(|e| format!("Invalid catalogue manifest: {e}"))?;
    manifest.validate()?;

    let mut files = BTreeMap::new();
    for (path, info) in manifest.catalogue_files() {
        let existing = old
            .filter(|s| s.manifest.files.get(path) == Some(info))
            .and_then(|s| s.files.get(path));
        let body = if let Some(body) = existing {
            body.clone()
        } else {
            let response = client
                .get(url.join(path).map_err(|e| e.to_string())?)
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let bytes = read_body(response, info.bytes).await?;
            info.convert(path, &bytes)?
        };
        files.insert(path.clone(), body);
    }
    Ok(Some(Snapshot {
        source: url.to_string(),
        etag,
        manifest,
        files,
    }))
}

pub(crate) async fn refresh_catalogue(app: &AppHandle, service: &ServiceHandle) -> Result<CatalogueRefresh, String> {
    static REFRESH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let url = parse_url(&configured_url().ok_or("No catalogue download source is set")?)?;
    let _guard = REFRESH.lock().await;
    let old = read_cache(&url).map(|(snapshot, _)| snapshot);
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    let snapshot = tokio::time::timeout(Duration::from_secs(45), fetch_snapshot(&client, &url, old.as_ref()))
        .await
        .map_err(|_| "Catalogue refresh timed out".to_string())??;
    let Some(snapshot) = snapshot else {
        return Ok(CatalogueRefresh {
            version: old.unwrap().manifest.data_version,
            updated: false,
        });
    };
    let (shipped_version, shipped) = bundled(app);
    if !is_newer(&snapshot.manifest.data_version, shipped_version) {
        return Ok(CatalogueRefresh {
            version: shipped_version.clone(),
            updated: false,
        });
    }
    let changed = old.as_ref().is_none_or(|old| old.files != snapshot.files);
    let mut catalogue = snapshot.catalogue()?;
    catalogue.fill_descriptions(shipped);
    let path = cache_path().ok_or("Cannot determine catalogue cache path")?;
    save_cache(&path, &snapshot)?;
    if changed {
        *active(app).write().unwrap_or_else(|poison| poison.into_inner()) = Arc::new(catalogue);
        service.reload_effect_definitions().await?;
        let _ = app.emit("catalogue-updated", ());
    }
    Ok(CatalogueRefresh {
        version: snapshot.manifest.data_version,
        updated: changed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn a_full_wire_snapshot_round_trips_through_the_toml_cache() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../definitions/catalogue");
        let mut legacy = LegacySnapshot {
            source: "https://example.com/v1/".to_string(),
            etag: Some("\"test\"".to_string()),
            manifest: Manifest {
                format: CATALOGUE_VERSION,
                data_version: "test".into(),
                files: BTreeMap::new(),
            },
            files: BTreeMap::new(),
        };
        for folder in ["effects", "talents"] {
            for entry in std::fs::read_dir(root.join(folder)).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_stem().unwrap().to_str().unwrap();
                let key = format!("{folder}/{name}.json");
                let document: toml::Table = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
                let json = serde_json::to_string(&document).unwrap();
                legacy.manifest.files.insert(
                    key.clone(),
                    FileInfo {
                        sha256: sha256_hex(json.as_bytes()),
                        bytes: json.len(),
                    },
                );
                legacy.files.insert(key, json);
            }
        }
        let snapshot = Snapshot::try_from(legacy).unwrap();
        let cached: Snapshot = toml::from_str(&toml::to_string_pretty(&snapshot).unwrap()).unwrap();
        let original = Catalogue::load_snapshot(&root).unwrap();
        let reloaded = cached.catalogue().unwrap();
        assert_eq!(snapshot.files, cached.files);
        assert_eq!(original.trees, reloaded.trees);
        assert_eq!(original.meta, reloaded.meta);
        assert_eq!(
            serde_json::to_value(original.effects).unwrap(),
            serde_json::to_value(reloaded.effects).unwrap(),
        );
    }

    #[test]
    fn only_a_newer_download_replaces_the_shipped_data() {
        assert!(is_newer("2026.12.07.2", "2026.12.07.1"));
        assert!(is_newer("2026.12.10.1", "2026.12.9.4"));
        assert!(!is_newer("2026.12.07.1", "2026.12.07.1\n"));
        assert!(!is_newer("2026.11.30.9", "2026.12.07.1"));
        assert!(!is_newer("test", "2026.12.07.1"));
        assert!(is_newer("2026.12.07.1", ""));
        let shipped = include_str!("../../../../definitions/catalogue/VERSION");
        assert!(is_newer(shipped, "0"), "{shipped:?} is not a dotted version");
    }

    #[test]
    fn download_urls_are_https_or_loopback() {
        assert_eq!(
            parse_url("https://example.com/v1").unwrap().as_str(),
            "https://example.com/v1/"
        );
        assert!(parse_url("http://127.0.0.1:8000/v1/").is_ok());
        assert!(parse_url("http://example.com/v1/").is_err());
        assert!(parse_url("https://user@example.com/v1/").is_err());
    }

    #[tokio::test]
    async fn fetch_verifies_files_and_reuses_etag() {
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!("http://{}/v1/", server.local_addr().unwrap())).unwrap();
        let body = br#"{"version":1,"effect":[]}"#;
        let manifest = serde_json::json!({
            "format": 1, "data_version": "test",
            "files": {"effects/generic.json": {"sha256": sha256_hex(body), "bytes": body.len()}},
        })
        .to_string();
        let server = tokio::spawn(async move {
            let invalid = vec![b'x'; body.len()];
            let replies: [(_, _, _, &[u8]); 5] = [
                ("index.json", "200 OK", "ETag: \"test\"\r\n", manifest.as_bytes()),
                ("effects/generic.json", "200 OK", "", body.as_slice()),
                ("index.json", "304 Not Modified", "", &[]),
                ("index.json", "200 OK", "", manifest.as_bytes()),
                ("effects/generic.json", "200 OK", "", &invalid),
            ];
            for (i, (path, status, extra, content)) in replies.into_iter().enumerate() {
                let (mut stream, _) = server.accept().await.unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    request.push(stream.read_u8().await.unwrap());
                }
                let request = String::from_utf8(request).unwrap().to_ascii_lowercase();
                assert!(request.starts_with(&format!("get /v1/{path} ")));
                if i == 2 {
                    assert!(request.contains("if-none-match: \"test\""));
                }
                let headers = format!(
                    "HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n",
                    content.len(),
                );
                stream.write_all(headers.as_bytes()).await.unwrap();
                stream.write_all(content).await.unwrap();
            }
        });
        let client = Client::builder().timeout(Duration::from_secs(3)).build().unwrap();
        let snapshot = fetch_snapshot(&client, &url, None).await.unwrap().unwrap();
        let encoded = toml::to_string_pretty(&snapshot).unwrap();
        let cached: Snapshot = toml::from_str(&encoded).unwrap();
        assert_eq!(cached.files["effects/generic.json"]["version"].as_integer(), Some(1));
        assert!(fetch_snapshot(&client, &url, Some(&cached)).await.unwrap().is_none());
        assert!(
            fetch_snapshot(&client, &url, None)
                .await
                .unwrap_err()
                .contains("checksum")
        );
        server.await.unwrap();
    }
}
