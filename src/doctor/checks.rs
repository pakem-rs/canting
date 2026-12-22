use crate::doctor::canonical_subpath_within;
use pakem::prelude::{Diagnostic, DiagnosticBag, FileId, SourceSpan, SourceTable, analyze_dir};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

const MAX_SCAN_FILES: usize = 4096;
const MAX_SCAN_BYTES: u64 = 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;

fn intern_span(table: &mut SourceTable, rel: &str, line: u32, col: u32) -> Option<SourceSpan> {
    let fid: FileId = table.intern(Arc::<str>::from(rel)).ok()?;
    Some(SourceSpan::new(
        fid,
        line,
        col,
        pakem::prelude::ByteSpan::new(0, 0),
    ))
}

pub fn check_cargo(root: &Path, table: &mut SourceTable, bag: &mut DiagnosticBag) {
    let cargo_path = match canonical_subpath_within(root, Path::new("Cargo.toml"), MAX_SCAN_BYTES) {
        Ok(p) => p,
        Err(_) => {
            bag.push(
                Diagnostic::error("DOC-E001", "Cargo.toml tidak ditemukan di root proyek")
                    .with_context("cargo")
                    .with_hint("Jalankan `canting doctor` dari root proyek Pakem"),
            );
            return;
        }
    };

    let Ok(raw) = fs::read_to_string(&cargo_path) else {
        bag.push(
            Diagnostic::error("DOC-E001", "Gagal membaca Cargo.toml")
                .with_context("cargo"),
        );
        return;
    };

    let parsed: toml::Value = match raw.parse() {
        Ok(v) => v,
        Err(e) => {
            let mut d = Diagnostic::error("DOC-E001", format!("Cargo.toml tidak valid: {e}"))
                .with_context("cargo");
            if let Some(sp) = intern_span(table, "Cargo.toml", 1, 1) {
                d = d.with_span(sp);
            }
            bag.push(d);
            return;
        }
    };

    let sp = intern_span(table, "Cargo.toml", 1, 1);
    if raw.contains("any-fallback") {
        let mut d = Diagnostic::warning(
            "DOC-W001",
            "Feature legacy `any-fallback` masih aktif pada konfigurasi Cargo",
        )
        .with_context("cargo")
        .with_hint("Gunakan pool native sesuai DatabaseKind (`sqlite`, `postgres`, `mysql`, `mssql`)");
        if let Some(s) = sp {
            d = d.with_span(s);
        }
        bag.push(d);
    }

    if let Some(deps) = parsed.get("dependencies").and_then(|v| v.as_table()) {
        if let Some(pakem_dep) = deps.get("pakem") {
            if let Some(tbl) = pakem_dep.as_table() {
                let default_features = tbl
                    .get("default-features")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                if default_features {
                    let mut d = Diagnostic::warning(
                        "DOC-W001",
                        "Dependensi `pakem` belum menyetel `default-features = false` (berisiko membengkakkan target/)",
                    )
                    .with_context("cargo")
                    .with_hint("Gunakan `default-features = false` dan pilih feature yang dibutuhkan saja");
                    if let Some(s) = sp {
                        d = d.with_span(s);
                    }
                    bag.push(d);
                }
            }
        }
    }
}

pub fn check_env(root: &Path, table: &mut SourceTable, bag: &mut DiagnosticBag) {
    let has_git = root.join(".git").is_dir();
    let env_exists = root.join(".env").is_file();

    if has_git && env_exists {
        let gitignore_ok = fs::read_to_string(root.join(".gitignore"))
            .map(|c| c.lines().any(|l| l.trim() == ".env" || l.trim() == "*.env"))
            .unwrap_or(false);
        if !gitignore_ok {
            let mut d = Diagnostic::error(
                "DOC-E002",
                "`.env` ada di proyek git tetapi belum terdaftar di `.gitignore`",
            )
            .with_context("env")
            .with_hint("Tambahkan `.env` ke `.gitignore` agar kredensial tidak ikut ter-commit");
            if let Some(sp) = intern_span(table, ".gitignore", 1, 1) {
                d = d.with_span(sp);
            }
            bag.push(d);
        }
    }

    let example_keys = parse_env_keys(&root.join(".env.example"));
    let env_entries = parse_env_entries(&root.join(".env"));

    if !example_keys.is_empty() && !env_entries.is_empty() {
        let present: BTreeSet<&str> = env_entries.iter().map(|(k, _, _)| k.as_str()).collect();
        let missing: Vec<&String> = example_keys
            .iter()
            .filter(|k| !present.contains(k.as_str()))
            .collect();
        if !missing.is_empty() {
            let preview: Vec<&str> = missing.iter().take(5).map(|s| s.as_str()).collect();
            let mut d = Diagnostic::warning(
                "DOC-W002",
                format!(
                    "Ada {} kunci di `.env.example` yang belum tersedia di `.env`: {}",
                    missing.len(),
                    preview.join(", ")
                ),
            )
            .with_context("env")
            .with_hint("Jalankan `canting env:sync` atau lengkapi kunci yang kurang");
            if let Some(sp) = intern_span(table, ".env", 1, 1) {
                d = d.with_span(sp);
            }
            bag.push(d);
        }
    }

    for (key, status, line) in env_entries {
        if matches!(key.as_str(), "APP_KEY" | "JWT_SECRET" | "SESSION_SECRET")
            && status != "<set>"
        {
            let mut d = Diagnostic::warning(
                "DOC-W002",
                format!("Secret `{key}` berstatus {status} (lemah atau kosong)"),
            )
            .with_context("env")
            .with_hint("Generate secret acak >= 32 karakter (mis. `canting key:generate`)");
            if let Some(sp) = intern_span(table, ".env", line, 1) {
                d = d.with_span(sp);
            }
            bag.push(d);
        }
    }
}

fn parse_env_keys(path: &Path) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    let Ok(raw) = fs::read_to_string(path) else {
        return keys;
    };
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, _)) = trimmed.split_once('=') {
            let clean = k.trim();
            if !clean.is_empty() {
                keys.insert(clean.to_string());
            }
        }
    }
    keys
}

fn parse_env_entries(path: &Path) -> Vec<(String, &'static str, u32)> {
    let mut entries = Vec::new();
    let Ok(raw) = fs::read_to_string(path) else {
        return entries;
    };
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim().to_string();
            let val = v.trim().trim_matches('"').trim_matches('\'');
            let status = if val.is_empty() {
                "<empty>"
            } else if matches!(
                val.to_ascii_lowercase().as_str(),
                "changeme" | "secret" | "your-secret-key" | "password"
            ) || val.len() < 16
            {
                "<placeholder>"
            } else {
                "<set>"
            };
            entries.push((key, status, (idx + 1) as u32));
        }
    }
    entries
}

pub fn check_blade(root: &Path, table: &mut SourceTable, bag: &mut DiagnosticBag) {
    let views_rel = if root.join("resources/views").is_dir() {
        Path::new("resources/views")
    } else if root.join("views").is_dir() {
        Path::new("views")
    } else {
        return;
    };

    let Ok(views_canon) = canonical_subpath_within(root, views_rel, u64::MAX) else {
        return;
    };
    let res = analyze_dir(&views_canon);
    for d in res.diagnostics.items {
        let mut forwarded = d.clone();
        if let Some(sp) = d.span {
            if let Some(rel_file) = res.table.get(sp.file_id) {
                let full_rel = format!(
                    "{}/{}",
                    views_rel.to_string_lossy().replace('\\', "/"),
                    rel_file
                );
                if let Ok(new_fid) = table.intern(Arc::<str>::from(full_rel)) {
                    forwarded.span = Some(SourceSpan::new(new_fid, sp.line, sp.col, sp.bytes));
                }
            }
        }
        bag.push(forwarded);
    }
}

pub fn check_manifest(
    root: &Path,
    manifest_rel: &str,
    table: &mut SourceTable,
    bag: &mut DiagnosticBag,
) {
    let rel = Path::new(manifest_rel);
    if rel.is_absolute()
        || rel.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
    {
        bag.push(
            Diagnostic::error(
                "DOC-E004",
                format!("Path manifest '{}' keluar dari root proyek", manifest_rel),
            )
            .with_context("manifest"),
        );
        return;
    }

    let candidate = root.join(rel);
    if !candidate.exists() {
        bag.push(
            Diagnostic::warning(
                "DOC-W004",
                format!("File manifest '{}' belum ditemukan", manifest_rel),
            )
            .with_context("manifest")
            .with_hint(
                "Ekspor dari binary aplikasi Anda via `canting manifest` (atau `cargo run --features manifest -- --manifest`)",
            ),
        );
        return;
    }

    let canon = match canonical_subpath_within(root, rel, MAX_MANIFEST_BYTES) {
        Ok(p) => p,
        Err(err) => {
            bag.push(Diagnostic::error("DOC-E004", err).with_context("manifest"));
            return;
        }
    };

    let Ok(raw) = fs::read_to_string(&canon) else {
        bag.push(
            Diagnostic::error("DOC-E004", format!("Gagal membaca '{}'", manifest_rel))
                .with_context("manifest"),
        );
        return;
    };

    let json: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => {
            let mut d = Diagnostic::error("DOC-E004", format!("Manifest JSON tidak valid: {e}"))
                .with_context("manifest");
            if let Some(sp) = intern_span(table, manifest_rel, 1, 1) {
                d = d.with_span(sp);
            }
            bag.push(d);
            return;
        }
    };

    let kind = json.get("kind").and_then(|v| v.as_str()).unwrap_or("");
    let schema = json.get("schema_version").and_then(|v| v.as_u64()).unwrap_or(0);
    if kind != "pakem-app-manifest" || schema != 1 {
        let mut d = Diagnostic::error(
            "DOC-E004",
            format!(
                "Kontrak manifest tidak cocok: mengharapkan kind=\"pakem-app-manifest\" & schema_version=1, mendapat kind={kind:?} & schema_version={schema}"
            ),
        )
        .with_context("manifest");
        if let Some(sp) = intern_span(table, manifest_rel, 1, 1) {
            d = d.with_span(sp);
        }
        bag.push(d);
        return;
    }

    if let Ok(manifest_meta) = fs::metadata(&canon) {
        if let Ok(manifest_mtime) = manifest_meta.modified() {
            if let Some(newer_src) = find_newer_rust_source(root, manifest_mtime) {
                let mut d = Diagnostic::warning(
                    "DOC-W004",
                    format!(
                        "Manifest '{}' lebih lama dari perubahan kode di '{}'",
                        manifest_rel, newer_src
                    ),
                )
                .with_context("manifest")
                .with_hint("Jalankan ulang `canting manifest` untuk menyegarkan manifest");
                if let Some(sp) = intern_span(table, manifest_rel, 1, 1) {
                    d = d.with_span(sp);
                }
                bag.push(d);
            }
        }
    }
}

fn find_newer_rust_source(root: &Path, manifest_mtime: SystemTime) -> Option<String> {
    let src_dir = root.join("src");
    if !src_dir.is_dir() {
        return None;
    }
    let mut files = Vec::new();
    collect_files_bounded(&src_dir, "rs", MAX_SCAN_FILES, &mut files);
    for f in files {
        if let Ok(meta) = fs::metadata(&f) {
            if let Ok(mtime) = meta.modified() {
                if mtime > manifest_mtime {
                    return f
                        .strip_prefix(root)
                        .ok()
                        .map(|p| p.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
    None
}

pub fn check_i18n(root: &Path, table: &mut SourceTable, bag: &mut DiagnosticBag) {
    let id_path = root.join("lang/id.toml");
    if !id_path.is_file() {
        return;
    }
    let Ok(id_raw) = fs::read_to_string(&id_path) else {
        return;
    };
    let Ok(id_toml) = id_raw.parse::<toml::Value>() else {
        return;
    };
    let mut id_keys = BTreeSet::new();
    flatten_toml_keys("", &id_toml, &mut id_keys);

    let jv_path = root.join("lang/jv.toml");
    if !jv_path.is_file() {
        return;
    }
    let Ok(jv_raw) = fs::read_to_string(&jv_path) else {
        return;
    };
    let Ok(jv_toml) = jv_raw.parse::<toml::Value>() else {
        return;
    };
    let mut jv_keys = BTreeSet::new();
    flatten_toml_keys("", &jv_toml, &mut jv_keys);

    let missing: Vec<&String> = id_keys.difference(&jv_keys).collect();
    if !missing.is_empty() {
        let preview: Vec<&str> = missing.iter().take(5).map(|s| s.as_str()).collect();
        let mut d = Diagnostic::warning(
            "DOC-W005",
            format!(
                "Ada {} kunci i18n di `lang/id.toml` yang belum ada di `lang/jv.toml`: {}",
                missing.len(),
                preview.join(", ")
            ),
        )
        .with_context("i18n")
        .with_hint(
            "Tambahkan padanan bahasa Jawa (ngoko/krama) yang ditinjau penutur asli (jangan terjemahan mesin)",
        );
        if let Some(sp) = intern_span(table, "lang/jv.toml", 1, 1) {
            d = d.with_span(sp);
        }
        bag.push(d);
    }
}

fn flatten_toml_keys(prefix: &str, val: &toml::Value, out: &mut BTreeSet<String>) {
    if let Some(tbl) = val.as_table() {
        for (k, v) in tbl {
            let full = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{prefix}.{k}")
            };
            if v.is_table() {
                flatten_toml_keys(&full, v, out);
            } else {
                out.insert(full);
            }
        }
    }
}

pub fn check_safety(root: &Path, table: &mut SourceTable, bag: &mut DiagnosticBag) {
    let src_dir = root.join("src");
    if !src_dir.is_dir() {
        return;
    }
    let mut files = Vec::new();
    collect_files_bounded(&src_dir, "rs", MAX_SCAN_FILES, &mut files);

    let mut trust_raw_count = 0usize;
    for path in files {
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if meta.len() > MAX_SCAN_BYTES {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let is_handler_layer = rel.contains("controllers/") || rel.contains("services/");

        for (idx, line) in content.lines().enumerate() {
            let lnum = (idx + 1) as u32;
            if line.contains("sqlx::Any") || line.contains("AnyPool") {
                let mut d = Diagnostic::warning(
                    "DOC-W006",
                    "Penggunaan `sqlx::Any` / `AnyPool` terdeteksi",
                )
                .with_context("safety")
                .with_hint("Gunakan pool native `DatabasePool` agar tipe kolom & BLOB aman");
                if let Some(sp) = intern_span(table, &rel, lnum, 1) {
                    d = d.with_span(sp);
                }
                bag.push(d);
            }
            if line.contains("trust_raw_unchecked") {
                trust_raw_count += 1;
            }
            if is_handler_layer && line.contains("ValidatedForm") {
                let mut d = Diagnostic::warning(
                    "DOC-W006",
                    "`ValidatedForm` legacy terdeteksi di controller/service",
                )
                .with_context("safety")
                .with_hint("Pertimbangkan migrasi bertahap ke `#[request]` + `#[rules]`");
                if let Some(sp) = intern_span(table, &rel, lnum, 1) {
                    d = d.with_span(sp);
                }
                bag.push(d);
            }
            if is_handler_layer && (line.contains(".unwrap()") || line.contains(".expect(")) {
                let mut d = Diagnostic::warning(
                    "DOC-W006",
                    "`.unwrap()` / `.expect()` terdeteksi di controller/service",
                )
                .with_context("safety")
                .with_hint("Gunakan operator `?` dan kembalikan `AppError` / `Reply`");
                if let Some(sp) = intern_span(table, &rel, lnum, 1) {
                    d = d.with_span(sp);
                }
                bag.push(d);
            }
        }
    }

    if trust_raw_count > 0 {
        bag.push(
            Diagnostic::warning(
                "DOC-W006",
                format!("Ditemukan {trust_raw_count} pemanggilan `trust_raw_unchecked` (audit manual disarankan)"),
            )
            .with_context("safety")
            .with_hint("Pastikan hanya dipakai untuk HTML internal teraudit, bukan input pengguna"),
        );
    }
}

pub fn check_flow(root: &Path, table: &mut SourceTable, bag: &mut DiagnosticBag) {
    let flows_dir = root.join("flows");
    if !flows_dir.is_dir() {
        return;
    }
    let mut files = Vec::new();
    collect_files_bounded(&flows_dir, "flow", MAX_SCAN_FILES, &mut files);
    for path in files {
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if meta.len() > 256 * 1024 {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let mut d = Diagnostic::warning(
                "DOC-W007",
                format!("Ukuran file flow '{}' melebihi 256 KiB", rel),
            )
            .with_context("flow");
            if let Some(sp) = intern_span(table, &rel, 1, 1) {
                d = d.with_span(sp);
            }
            bag.push(d);
        }
    }
}

fn collect_files_bounded(dir: &Path, ext: &str, max_files: usize, out: &mut Vec<PathBuf>) {
    if out.len() >= max_files {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if out.len() >= max_files {
            break;
        }
        if p.is_dir() {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if matches!(name, "target" | ".git" | "node_modules") {
                continue;
            }
            collect_files_bounded(&p, ext, max_files, out);
        } else if p.extension().and_then(|s| s.to_str()) == Some(ext) {
            out.push(p);
        }
    }
}

/// Validasi header `compat.toml` (`kind == "pakem-compat-matrix"`, `schema_version == 1`).
pub fn validate_compat_toml(raw: &str) -> Result<(), String> {
    let parsed: toml::Value =
        toml::from_str(raw).map_err(|e| format!("compat.toml tidak valid: {e}"))?;
    let kind = parsed.get("kind").and_then(|v| v.as_str()).unwrap_or("");
    if kind != "pakem-compat-matrix" {
        return Err(format!(
            "Header compat.toml tidak valid: mengharapkan kind=\"pakem-compat-matrix\", mendapat \"{kind}\""
        ));
    }
    let ver = parsed
        .get("schema_version")
        .and_then(|v| v.as_integer())
        .unwrap_or(0);
    if ver != 1 {
        return Err(format!(
            "Versi skema compat.toml tidak didukung: {ver} (didukung: 1)"
        ));
    }
    Ok(())
}

/// Deteksi kebocoran feature `testing` pada `[dependencies]` produksi atau default `[features]`.
pub fn check_testing_feature_leak(cargo_raw: &str, bag: &mut DiagnosticBag) {
    let Ok(doc) = toml::from_str::<toml::Value>(cargo_raw) else {
        return;
    };
    let leaked_in_deps = doc
        .get("dependencies")
        .and_then(|d| d.get("pakem"))
        .and_then(|p| p.get("features"))
        .and_then(|f| f.as_array())
        .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some("testing")));

    let leaked_in_default = doc
        .get("features")
        .and_then(|f| f.get("default"))
        .and_then(|d| d.as_array())
        .is_some_and(|arr| {
            arr.iter().any(|v| {
                matches!(v.as_str(), Some("testing") | Some("pakem/testing"))
            })
        });

    if leaked_in_deps || leaked_in_default {
        bag.push(
            Diagnostic::error(
                "DOC-E005",
                "Feature `testing` aktif di dependensi produksi; pindahkan ke `[dev-dependencies]`.",
            )
            .with_context("cargo"),
        );
    }
}

/// Validasi `public/build/pakem-assets.json` (`kind == "pakem-asset-manifest"`).
pub fn check_asset_manifest(root: &Path, bag: &mut DiagnosticBag) {
    let path = root.join("public").join("build").join("pakem-assets.json");
    if !path.is_file() {
        return;
    }
    let Ok(raw) = fs::read_to_string(&path) else {
        bag.push(
            Diagnostic::error("DOC-E008", "Gagal membaca public/build/pakem-assets.json")
                .with_context("assets"),
        );
        return;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        bag.push(
            Diagnostic::error("DOC-E008", "public/build/pakem-assets.json bukan JSON valid")
                .with_context("assets"),
        );
        return;
    };
    let kind = val.get("kind").and_then(|v| v.as_str()).unwrap_or("");
    if kind != "pakem-asset-manifest" {
        bag.push(
            Diagnostic::error(
                "DOC-E008",
                format!(
                    "Header pakem-assets.json tidak valid: mengharapkan kind=\"pakem-asset-manifest\", mendapat \"{kind}\""
                ),
            )
            .with_context("assets"),
        );
        return;
    }
    if let Some(entries) = val.get("entries").and_then(|v| v.as_object()) {
        for (key, entry) in entries {
            if let Some(file) = entry.get("file").and_then(|v| v.as_str()) {
                let target = root.join("public").join("build").join(file);
                if !target.is_file() {
                    bag.push(
                        Diagnostic::warning(
                            "DOC-W008",
                            format!("Aset '{key}' menunjuk ke file yang tidak ada: {file}"),
                        )
                        .with_context("assets"),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod compat_tests {
    use super::*;

    #[test]
    fn compat_header_rejects_wrong_kind() {
        assert!(validate_compat_toml("kind = \"pakem-app-manifest\"\nschema_version = 1\n").is_err());
        assert!(validate_compat_toml("kind = \"pakem-compat-matrix\"\nschema_version = 1\n").is_ok());
    }

    #[test]
    fn testing_feature_leak_emits_doc_e005_only_in_prod_deps() {
        let mut bag_bad = DiagnosticBag::new();
        let bad_toml = r#"
[package]
name = "demo"
version = "0.1.0"
[dependencies]
pakem = { version = "1.11.2", features = ["testing"] }
"#;
        check_testing_feature_leak(bad_toml, &mut bag_bad);
        assert!(bag_bad.items.iter().any(|d| d.code == "DOC-E005"));

        let mut bag_ok = DiagnosticBag::new();
        let ok_toml = r#"
[package]
name = "demo"
version = "0.1.0"
[dependencies]
pakem = { version = "1.11.2", features = ["api"] }
[dev-dependencies]
pakem = { version = "1.11.2", features = ["testing"] }
"#;
        check_testing_feature_leak(ok_toml, &mut bag_ok);
        assert!(bag_ok.items.is_empty());
    }
}
