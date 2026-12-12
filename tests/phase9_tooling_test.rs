//! Test integrasi untuk WP8: `canting lint` (L001–L011 + pengecualian + `core/`),
//! `canting check` (terjemahan JSON compiler), dan generator bersih Phase 9.

use canting::checker::translate_cargo_json_lines;
use canting::generator::generate_clean_crud_at;
use canting::linter::{LintConfig, Severity, lint_source};
use std::path::Path;

fn codes_for(path: &str, src: &str, cfg: &LintConfig) -> Vec<&'static str> {
    lint_source(Path::new(path), src, cfg)
        .unwrap()
        .into_iter()
        .map(|f| f.code)
        .collect()
}

#[test]
fn wp8_lint_rules_l001_through_l011_exemptions_and_core_exclusion() {
    let cfg = LintConfig::default();

    // L001 Generic, L002 Reference, L004 unwrap, L005 return, L006 tokio::spawn,
    // L007 format! SQL, L008 missing doc, L009 >1 ?, L010 extra use
    let bad_ctrl = r#"
use crate::app::prelude::*;
use std::collections::HashMap;

pub fn demo<T>(x: &str) -> Result<i32, String> {
    let _ = x.to_string().parse::<i32>().unwrap();
    let _ = tokio::spawn(async {});
    let _ = format!("SELECT * FROM users WHERE id = {}", 1);
    let _ = a()? + b()?;
    return Ok(1);
}
"#;
    let codes = codes_for("src/app/controllers/post_controller.rs", bad_ctrl, &cfg);
    for expected in ["L001", "L002", "L004", "L005", "L006", "L007", "L008", "L009", "L010"] {
        assert!(
            codes.contains(&expected),
            "Harusnya mendeteksi {expected}, didapat: {codes:?}"
        );
    }

    // L003 Closure di service & pengecualian dengan alasan
    let closure_src = r#"
use crate::app::prelude::*;

/// Service demo.
pub fn run_items() {
    let _ = vec![1].into_iter().map(|x| x + 1);
    let _ = vec![2].into_iter().map(|x| x + 2); // pakem:izinkan(L003) perlu transformasi inline
}
"#;
    let closure_findings = lint_source(
        Path::new("src/app/services/post_service.rs"),
        closure_src,
        &cfg,
    )
    .unwrap();
    let l003_lines: Vec<usize> = closure_findings
        .iter()
        .filter(|f| f.code == "L003")
        .map(|f| f.line)
        .collect();
    assert_eq!(l003_lines.len(), 1, "Hanya baris tanpa pakem:izinkan(L003) yang boleh ditandai");

    // L011 Repository memanggil Service
    let repo_src = r#"
use crate::app::prelude::*;

/// Repo demo.
pub async fn search() {
    let _ = PostService::publish();
}
"#;
    let repo_codes = codes_for("src/app/repositories/post_repository.rs", repo_src, &cfg);
    assert!(repo_codes.contains(&"L011"), "Didapat: {repo_codes:?}");

    // core/ dan generated/ tidak pernah ditandai
    assert!(codes_for("src/core/request.rs", bad_ctrl, &cfg).is_empty());
    assert!(codes_for("src/generated/routes.rs", bad_ctrl, &cfg).is_empty());

    // Konfigurasi severity custom
    let mut custom_cfg = LintConfig::default();
    custom_cfg.severities.insert("L009".to_string(), Severity::Off);
    let custom_codes = codes_for("src/app/controllers/post_controller.rs", bad_ctrl, &custom_cfg);
    assert!(!custom_codes.contains(&"L009"));
}

#[test]
fn wp8_canting_check_translates_known_codes_and_preserves_unknown() {
    let json_lines = r#"{"reason":"compiler-message","message":{"code":{"code":"E0382"},"level":"error","message":"borrow of moved value: `form`","spans":[{"file_name":"src/app/controllers/post.rs","line_start":12,"column_start":5}],"rendered":"raw e0382"}}
{"reason":"compiler-message","message":{"code":{"code":"E0308"},"level":"error","message":"mismatched types","spans":[{"file_name":"src/app/controllers/post.rs","line_start":15,"column_start":9}],"rendered":"raw e0308"}}
{"reason":"compiler-message","message":{"code":{"code":"E9999"},"level":"error","message":"unknown compiler error","spans":[],"rendered":"pesan asli compiler E9999"}}"#;

    let (lines, has_error) = translate_cargo_json_lines(json_lines);
    assert!(has_error);
    assert_eq!(lines.len(), 3);
    assert!(lines[0].contains("[E0382]") && lines[0].contains("Nilai sudah dipindahkan"));
    assert!(lines[1].contains("[E0308]") && lines[1].contains("Reply"));
    assert_eq!(lines[2], "pesan asli compiler E9999");
}

#[test]
fn wp8_clean_crud_generator_passes_canting_lint_with_zero_findings() {
    let tmp = std::env::temp_dir().join(format!("pakem_wp8_gen_{}", uuid::Uuid::new_v4()));
    let created = generate_clean_crud_at(&tmp, "Post").unwrap();
    assert_eq!(created.len(), 5);

    let cfg = LintConfig::default();
    for path in &created {
        let content = std::fs::read_to_string(path).unwrap();
        let findings = lint_source(path, &content, &cfg).unwrap();
        assert!(
            findings.is_empty(),
            "Berkas generator {} melanggar lint: {:?}",
            path.display(),
            findings
        );
    }
    let _ = std::fs::remove_dir_all(&tmp);
}
