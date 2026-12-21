pub mod checks;

use colored::*;
use pakem::prelude::{DiagnosticBag, Severity, SourceTable};
use serde::Serialize;
use std::collections::HashSet;
use std::fmt::{self, Write as _};
use std::fs;
use std::path::{Path, PathBuf};

pub const VALID_CHECKS: [&str; 7] = [
    "cargo", "env", "blade", "manifest", "i18n", "safety", "flow",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    Human,
    Compact,
    Json,
}

impl OutputFormat {
    pub fn parse(raw: &str) -> Result<Self, DoctorError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "human" => Ok(Self::Human),
            "compact" => Ok(Self::Compact),
            "json" => Ok(Self::Json),
            other => Err(DoctorError::InvalidSkip(format!(
                "Format output '{}' tidak dikenal; gunakan human, compact, atau json",
                other
            ))),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DoctorOptions {
    pub path: PathBuf,
    pub format: OutputFormat,
    pub strict: bool,
    pub skip: Vec<String>,
    pub manifest: String,
}

impl Default for DoctorOptions {
    fn default() -> Self {
        Self {
            path: PathBuf::from("."),
            format: OutputFormat::Human,
            strict: false,
            skip: Vec::new(),
            manifest: "pakem-manifest.json".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DoctorError {
    InvalidRoot(String),
    InvalidSkip(String),
    Io(String),
}

impl fmt::Display for DoctorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRoot(m) | Self::InvalidSkip(m) | Self::Io(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for DoctorError {}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DoctorSummary {
    pub errors: usize,
    pub warnings: usize,
    pub checks_run: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DoctorDiagnosticItem {
    pub severity: String,
    pub code: String,
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub context: String,
    pub message: String,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DoctorReport {
    pub kind: &'static str,
    pub schema_version: u32,
    pub project_root: String,
    pub summary: DoctorSummary,
    pub diagnostics: Vec<DoctorDiagnosticItem>,
}

/// Jalankan seluruh pemeriksaan read-only pada direktori proyek Pakem.
pub fn run_doctor(opts: &DoctorOptions) -> Result<DoctorReport, DoctorError> {
    let canonical_root = fs::canonicalize(&opts.path).map_err(|e| {
        DoctorError::InvalidRoot(format!(
            "Direktori proyek '{}' tidak dapat diakses: {}",
            opts.path.display(),
            e
        ))
    })?;
    if !canonical_root.is_dir() {
        return Err(DoctorError::InvalidRoot(format!(
            "Path '{}' bukan direktori",
            canonical_root.display()
        )));
    }

    let mut skip_set = HashSet::new();
    for raw in &opts.skip {
        let name = raw.trim().to_ascii_lowercase();
        if name.is_empty() {
            continue;
        }
        if !VALID_CHECKS.contains(&name.as_str()) {
            return Err(DoctorError::InvalidSkip(format!(
                "Nama check '{}' pada --skip tidak valid. Pilihan: {}",
                name,
                VALID_CHECKS.join(", ")
            )));
        }
        skip_set.insert(name);
    }

    let mut table = SourceTable::new();
    let mut bag = DiagnosticBag::with_max_items(256);
    let mut checks_run = 0usize;

    if !skip_set.contains("cargo") {
        checks_run += 1;
        checks::check_cargo(&canonical_root, &mut table, &mut bag);
    }
    if !skip_set.contains("env") {
        checks_run += 1;
        checks::check_env(&canonical_root, &mut table, &mut bag);
    }
    if !skip_set.contains("blade") {
        checks_run += 1;
        checks::check_blade(&canonical_root, &mut table, &mut bag);
    }
    if !skip_set.contains("manifest") {
        checks_run += 1;
        checks::check_manifest(&canonical_root, &opts.manifest, &mut table, &mut bag);
    }
    if !skip_set.contains("i18n") {
        checks_run += 1;
        checks::check_i18n(&canonical_root, &mut table, &mut bag);
    }
    if !skip_set.contains("safety") {
        checks_run += 1;
        checks::check_safety(&canonical_root, &mut table, &mut bag);
    }
    if !skip_set.contains("flow") {
        checks_run += 1;
        checks::check_flow(&canonical_root, &mut table, &mut bag);
    }

    let mut diagnostics: Vec<DoctorDiagnosticItem> = bag
        .items
        .iter()
        .map(|d| {
            let (file, line, col) = match d.span {
                Some(sp) => (
                    table.get(sp.file_id).unwrap_or("").to_string(),
                    sp.line,
                    sp.col,
                ),
                None => (String::new(), 0, 0),
            };
            let sev = match d.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
            };
            DoctorDiagnosticItem {
                severity: sev.to_string(),
                code: d.code.to_string(),
                file,
                line,
                col,
                context: d.context.as_deref().unwrap_or("").to_string(),
                message: d.message.clone(),
                hint: d.hint.unwrap_or("").to_string(),
            }
        })
        .collect();

    diagnostics.sort_by(|a, b| {
        let rank_a = if a.severity == "error" { 0u8 } else { 1u8 };
        let rank_b = if b.severity == "error" { 0u8 } else { 1u8 };
        (rank_a, &a.code, &a.file, a.line, a.col).cmp(&(
            rank_b,
            &b.code,
            &b.file,
            b.line,
            b.col,
        ))
    });

    Ok(DoctorReport {
        kind: "pakem-doctor-report",
        schema_version: 1,
        project_root: canonical_root.to_string_lossy().replace('\\', "/"),
        summary: DoctorSummary {
            errors: bag.error_count(),
            warnings: bag.warning_count(),
            checks_run,
        },
        diagnostics,
    })
}

pub fn exit_code_for(report: &DoctorReport, strict: bool) -> i32 {
    if report.summary.errors > 0 {
        2
    } else if strict && report.summary.warnings > 0 {
        1
    } else {
        0
    }
}

impl DoctorOptions {
    pub fn format_output(&self, report: &DoctorReport) -> Result<(String, i32), DoctorError> {
        let out = match self.format {
            OutputFormat::Human => format_human(report),
            OutputFormat::Compact => format_compact(report),
            OutputFormat::Json => format_json(report)?,
        };
        Ok((out, exit_code_for(report, self.strict)))
    }
}

pub fn format_compact(report: &DoctorReport) -> String {
    let mut out = String::new();
    for item in &report.diagnostics {
        let loc = if item.file.is_empty() {
            "<project>".to_string()
        } else if item.line > 0 {
            format!("{}:{}:{}", item.file, item.line, item.col.max(1))
        } else {
            item.file.clone()
        };
        let ctx = if item.context.is_empty() {
            String::new()
        } else {
            format!(" ({})", item.context)
        };
        let hint = if item.hint.is_empty() {
            String::new()
        } else {
            format!(" Hint: {}", item.hint)
        };
        let _ = writeln!(
            out,
            "{}[{}]: {}{} - {}.{}",
            item.severity, item.code, loc, ctx, item.message, hint
        );
    }
    let _ = writeln!(
        out,
        "{} error, {} warning ({} checks run)",
        report.summary.errors, report.summary.warnings, report.summary.checks_run
    );
    out
}

pub fn format_human(report: &DoctorReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{} {}",
        "🩺 Pakem Doctor".cyan().bold(),
        format!("({})", report.project_root).dimmed()
    );
    if report.diagnostics.is_empty() {
        let _ = writeln!(
            out,
            "{} Tidak ada masalah ditemukan ({} checks run).",
            "✔".green().bold(),
            report.summary.checks_run
        );
        return out;
    }

    for item in &report.diagnostics {
        let badge = if item.severity == "error" {
            format!("error[{}]", item.code).red().bold()
        } else {
            format!("warning[{}]", item.code).yellow().bold()
        };
        let loc = if item.file.is_empty() {
            "<project>".to_string()
        } else if item.line > 0 {
            format!("{}:{}:{}", item.file, item.line, item.col.max(1))
        } else {
            item.file.clone()
        };
        let _ = writeln!(out, "  {} {} — {}", badge, loc.bold(), item.message);
        if !item.hint.is_empty() {
            let _ = writeln!(out, "     {} {}", "hint:".cyan(), item.hint);
        }
    }

    let _ = writeln!(
        out,
        "\n{} error, {} warning ({} checks run)",
        report.summary.errors, report.summary.warnings, report.summary.checks_run
    );
    out
}

pub fn format_json(report: &DoctorReport) -> Result<String, DoctorError> {
    serde_json::to_string_pretty(report)
        .map_err(|e| DoctorError::Io(format!("Gagal serialisasi DoctorReport JSON: {e}")))
}

pub(crate) fn canonical_subpath_within(
    root: &Path,
    rel: &Path,
    max_bytes: u64,
) -> Result<PathBuf, String> {
    if rel.is_absolute() {
        return Err(format!("Path '{}' harus relatif terhadap root proyek", rel.display()));
    }
    for comp in rel.components() {
        if matches!(
            comp,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        ) {
            return Err(format!("Path '{}' tidak boleh keluar dari root proyek", rel.display()));
        }
    }
    let joined = root.join(rel);
    let canonical = fs::canonicalize(&joined)
        .map_err(|e| format!("Path '{}' tidak ditemukan: {}", rel.display(), e))?;
    if !canonical.starts_with(root) {
        return Err(format!("Path '{}' keluar dari root proyek", rel.display()));
    }
    let meta = fs::metadata(&canonical)
        .map_err(|e| format!("Gagal membaca metadata '{}': {}", rel.display(), e))?;
    if meta.len() > max_bytes {
        return Err(format!(
            "Ukuran file '{}' ({} bytes) melebihi batas {} bytes",
            rel.display(),
            meta.len(),
            max_bytes
        ));
    }
    Ok(canonical)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_project(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("pakem_doctor_{label}_{nanos}"));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn write_file_rel(root: &Path, rel: &str, content: &str) {
        let p = root.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(p, content).unwrap();
    }

    #[test]
    fn clean_fixture_returns_zero_errors_and_valid_json() {
        let dir = make_temp_project("clean");
        write_file_rel(
            &dir,
            "Cargo.toml",
            r#"[package]
name = "sample-app"
version = "0.1.0"
edition = "2024"

[dependencies]
pakem = { version = "1.11.0", default-features = false, features = ["api", "sqlite"] }
"#,
        );
        write_file_rel(
            &dir,
            "pakem-manifest.json",
            r#"{"kind":"pakem-app-manifest","schema_version":1,"pakem_version":"1.11.0","routes":[],"requests":[],"slots":[]}"#,
        );

        let report = run_doctor(&DoctorOptions {
            path: dir.clone(),
            ..DoctorOptions::default()
        })
        .expect("run_doctor");
        assert_eq!(report.kind, "pakem-doctor-report");
        assert_eq!(report.summary.errors, 0, "{report:?}");
        assert_eq!(exit_code_for(&report, false), 0);
        let json = format_json(&report).expect("json");
        assert!(json.contains("\"kind\": \"pakem-doctor-report\""));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn drift_fixture_triggers_doc_w001_and_strict_turns_warnings_to_exit_1() {
        let dir = make_temp_project("drift");
        write_file_rel(
            &dir,
            "Cargo.toml",
            r#"[package]
name = "drift-app"
version = "0.1.0"
edition = "2024"

[dependencies]
pakem = { version = "1.11.0", features = ["any-fallback"] }
"#,
        );
        let report = run_doctor(&DoctorOptions {
            path: dir.clone(),
            strict: true,
            ..DoctorOptions::default()
        })
        .expect("run_doctor");
        assert_eq!(report.summary.errors, 0);
        assert!(report.summary.warnings >= 1);
        assert!(report.diagnostics.iter().any(|d| d.code == "DOC-W001"));
        assert_eq!(exit_code_for(&report, true), 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn secret_redaction_never_leaks_env_values_in_any_format() {
        let dir = make_temp_project("secrets");
        write_file_rel(
            &dir,
            "Cargo.toml",
            "[package]\nname = \"sec\"\nversion = \"0.1.0\"\n[dependencies]\npakem = { version = \"1.11.0\", default-features = false }\n",
        );
        write_file_rel(&dir, ".env.example", "APP_KEY=\nJWT_SECRET=\nMISSING_VAR=\n");
        write_file_rel(
            &dir,
            ".env",
            "APP_KEY=SUPER_SECRET_DO_NOT_LEAK\nJWT_SECRET=changeme\n",
        );

        let report = run_doctor(&DoctorOptions {
            path: dir.clone(),
            ..DoctorOptions::default()
        })
        .expect("run_doctor");
        let human = format_human(&report);
        let compact = format_compact(&report);
        let json = format_json(&report).unwrap();
        for out in [&human, &compact, &json] {
            assert!(!out.contains("SUPER_SECRET_DO_NOT_LEAK"), "leaked in: {out}");
        }
        assert!(report.diagnostics.iter().any(|d| d.code == "DOC-W002"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn blade_fixture_forwards_cycle_and_slot_typo_with_spans() {
        let dir = make_temp_project("blade");
        write_file_rel(
            &dir,
            "Cargo.toml",
            "[package]\nname = \"b\"\nversion = \"0.1.0\"\n[dependencies]\npakem = { version = \"1.11.0\", default-features = false }\n",
        );
        write_file_rel(&dir, "resources/views/a.blade.rs", "@include('b')");
        write_file_rel(&dir, "resources/views/b.blade.rs", "@include('a')");
        write_file_rel(
            &dir,
            "resources/views/components/card.blade.rs",
            "<div><header>{!! $slot_header !!}</header>{!! $slot !!}</div>",
        );
        write_file_rel(
            &dir,
            "resources/views/page.blade.rs",
            "<x-card><x-slot:haeder>Typo</x-slot:haeder>Body</x-card>",
        );

        let report = run_doctor(&DoctorOptions {
            path: dir.clone(),
            ..DoctorOptions::default()
        })
        .expect("run_doctor");
        assert!(report.diagnostics.iter().any(|d| d.code == "BLADE-E006"));
        assert!(report.diagnostics.iter().any(|d| d.code == "BLADE-E012"));
        assert_eq!(exit_code_for(&report, false), 2);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn wrong_manifest_kind_path_escape_and_missing_i18n_emit_expected_codes() {
        let dir = make_temp_project("manifest_i18n");
        write_file_rel(
            &dir,
            "Cargo.toml",
            "[package]\nname = \"m\"\nversion = \"0.1.0\"\n[dependencies]\npakem = { version = \"1.11.0\", default-features = false }\n",
        );
        write_file_rel(
            &dir,
            "pakem-manifest.json",
            r#"{"kind":"pakem-asset-manifest","schema_version":1}"#,
        );
        write_file_rel(&dir, "lang/id.toml", "welcome = \"Halo\"\nmissing_jv = \"Ada\"\n");
        write_file_rel(&dir, "lang/jv.toml", "welcome = \"Sugeng\"\n");

        let report = run_doctor(&DoctorOptions {
            path: dir.clone(),
            ..DoctorOptions::default()
        })
        .expect("run_doctor");
        assert!(report.diagnostics.iter().any(|d| d.code == "DOC-E004"));
        assert!(report.diagnostics.iter().any(|d| d.code == "DOC-W005"));

        let escape_report = run_doctor(&DoctorOptions {
            path: dir.clone(),
            manifest: "../../secret.json".to_string(),
            ..DoctorOptions::default()
        })
        .expect("run_doctor");
        assert!(escape_report.diagnostics.iter().any(|d| d.code == "DOC-E004"));

        let _ = fs::remove_dir_all(&dir);
    }
}
