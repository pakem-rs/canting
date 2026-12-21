use serde::Serialize;
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const MAX_REQUEST_LINE_BYTES: usize = 256 * 1024;
pub const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;
pub const DEFAULT_MAX_OUTPUT_BYTES: usize = 32 * 1024;
pub const MIN_OUTPUT_BYTES: usize = 4 * 1024;
pub const MAX_OUTPUT_BYTES: usize = 128 * 1024;

pub const DEFAULT_PAGE_LIMIT: usize = 25;
pub const MAX_PAGE_LIMIT: usize = 100;

pub fn clamp_max_output_bytes(requested: usize) -> usize {
    requested.clamp(MIN_OUTPUT_BYTES, MAX_OUTPUT_BYTES)
}

/// Penjaga sandbox path read-only untuk `canting mcp`.
#[derive(Debug, Clone)]
pub struct SafeProjectRoot {
    canonical_root: PathBuf,
}

impl SafeProjectRoot {
    pub fn new(root: impl AsRef<Path>) -> Result<Self, String> {
        let canonical_root = fs::canonicalize(root.as_ref()).map_err(|e| {
            format!(
                "Root proyek '{}' tidak dapat diakses: {}",
                root.as_ref().display(),
                e
            )
        })?;
        if !canonical_root.is_dir() {
            return Err(format!(
                "Root proyek '{}' bukan direktori",
                canonical_root.display()
            ));
        }
        Ok(Self { canonical_root })
    }

    pub fn root(&self) -> &Path {
        &self.canonical_root
    }

    /// Resolusi path relatif secara aman di dalam `canonical_root` sambil menerapkan denylist keras.
    pub fn resolve_rel(&self, raw: &str, max_bytes: u64) -> Result<PathBuf, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.contains('\0') {
            return Err("Path kosong atau mengandung null byte".to_string());
        }
        if trimmed.starts_with('/') || trimmed.starts_with('\\') {
            return Err(format!("Path absolut '{}' ditolak", trimmed));
        }

        let rel = Path::new(trimmed);
        for comp in rel.components() {
            match comp {
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(format!("Path '{}' keluar dari root proyek", trimmed));
                }
                Component::CurDir | Component::Normal(_) => {}
            }
        }

        if is_denylisted(rel) {
            return Err(format!(
                "Akses ke '{}' ditolak oleh kebijakan keamanan MCP (denylist)",
                trimmed
            ));
        }

        let joined = self.canonical_root.join(rel);
        let canonical = fs::canonicalize(&joined)
            .map_err(|e| format!("Path '{}' tidak ditemukan: {}", trimmed, e))?;
        if !canonical.starts_with(&self.canonical_root) {
            return Err(format!(
                "Symlink atau path '{}' keluar dari root proyek",
                trimmed
            ));
        }

        if let Ok(rel_canon) = canonical.strip_prefix(&self.canonical_root) {
            if is_denylisted(rel_canon) {
                return Err(format!(
                    "Akses ke '{}' ditolak oleh kebijakan keamanan MCP (denylist)",
                    trimmed
                ));
            }
        }

        let meta = fs::metadata(&canonical)
            .map_err(|e| format!("Gagal membaca metadata '{}': {}", trimmed, e))?;
        if meta.len() > max_bytes {
            return Err(format!(
                "Ukuran file '{}' ({} bytes) melebihi batas {} bytes",
                trimmed,
                meta.len(),
                max_bytes
            ));
        }

        Ok(canonical)
    }
}

pub fn is_denylisted(rel: &Path) -> bool {
    let norm = rel.to_string_lossy().replace('\\', "/");
    let lower = norm.to_ascii_lowercase();

    for seg in lower.split('/') {
        if seg == "target" || seg == ".git" {
            return true;
        }
    }

    let file_name = rel
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if file_name == ".env"
        || (file_name.starts_with(".env.") && file_name != ".env.example")
    {
        return true;
    }

    if file_name.starts_with("id_rsa")
        || file_name.starts_with("id_ed25519")
        || file_name.starts_with("secrets.")
    {
        return true;
    }

    for ext in [".pem", ".key", ".p12", ".pfx", ".db", ".sqlite"] {
        if file_name.ends_with(ext) {
            return true;
        }
    }

    if file_name.contains(".db-") || file_name.contains(".sqlite-") {
        return true;
    }

    false
}

#[derive(Debug, Clone, Serialize)]
pub struct PageMeta {
    pub total_items: usize,
    pub returned_items: usize,
    pub offset: usize,
    pub truncated: bool,
    pub next_offset: Option<usize>,
}

pub fn paginate_slice<T: Clone>(items: &[T], offset: Option<usize>, limit: Option<usize>) -> (Vec<T>, PageMeta) {
    let total_items = items.len();
    let off = offset.unwrap_or(0).min(total_items);
    let lim = limit.unwrap_or(DEFAULT_PAGE_LIMIT).clamp(1, MAX_PAGE_LIMIT);
    let end = off.saturating_add(lim).min(total_items);
    let page = items[off..end].to_vec();
    let returned_items = page.len();
    let truncated = end < total_items;
    let next_offset = if truncated { Some(end) } else { None };
    (
        page,
        PageMeta {
            total_items,
            returned_items,
            offset: off,
            truncated,
            next_offset,
        },
    )
}

pub fn truncate_payload(mut s: String, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s;
    }
    let marker = "\n... [truncated due to max_output_bytes]";
    let budget = max_bytes.saturating_sub(marker.len());
    let mut end = budget.min(s.len());
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s.truncate(end);
    s.push_str(marker);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("pakem_mcp_sandbox_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn denylist_blocks_secrets_keys_dbs_and_allows_env_example() {
        let dir = make_temp_dir("deny");
        for rel in [
            ".env",
            ".env.local",
            ".env.example",
            "certs/server.key",
            "certs/ca.pem",
            "keys/id_ed25519",
            "data/app.sqlite",
            "data/app.db-wal",
            "target/debug/app",
            ".git/HEAD",
        ] {
            let p = dir.join(rel);
            if let Some(par) = p.parent() {
                fs::create_dir_all(par).unwrap();
            }
            fs::write(&p, "x").unwrap();
        }

        let guard = SafeProjectRoot::new(&dir).unwrap();
        assert!(guard.resolve_rel(".env.example", 1024).is_ok());

        for blocked in [
            ".env",
            ".env.local",
            "certs/server.key",
            "certs/ca.pem",
            "keys/id_ed25519",
            "data/app.sqlite",
            "data/app.db-wal",
            "target/debug/app",
            ".git/HEAD",
            "../outside.txt",
            "/etc/passwd",
            "a\0b",
        ] {
            assert!(
                guard.resolve_rel(blocked, 1024).is_err(),
                "expected {blocked} to be rejected"
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn symlink_escape_is_rejected() {
        let dir = make_temp_dir("sym_in");
        let out = make_temp_dir("sym_out");
        fs::write(out.join("secret.json"), "{}").unwrap();
        let link = dir.join("escape.json");
        let created = {
            #[cfg(windows)]
            {
                std::os::windows::fs::symlink_file(out.join("secret.json"), &link).is_ok()
            }
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(out.join("secret.json"), &link).is_ok()
            }
        };
        if created {
            let guard = SafeProjectRoot::new(&dir).unwrap();
            assert!(guard.resolve_rel("escape.json", 1024).is_err());
        }
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&out);
    }
}
