use colored::*;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Component, Path};
use std::process::Command;

use crate::doctor::{DoctorOptions, run_doctor};

pub const EMPTY_ROUTES_NOTE: &str = "routes kosong ([]): registrasi manual via Router::new().get(...) tidak masuk ke inventory::iter::<ManifestEntry>(). Gunakan macro #[get(\"/...\")] atau atribut route Pakem agar endpoint terindeks otomatis.";

#[derive(Debug, Clone)]
pub struct ManifestOptions<'a> {
    pub out: Option<&'a str>,
    pub format: &'a str,
    pub pretty: bool,
    pub with_stability: bool,
    pub with_doctor: bool,
    pub with_changelog: bool,
    pub context: bool,
}

impl<'a> Default for ManifestOptions<'a> {
    fn default() -> Self {
        Self {
            out: None,
            format: "json",
            pretty: false,
            with_stability: false,
            with_doctor: false,
            with_changelog: false,
            context: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct StabilitySummary {
    pub msrv: &'static str,
    pub stable: Vec<&'static str>,
    pub beta: Vec<&'static str>,
    pub experimental: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DoctorContextSummary {
    pub errors: usize,
    pub warnings: usize,
    pub strict_ok: bool,
    pub checks_run: usize,
    pub check_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ChangelogEntry {
    pub heading: String,
    pub summary: String,
}

/// Matriks stabilitas modul Pakem yang dibekukan dari `framework/STABILITY.md` (P1).
pub fn frozen_stability_tiers() -> StabilitySummary {
    StabilitySummary {
        msrv: "1.85",
        stable: vec![
            "pakem::core::router",
            "pakem::core::request",
            "pakem::core::response",
            "pakem::core::http",
            "pakem::config",
            "pakem-orm (SQLite, PostgreSQL, MySQL)",
            "pakem-blade",
            "pakem::assets",
            "canting (new, manifest, doctor)",
        ],
        beta: vec![
            "pakem-orm (MSSQL / Tiberius)",
            "pakem::storage",
            "pakem::core::auth",
            "pakem::testing",
            "pakem::core::monitor",
        ],
        experimental: vec![
            "pakem::core::wasm",
            "pakem::tinker",
            "pakem-live",
            "pakem::core::queue",
            "pakem::scheduler",
            "indonesian-script",
            "any-fallback (deprecated)",
        ],
    }
}

pub fn collect_doctor_summary(
    project_root: &Path,
    manifest_rel_path: &str,
) -> Result<DoctorContextSummary, String> {
    let report = run_doctor(&DoctorOptions {
        path: project_root.to_path_buf(),
        manifest: manifest_rel_path.to_string(),
        ..Default::default()
    })
    .map_err(|e| format!("Gagal menjalankan canting doctor untuk manifest: {e}"))?;

    let mut check_ids = BTreeSet::new();
    for item in &report.diagnostics {
        check_ids.insert(item.code.clone());
    }

    Ok(DoctorContextSummary {
        errors: report.summary.errors,
        warnings: report.summary.warnings,
        strict_ok: report.summary.errors == 0 && report.summary.warnings == 0,
        checks_run: report.summary.checks_run,
        check_ids: check_ids.into_iter().collect(),
    })
}

pub fn extract_recent_changelog(project_root: &Path, max_entries: usize) -> Vec<ChangelogEntry> {
    if max_entries == 0 {
        return Vec::new();
    }
    let candidates = [
        project_root.join("CHANGELOG.md"),
        project_root.join("framework").join("CHANGELOG.md"),
    ];
    let Some(content) = candidates
        .iter()
        .find_map(|p| fs::read_to_string(p).ok())
    else {
        return Vec::new();
    };

    let mut entries = Vec::new();
    let mut current_heading: Option<String> = None;
    let mut current_lines: Vec<String> = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(heading) = trimmed.strip_prefix("## ") {
            if let Some(prev_heading) = current_heading.take() {
                entries.push(ChangelogEntry {
                    heading: prev_heading,
                    summary: current_lines.join("\n"),
                });
                if entries.len() >= max_entries {
                    return entries;
                }
                current_lines.clear();
            }
            current_heading = Some(heading.trim().to_string());
        } else if current_heading.is_some() && !trimmed.is_empty() && current_lines.len() < 8 {
            current_lines.push(trimmed.to_string());
        }
    }

    if let Some(prev_heading) = current_heading {
        if entries.len() < max_entries {
            entries.push(ChangelogEntry {
                heading: prev_heading,
                summary: current_lines.join("\n"),
            });
        }
    }

    entries
}

fn read_active_pakem_features(project_root: &Path) -> Vec<String> {
    let Ok(raw) = fs::read_to_string(project_root.join("Cargo.toml")) else {
        return Vec::new();
    };
    let Ok(doc) = raw.parse::<toml::Value>() else {
        return Vec::new();
    };
    let Some(pakem_dep) = doc
        .get("dependencies")
        .and_then(|d| d.get("pakem"))
    else {
        return Vec::new();
    };
    pakem_dep
        .get("features")
        .and_then(|f| f.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

pub fn validate_safe_rel_output(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("Path output manifest tidak valid (kosong atau null byte)".to_string());
    }
    let p = Path::new(trimmed);
    if p.is_absolute() {
        return Err(format!(
            "Path output manifest '{}' harus relatif terhadap direktori proyek",
            trimmed
        ));
    }
    for comp in p.components() {
        if matches!(
            comp,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        ) {
            return Err(format!(
                "Path output manifest '{}' tidak boleh keluar dari direktori proyek",
                trimmed
            ));
        }
    }
    Ok(trimmed.to_string())
}

#[allow(dead_code)]
pub fn run_manifest(out: Option<&str>, format: &str, pretty: bool) -> Result<(), String> {
    run_manifest_with_options(&ManifestOptions {
        out,
        format,
        pretty,
        ..Default::default()
    })
}

pub fn enrich_json_manifest(
    raw_json: &str,
    opts: &ManifestOptions<'_>,
    project_root: &Path,
    manifest_rel_path: &str,
) -> Result<(String, bool), String> {
    let mut val: Value = serde_json::from_str(raw_json)
        .map_err(|e| format!("Gagal mem-parsing output JSON manifest: {e}"))?;

    let routes_empty = val
        .get("routes")
        .and_then(|r| r.as_array())
        .is_some_and(|arr| arr.is_empty());

    let needs_enrichment =
        routes_empty || opts.with_stability || opts.with_doctor || opts.with_changelog;
    if !needs_enrichment {
        return Ok((raw_json.to_string(), false));
    }

    let obj: &mut Map<String, Value> = val
        .as_object_mut()
        .ok_or_else(|| "Root JSON manifest bukan objek".to_string())?;

    if routes_empty {
        obj.insert(
            "routes_note".to_string(),
            Value::String(EMPTY_ROUTES_NOTE.to_string()),
        );
    }
    if opts.with_stability {
        let stability = serde_json::to_value(frozen_stability_tiers())
            .map_err(|e| format!("Gagal serialisasi stability summary: {e}"))?;
        obj.insert("modules".to_string(), stability);
    }
    if opts.with_doctor {
        let doctor = collect_doctor_summary(project_root, manifest_rel_path)?;
        let doctor_val = serde_json::to_value(doctor)
            .map_err(|e| format!("Gagal serialisasi doctor summary: {e}"))?;
        obj.insert("doctor".to_string(), doctor_val);
    }
    if opts.with_changelog {
        let changes = extract_recent_changelog(project_root, 2);
        let changes_val = serde_json::to_value(changes)
            .map_err(|e| format!("Gagal serialisasi recent_changes: {e}"))?;
        obj.insert("recent_changes".to_string(), changes_val);
    }

    let serialized = if opts.pretty {
        serde_json::to_string_pretty(&val)
    } else {
        serde_json::to_string(&val)
    }
    .map_err(|e| format!("Gagal menserialisasi manifest JSON: {e}"))?;

    Ok((serialized, routes_empty))
}

fn markdown_routes_is_empty(raw_md: &str) -> bool {
    let header = "| Method | Path | Handler | Auth | Request |\n|---|---|---|---|---|";
    let Some(idx) = raw_md.find(header) else {
        return false;
    };
    let after = raw_md[idx + header.len()..].trim_start();
    after.is_empty() || after.starts_with("## ")
}

pub fn enrich_markdown_manifest(
    raw_md: &str,
    opts: &ManifestOptions<'_>,
    project_root: &Path,
    manifest_rel_path: &str,
) -> (String, bool) {
    let routes_empty = markdown_routes_is_empty(raw_md);
    let mut out = raw_md.trim_end().to_string();

    if routes_empty {
        let _ = write!(out, "\n\n> ⚠️ **Note:** {}", EMPTY_ROUTES_NOTE);
    }

    if opts.context {
        let features = read_active_pakem_features(project_root);
        let _ = write!(
            out,
            "\n\n## Context Snapshot\n- Active `pakem` features: {}",
            if features.is_empty() {
                "default (tidak ada feature eksplisit di Cargo.toml)".to_string()
            } else {
                features.join(", ")
            }
        );
    }

    if opts.with_stability {
        let s = frozen_stability_tiers();
        let _ = write!(
            out,
            "\n\n## Module Stability (MSRV {})\n- **Stable:** {}\n- **Beta:** {}\n- **Experimental:** {}",
            s.msrv,
            s.stable.join(", "),
            s.beta.join(", "),
            s.experimental.join(", ")
        );
    }

    if opts.with_doctor || opts.context {
        if let Ok(doc) = collect_doctor_summary(project_root, manifest_rel_path) {
            let ids = if doc.check_ids.is_empty() {
                "-".to_string()
            } else {
                doc.check_ids.join(", ")
            };
            let _ = write!(
                out,
                "\n\n## Doctor Summary\n- errors: {} | warnings: {} | strict_ok: {} | checks_run: {}\n- check_ids: {}",
                doc.errors, doc.warnings, doc.strict_ok, doc.checks_run, ids
            );
        }
    }

    if opts.with_changelog {
        let changes = extract_recent_changelog(project_root, 2);
        out.push_str("\n\n## Recent Changes");
        if changes.is_empty() {
            out.push_str("\n- (CHANGELOG.md tidak ditemukan)");
        } else {
            for entry in changes {
                let _ = write!(out, "\n### {}\n{}", entry.heading, entry.summary);
            }
        }
    }

    out.push('\n');
    (out, routes_empty)
}

pub fn run_manifest_with_options(opts: &ManifestOptions<'_>) -> Result<(), String> {
    if !Path::new("Cargo.toml").exists() {
        return Err(
            "Cargo.toml tidak ditemukan. Jalankan `canting manifest` dari root proyek Pakem."
                .to_string(),
        );
    }

    let fmt = opts.format.trim().to_ascii_lowercase();
    if fmt != "json" && fmt != "md" && fmt != "markdown" {
        return Err(format!(
            "Format '{}' tidak dikenal. Gunakan `json` atau `markdown`.",
            opts.format
        ));
    }
    let is_md = opts.context || fmt == "md" || fmt == "markdown";

    let default_out = if is_md {
        "pakem-manifest.md"
    } else {
        "pakem-manifest.json"
    };
    let out_path = validate_safe_rel_output(opts.out.unwrap_or(default_out))?;

    println!(
        "{} Mengekspor manifest Pakem ({}) ke {}...",
        "📦".cyan(),
        if is_md { "Markdown" } else { "JSON" },
        out_path.bright_yellow()
    );

    let mut args = vec![
        "run".to_string(),
        "--quiet".to_string(),
        "--features".to_string(),
        "pakem/manifest".to_string(),
        "--".to_string(),
        "--manifest".to_string(),
        "--out".to_string(),
        out_path.clone(),
    ];
    if is_md {
        args.push("--md".to_string());
    }
    if opts.pretty {
        args.push("--pretty".to_string());
    }

    let status = Command::new("cargo")
        .args(&args)
        .env("PAKEM_EXPORT_MANIFEST", &out_path)
        .env("PAKEM_EXPORT_FORMAT", if is_md { "md" } else { "json" })
        .env("PAKEM_EXPORT_PRETTY", if opts.pretty { "1" } else { "0" })
        .status()
        .map_err(|e| format!("Gagal menjalankan `cargo run`: {e}"))?;

    if !status.success() {
        return Err(
            "Ekspor manifest gagal. Pastikan proyek memakai `pakem` >= 1.9.1 (feature `manifest`) dan `src/main.rs` menangani flag `--manifest`."
                .to_string(),
        );
    }

    if !Path::new(&out_path).exists() {
        return Err(format!(
            "Perintah `cargo run` selesai tanpa menghasilkan '{}'. Pastikan proyek memakai `pakem` >= 1.11.2 (atau `src/main.rs` menangani `--manifest`).",
            out_path
        ));
    }

    let raw = fs::read_to_string(&out_path)
        .map_err(|e| format!("Gagal membaca '{}': {e}", out_path))?;
    let project_root = Path::new(".");

    let (final_content, routes_empty) = if is_md {
        enrich_markdown_manifest(&raw, opts, project_root, &out_path)
    } else {
        enrich_json_manifest(&raw, opts, project_root, &out_path)?
    };

    if final_content != raw {
        fs::write(&out_path, final_content)
            .map_err(|e| format!("Gagal menulis '{}': {e}", out_path))?;
    }

    if routes_empty {
        println!("{} {}", "⚠️ ".yellow(), EMPTY_ROUTES_NOTE);
    }

    println!(
        "{} Manifest berhasil ditulis ke {}",
        "✔".green().bold(),
        out_path.bright_green()
    );

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        EMPTY_ROUTES_NOTE, ManifestOptions, enrich_json_manifest, enrich_markdown_manifest,
        validate_safe_rel_output,
    };
    use serde_json::Value;
    use std::fs;

    #[test]
    fn rejects_traversal_and_absolute_paths() {
        assert!(validate_safe_rel_output("../outside.json").is_err());
        assert!(validate_safe_rel_output("/tmp/manifest.json").is_err());
        assert!(validate_safe_rel_output("a\0b.json").is_err());
        assert_eq!(
            validate_safe_rel_output("docs/pakem-manifest.json").unwrap(),
            "docs/pakem-manifest.json"
        );
    }

    #[test]
    fn default_json_preserves_schema_v1_untouched_when_routes_non_empty() {
        let raw = r#"{"kind":"pakem-app-manifest","schema_version":1,"pakem_version":"1.12.0","routes":[{"method":"GET","path":"/"}],"requests":[],"slots":[]}"#;
        let opts = ManifestOptions::default();
        let (out, empty) =
            enrich_json_manifest(raw, &opts, std::path::Path::new("."), "pakem-manifest.json")
                .unwrap();
        assert!(!empty);
        assert_eq!(out, raw);
    }

    #[test]
    fn json_adds_routes_note_and_optional_sections() {
        let dir = std::env::temp_dir().join("canting_manifest_p4_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\npakem = { version = \"1.12.0\", features = [\"sqlite\", \"blade\"] }\n",
        )
        .unwrap();
        fs::write(
            dir.join("CHANGELOG.md"),
            "# Changelog\n\n## [1.2.0]\n- Fitur A\n\n## [1.1.0]\n- Fitur B\n",
        )
        .unwrap();

        let raw = r#"{"kind":"pakem-app-manifest","schema_version":1,"pakem_version":"1.12.0","routes":[],"requests":[{"name":"LoginForm"}],"slots":[]}"#;
        let opts = ManifestOptions {
            with_stability: true,
            with_doctor: true,
            with_changelog: true,
            ..Default::default()
        };
        let (out, empty) = enrich_json_manifest(raw, &opts, &dir, "pakem-manifest.json").unwrap();
        assert!(empty);

        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["kind"], "pakem-app-manifest");
        assert_eq!(v["schema_version"], 1);
        assert_eq!(v["pakem_version"], "1.12.0");
        assert_eq!(v["routes_note"], EMPTY_ROUTES_NOTE);
        assert!(v["modules"]["stable"].is_array());
        assert!(v["doctor"]["checks_run"].as_u64().unwrap() >= 1);
        assert_eq!(v["recent_changes"].as_array().unwrap().len(), 2);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn markdown_context_renders_routes_note_and_doctor_summary() {
        let dir = std::env::temp_dir().join("canting_manifest_p4_md_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\npakem = { version = \"1.12.0\", features = [\"blade\"] }\n",
        )
        .unwrap();

        let raw_md = "# Pakem Manifest (schema v1, pakem 1.12.0)\n\n## Routes\n| Method | Path | Handler | Auth | Request |\n|---|---|---|---|---|\n\n## Requests\n";
        let opts = ManifestOptions {
            format: "markdown",
            context: true,
            with_stability: true,
            ..Default::default()
        };
        let (out, empty) = enrich_markdown_manifest(raw_md, &opts, &dir, "pakem-manifest.md");
        assert!(empty);
        assert!(out.contains(EMPTY_ROUTES_NOTE));
        assert!(out.contains("## Context Snapshot"));
        assert!(out.contains("blade"));
        assert!(out.contains("## Module Stability"));
        assert!(out.contains("## Doctor Summary"));

        let _ = fs::remove_dir_all(&dir);
    }
}
