use crate::mcp::sandbox::{MAX_MANIFEST_BYTES, SafeProjectRoot};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;
use tokio::sync::RwLock;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AppManifestInput {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub required: bool,
    #[serde(default)]
    pub rules: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AppManifestRoute {
    pub method: String,
    pub path: String,
    #[serde(default)]
    pub name: String,
    pub controller: String,
    pub handler: String,
    #[serde(default)]
    pub auth: String,
    #[serde(default)]
    pub middleware: Vec<String>,
    #[serde(default)]
    pub request_type: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AppManifestRequest {
    pub type_name: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub fields: Vec<AppManifestInput>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AppManifestSlot {
    pub id: String,
    pub kind: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub example: String,
    #[serde(default)]
    pub inputs: Vec<AppManifestInput>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AppManifest {
    pub kind: String,
    pub schema_version: u32,
    pub pakem_version: String,
    #[serde(default)]
    pub routes: Vec<AppManifestRoute>,
    #[serde(default)]
    pub requests: Vec<AppManifestRequest>,
    #[serde(default)]
    pub slots: Vec<AppManifestSlot>,
}

#[derive(Debug, Clone)]
struct CachedManifest {
    canonical_path: PathBuf,
    file_len: u64,
    modified_time: Option<SystemTime>,
    manifest: Arc<AppManifest>,
}

pub struct ManifestCache {
    inner: RwLock<Option<CachedManifest>>,
}

impl Default for ManifestCache {
    fn default() -> Self {
        Self::new()
    }
}

impl ManifestCache {
    pub fn new() -> Self {
        Self {
            inner: RwLock::new(None),
        }
    }

    pub async fn get_or_load(
        &self,
        root: &SafeProjectRoot,
        rel_manifest: &str,
    ) -> Result<Arc<AppManifest>, String> {
        let canonical = root.resolve_rel(rel_manifest, MAX_MANIFEST_BYTES).map_err(|e| {
            format!(
                "{e}. Pastikan manifest sudah diekspor dari binary aplikasi Anda via `canting manifest` (atau `cargo run --features manifest -- --manifest`)."
            )
        })?;
        let meta = fs::metadata(&canonical)
            .map_err(|e| format!("Gagal membaca metadata manifest '{}': {e}", rel_manifest))?;
        let file_len = meta.len();
        let modified_time = meta.modified().ok();

        // Cek cache dengan read lock lalu langsung lepas sebelum operasi I/O atau formatting!
        {
            let guard = self.inner.read().await;
            if let Some(ref cached) = *guard {
                if cached.canonical_path == canonical
                    && cached.file_len == file_len
                    && cached.modified_time == modified_time
                {
                    return Ok(cached.manifest.clone());
                }
            }
        }

        let raw = tokio::task::spawn_blocking({
            let path = canonical.clone();
            move || fs::read_to_string(&path)
        })
        .await
        .map_err(|e| format!("Task pembacaan manifest gagal: {e}"))?
        .map_err(|e| format!("Gagal membaca manifest '{}': {e}", rel_manifest))?;

        let parsed = parse_and_validate_manifest(&raw)?;
        let arc = Arc::new(parsed);

        {
            let mut guard = self.inner.write().await;
            *guard = Some(CachedManifest {
                canonical_path: canonical,
                file_len,
                modified_time,
                manifest: arc.clone(),
            });
        }

        Ok(arc)
    }
}

pub fn parse_and_validate_manifest(raw: &str) -> Result<AppManifest, String> {
    let val: serde_json::Value = serde_json::from_str(raw)
        .map_err(|e| format!("Manifest JSON tidak valid: {e}"))?;

    let kind = val.get("kind").and_then(|v| v.as_str()).unwrap_or("");
    if kind != "pakem-app-manifest" {
        return Err(format!(
            "Header manifest tidak valid: mengharapkan kind=\"pakem-app-manifest\", mendapat {:?}",
            kind
        ));
    }

    let schema_version = val
        .get("schema_version")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    if schema_version != 1 {
        return Err(format!(
            "Versi skema manifest tidak didukung: mengharapkan schema_version=1, mendapat {schema_version}"
        ));
    }

    serde_json::from_value(val).map_err(|e| format!("Gagal mem-parse struktur AppManifest: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn rejects_wrong_or_missing_manifest_kind() {
        let missing = r#"{"schema_version":1,"pakem_version":"1.11.0"}"#;
        assert!(parse_and_validate_manifest(missing).is_err());

        let wrong = r#"{"kind":"pakem-asset-manifest","schema_version":1,"pakem_version":"1.11.0"}"#;
        assert!(parse_and_validate_manifest(wrong).is_err());

        let ok = r#"{"kind":"pakem-app-manifest","schema_version":1,"pakem_version":"1.11.0","routes":[],"requests":[],"slots":[]}"#;
        assert!(parse_and_validate_manifest(ok).is_ok());
    }

    #[tokio::test]
    async fn arc_manifest_cache_reloads_on_change() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("pakem_mcp_cache_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        let mpath = dir.join("pakem-manifest.json");
        fs::write(
            &mpath,
            r#"{"kind":"pakem-app-manifest","schema_version":1,"pakem_version":"1.11.0","routes":[],"requests":[],"slots":[]}"#,
        )
        .unwrap();

        let root = SafeProjectRoot::new(&dir).unwrap();
        let cache = ManifestCache::new();
        let first = cache.get_or_load(&root, "pakem-manifest.json").await.unwrap();
        assert_eq!(first.pakem_version, "1.11.0");

        fs::write(
            &mpath,
            r#"{"kind":"pakem-app-manifest","schema_version":1,"pakem_version":"1.11.1-dev","routes":[],"requests":[],"slots":[]}"#,
        )
        .unwrap();
        let second = cache.get_or_load(&root, "pakem-manifest.json").await.unwrap();
        assert_eq!(second.pakem_version, "1.11.1-dev");

        let _ = fs::remove_dir_all(&dir);
    }
}
