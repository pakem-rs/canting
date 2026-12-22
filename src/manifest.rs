use colored::*;
use std::path::{Component, Path};
use std::process::Command;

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

pub fn run_manifest(out: Option<&str>, format: &str, pretty: bool) -> Result<(), String> {
    if !Path::new("Cargo.toml").exists() {
        return Err(
            "Cargo.toml tidak ditemukan. Jalankan `canting manifest` dari root proyek Pakem."
                .to_string(),
        );
    }

    let fmt = format.trim().to_ascii_lowercase();
    if fmt != "json" && fmt != "md" && fmt != "markdown" {
        return Err(format!(
            "Format '{}' tidak dikenal. Gunakan `json` atau `md`.",
            format
        ));
    }
    let is_md = fmt == "md" || fmt == "markdown";

    let default_out = if is_md {
        "pakem-manifest.md"
    } else {
        "pakem-manifest.json"
    };
    let out_path = validate_safe_rel_output(out.unwrap_or(default_out))?;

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
    if pretty {
        args.push("--pretty".to_string());
    }

    let status = Command::new("cargo")
        .args(&args)
        .env("PAKEM_EXPORT_MANIFEST", &out_path)
        .env("PAKEM_EXPORT_FORMAT", if is_md { "md" } else { "json" })
        .env("PAKEM_EXPORT_PRETTY", if pretty { "1" } else { "0" })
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

    println!(
        "{} Manifest berhasil ditulis ke {}",
        "✔".green().bold(),
        out_path.bright_green()
    );

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate_safe_rel_output;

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
}
