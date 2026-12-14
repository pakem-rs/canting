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

#[test]
fn wp7_phase10_lint_rules_l012_through_l017_and_clean_fixtures() {
    let cfg = LintConfig::default();

    // 1. Kode lama yang memicu L012..L017 dengan tingkat keparahan default Info
    let bad_src = r#"use crate::app::prelude::*;

/// Mengandung pola lama Phase 10.
pub fn legacy_patterns(rows: Vec<Row>, raw_date: &str, term: &str) {
    let only_digits: String = raw_date.chars().filter(|c| c.is_ascii_digit()).collect();
    let _ = only_digits;

    for r in rows {
        let s = r.get("nomor_urut").and_then(|v| v.as_str());
        let _ = s;
    }

    let mut max = 0;
    for x in [1, 2, 3] {
        if x > max { max = x; }
    }

    let parts: Vec<&str> = raw_date.split('/').collect();
    let _ = parts;

    let kw = format!("%{}%", term);
    let _q = qb.where_raw("(a LIKE ? OR b LIKE ? OR c LIKE ?)", [kw.clone().into(), kw.clone().into(), kw.clone().into()]);
}
"#;
    let findings = lint_source(Path::new("src/app/services/spj_service.rs"), bad_src, &cfg).unwrap();
    let codes: Vec<&str> = findings.iter().map(|f| f.code).collect();
    for expected in ["L012", "L013", "L014", "L015", "L016", "L017"] {
        let found = findings.iter().find(|f| f.code == expected);
        assert!(
            found.is_some(),
            "Aturan {} tidak terdeteksi. Temuan: {:?}",
            expected,
            codes
        );
        assert_eq!(found.unwrap().severity, Severity::Info);
    }

    // 2. Komentar pengecualian `// pakem:izinkan(L012)` bekerja
    let exempt_src = r#"use crate::app::prelude::*;
fn ok_exempt(s: String) -> String {
    s.chars().filter(|c| c.is_ascii_digit()).collect() // pakem:izinkan(L012) contoh uji
}
"#;
    let exempt_findings = lint_source(Path::new("src/app/services/ex.rs"), exempt_src, &cfg).unwrap();
    assert!(!exempt_findings.iter().any(|f| f.code == "L012"));

    // 3. Kode bersih memakai helper Phase 10 tidak memicu L012..L017
    let clean_src = r#"use crate::app::prelude::*;

/// Sudah memakai helper Phase 10.
pub fn clean_patterns(rows: Vec<Row>, raw_date: String, term: String) -> i64 {
    let _d = digits(&raw_date);
    let _iso = date_iso(&raw_date);
    let _s = Search::new(term).columns(["a", "b", "c"]);
    rows.next_number("nomor_urut")
}
"#;
    let clean_findings = lint_source(Path::new("src/app/services/clean.rs"), clean_src, &cfg).unwrap();
    assert!(
        !clean_findings.iter().any(|f| matches!(
            f.code,
            "L012" | "L013" | "L014" | "L015" | "L016" | "L017"
        )),
        "Kode bersih tidak boleh memicu L012..L017: {:?}",
        clean_findings
    );
}
