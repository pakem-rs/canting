//! Pure-Rust hash-busted asset builder (`canting assets build`) menghasilkan
//! `pakem-assets.json` (`kind: "pakem-asset-manifest"`).

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256, Sha384};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const ASSET_MANIFEST_KIND: &str = "pakem-asset-manifest";
pub const ASSET_MANIFEST_SCHEMA_VERSION: u32 = 1;
const MAX_FILES: usize = 4096;
const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetEntry {
    pub file: String,
    pub integrity: String,
    pub bytes: u64,
    pub content_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetManifest {
    pub kind: String,
    pub schema_version: u32,
    pub public_prefix: String,
    pub entries: BTreeMap<String, AssetEntry>,
}

pub struct AssetBuildOptions {
    pub input_dir: PathBuf,
    pub output_dir: PathBuf,
    pub manifest_name: String,
    pub public_prefix: String,
    pub clean: bool,
}

pub struct AssetBuildSummary {
    pub count: usize,
    pub total_bytes: u64,
    pub manifest_path: PathBuf,
}

fn content_type_for(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ico" => "image/x-icon",
        _ => "application/octet-stream",
    }
}

fn should_skip(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return true;
    };
    if name.starts_with('.') || name == "node_modules" {
        return true;
    }
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        let lower = ext.to_ascii_lowercase();
        if matches!(lower.as_str(), "rs" | "toml" | "map") {
            return true;
        }
    }
    false
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("Gagal membaca direktori '{}': {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Gagal membaca entri direktori: {e}"))?;
        let path = entry.path();
        if should_skip(&path) {
            continue;
        }
        let canon = fs::canonicalize(&path)
            .map_err(|e| format!("Gagal canonicalize '{}': {e}", path.display()))?;
        if !canon.starts_with(root) {
            return Err(format!(
                "Path '{}' keluar dari root aset '{}' (symlink ditolak)",
                path.display(),
                root.display()
            ));
        }
        let meta = fs::metadata(&canon)
            .map_err(|e| format!("Gagal membaca metadata '{}': {e}", canon.display()))?;
        if meta.is_dir() {
            collect_files(root, &canon, out)?;
        } else if meta.is_file() {
            if meta.len() > MAX_FILE_BYTES {
                return Err(format!(
                    "File '{}' melebihi batas {} MiB",
                    path.display(),
                    MAX_FILE_BYTES / (1024 * 1024)
                ));
            }
            out.push(canon);
            if out.len() > MAX_FILES {
                return Err(format!("Jumlah aset melebihi batas {MAX_FILES} file"));
            }
        }
    }
    Ok(())
}

fn hex_lower_12(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(12);
    for b in bytes.iter().take(6) {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn atomic_write(path: &Path, content: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("Path manifest '{}' tidak punya parent", path.display()))?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("Gagal membuat direktori '{}': {e}", parent.display()))?;
    let tmp = path.with_extension("json.tmp");
    let mut f = File::create(&tmp)
        .map_err(|e| format!("Gagal membuat temp manifest '{}': {e}", tmp.display()))?;
    f.write_all(content.as_bytes())
        .map_err(|e| format!("Gagal menulis temp manifest: {e}"))?;
    f.sync_all()
        .map_err(|e| format!("Gagal sync temp manifest: {e}"))?;
    drop(f);
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Gagal rename manifest ke '{}': {e}", path.display())
    })
}

pub fn build_assets(opts: &AssetBuildOptions) -> Result<AssetBuildSummary, String> {
    let canon_in = fs::canonicalize(&opts.input_dir).map_err(|e| {
        format!(
            "Direktori input aset '{}' tidak ditemukan: {e}",
            opts.input_dir.display()
        )
    })?;
    let out_assets_dir = opts.output_dir.join("assets");
    fs::create_dir_all(&out_assets_dir).map_err(|e| {
        format!(
            "Gagal membuat direktori output '{}': {e}",
            out_assets_dir.display()
        )
    })?;

    let mut files = Vec::new();
    collect_files(&canon_in, &canon_in, &mut files)?;
    files.sort();

    let mut entries = BTreeMap::new();
    let mut active_files = HashSet::new();
    let mut total_bytes = 0u64;

    for full_path in files {
        let rel = full_path
            .strip_prefix(&canon_in)
            .map_err(|_| "Gagal menghitung path relatif aset".to_string())?;
        let key = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        let data = fs::read(&full_path)
            .map_err(|e| format!("Gagal membaca '{}': {e}", full_path.display()))?;
        let bytes = data.len() as u64;
        total_bytes += bytes;

        let sha256_digest = Sha256::digest(&data);
        let hash12 = hex_lower_12(&sha256_digest);
        let sha384_digest = Sha384::digest(&data);
        let integrity = format!("sha384-{}", STANDARD.encode(sha384_digest));

        let stem = full_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("asset");
        let ext = full_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        let hashed_name = if ext.is_empty() {
            format!("{stem}.{hash12}")
        } else {
            format!("{stem}.{hash12}.{ext}")
        };
        let out_file = out_assets_dir.join(&hashed_name);
        fs::write(&out_file, &data)
            .map_err(|e| format!("Gagal menulis '{}': {e}", out_file.display()))?;
        active_files.insert(hashed_name.clone());

        entries.insert(
            key,
            AssetEntry {
                file: format!("assets/{hashed_name}"),
                integrity,
                bytes,
                content_type: content_type_for(ext).to_string(),
            },
        );
    }

    if opts.clean && out_assets_dir.is_dir() {
        if let Ok(rd) = fs::read_dir(&out_assets_dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_file() {
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        if !active_files.contains(name) {
                            let _ = fs::remove_file(p);
                        }
                    }
                }
            }
        }
    }

    let manifest = AssetManifest {
        kind: ASSET_MANIFEST_KIND.to_string(),
        schema_version: ASSET_MANIFEST_SCHEMA_VERSION,
        public_prefix: opts.public_prefix.clone(),
        entries,
    };
    let manifest_path = opts.output_dir.join(&opts.manifest_name);
    let json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("Gagal serialisasi manifest aset: {e}"))?;
    atomic_write(&manifest_path, &json)?;

    Ok(AssetBuildSummary {
        count: manifest.entries.len(),
        total_bytes,
        manifest_path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assets_build_hashes_skips_dotfiles_and_cleans_stale() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("canting_assets_test_{nanos}"));
        let in_dir = dir.join("in");
        let out_dir = dir.join("out");
        fs::create_dir_all(in_dir.join("css")).unwrap();
        fs::create_dir_all(in_dir.join("js")).unwrap();
        fs::create_dir_all(out_dir.join("assets")).unwrap();
        fs::write(in_dir.join(".env"), "SECRET=123").unwrap();
        fs::write(in_dir.join("css/app.css"), "body{color:red}").unwrap();
        fs::write(in_dir.join("js/app.js"), "console.log(1)").unwrap();
        fs::write(out_dir.join("assets/stale.000000000000.css"), "old").unwrap();

        let summary = build_assets(&AssetBuildOptions {
            input_dir: in_dir,
            output_dir: out_dir.clone(),
            manifest_name: "pakem-assets.json".to_string(),
            public_prefix: "/build".to_string(),
            clean: true,
        })
        .unwrap();

        assert_eq!(summary.count, 2);
        assert!(!out_dir.join("assets/stale.000000000000.css").exists());
        let raw = fs::read_to_string(out_dir.join("pakem-assets.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(v["kind"], "pakem-asset-manifest");
        assert!(v["entries"]["css/app.css"]["integrity"].as_str().unwrap().starts_with("sha384-"));
        assert!(v["entries"].get(".env").is_none());

        let _ = fs::remove_dir_all(&dir);
    }
}
