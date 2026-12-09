use colored::*;
use regex::Regex;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PakemMode {
    Lite,
    Api,
    Fullstack,
}

impl PakemMode {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "lite" => Ok(Self::Lite),
            "api" | "minimal" => Ok(Self::Api),
            "fullstack" | "full" | "default" => Ok(Self::Fullstack),
            other => Err(format!(
                "Mode '{}' tidak dikenali. Gunakan 'lite', 'api', atau 'fullstack'.",
                other
            )),
        }
    }
}

fn normalize_db_feature(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "postgres" | "pgsql" | "postgresql" => "postgres",
        "mysql" | "mariadb" => "mysql",
        "mssql" | "sqlsrv" => "mssql",
        _ => "sqlite",
    }
}

fn detect_db_from_env(env_path: &Path) -> Option<String> {
    let content = fs::read_to_string(env_path).ok()?;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            continue;
        }
        if let Some(val) = trimmed.strip_prefix("DB_CONNECTION=") {
            let clean = val.trim().trim_matches('"').trim_matches('\'');
            if !clean.is_empty() {
                return Some(normalize_db_feature(clean).to_string());
            }
        }
    }
    None
}

/// Mengubah baris dependensi `pakem = ...` di dalam konten `Cargo.toml` sesuai mode.
pub fn rewrite_cargo_toml_mode(
    cargo_toml: &str,
    mode: PakemMode,
    db_feature: &str,
    extra_features: &[String],
) -> Result<(String, String), String> {
    let re_line = Regex::new(r#"(?m)^pakem\s*=\s*(.+)$"#).expect("valid pakem dep regex");
    let caps = re_line
        .captures(cargo_toml)
        .ok_or_else(|| "Dependensi `pakem = ...` tidak ditemukan di Cargo.toml.".to_string())?;

    let rhs = caps[1].trim();
    let re_ver = Regex::new(r#"version\s*=\s*"([^"]+)""#).expect("valid version regex");
    let re_path = Regex::new(r#"path\s*=\s*"([^"]+)""#).expect("valid path regex");

    let version = if rhs.starts_with('"') {
        rhs.trim_matches('"').to_string()
    } else if let Some(v) = re_ver.captures(rhs) {
        v[1].to_string()
    } else {
        "1.2.3".to_string()
    };

    let local_path = re_path.captures(rhs).map(|c| c[1].to_string());

    let new_line = match mode {
        PakemMode::Lite => {
            let mut feats = vec!["lite".to_string()];
            for ext in extra_features {
                let clean = ext.trim().to_string();
                if !clean.is_empty() && !feats.contains(&clean) {
                    feats.push(clean);
                }
            }
            let feats_quoted: Vec<String> = feats.into_iter().map(|f| format!("\"{}\"", f)).collect();
            let mut parts = Vec::new();
            if let Some(p) = &local_path {
                parts.push(format!("path = \"{}\"", p));
            }
            parts.push(format!("version = \"{}\"", version));
            parts.push("default-features = false".to_string());
            parts.push(format!("features = [{}]", feats_quoted.join(", ")));
            format!("pakem = {{ {} }}", parts.join(", "))
        }
        PakemMode::Api => {
            let mut feats = vec!["api".to_string(), normalize_db_feature(db_feature).to_string()];
            for ext in extra_features {
                let clean = ext.trim().to_string();
                if !clean.is_empty() && !feats.contains(&clean) {
                    feats.push(clean);
                }
            }
            let feats_quoted: Vec<String> = feats.into_iter().map(|f| format!("\"{}\"", f)).collect();
            let mut parts = Vec::new();
            if let Some(p) = &local_path {
                parts.push(format!("path = \"{}\"", p));
            }
            parts.push(format!("version = \"{}\"", version));
            parts.push("default-features = false".to_string());
            parts.push(format!("features = [{}]", feats_quoted.join(", ")));
            format!("pakem = {{ {} }}", parts.join(", "))
        }
        PakemMode::Fullstack => {
            if let Some(p) = &local_path {
                format!(
                    "pakem = {{ path = \"{}\", version = \"{}\", features = [\"fullstack\"] }}",
                    p, version
                )
            } else if extra_features.is_empty() {
                format!("pakem = \"{}\"", version)
            } else {
                let mut feats = vec!["fullstack".to_string()];
                for ext in extra_features {
                    let clean = ext.trim().to_string();
                    if !clean.is_empty() && !feats.contains(&clean) {
                        feats.push(clean);
                    }
                }
                let feats_quoted: Vec<String> = feats.into_iter().map(|f| format!("\"{}\"", f)).collect();
                format!(
                    "pakem = {{ version = \"{}\", features = [{}] }}",
                    version,
                    feats_quoted.join(", ")
                )
            }
        }
    };

    let updated = re_line.replace(cargo_toml, new_line.as_str()).to_string();
    Ok((updated, new_line))
}

pub fn run_switch(mode_raw: &str, db: Option<&str>, extra: Option<&str>) -> Result<(), String> {
    let mode = PakemMode::parse(mode_raw)?;
    let cargo_path = Path::new("Cargo.toml");
    if !cargo_path.exists() {
        return Err("File Cargo.toml tidak ditemukan di direktori saat ini.".to_string());
    }

    let db_feature = db
        .map(|d| normalize_db_feature(d).to_string())
        .or_else(|| detect_db_from_env(Path::new(".env")))
        .unwrap_or_else(|| "sqlite".to_string());

    let extra_features: Vec<String> = extra
        .unwrap_or("")
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let content = fs::read_to_string(cargo_path)
        .map_err(|e| format!("Gagal membaca Cargo.toml: {}", e))?;

    let (updated, new_line) =
        rewrite_cargo_toml_mode(&content, mode, &db_feature, &extra_features)?;

    fs::write(cargo_path, updated)
        .map_err(|e| format!("Gagal menulis Cargo.toml: {}", e))?;

    let mode_label = match mode {
        PakemMode::Lite => "Lite (minimal core Axum + Tokio)",
        PakemMode::Api => "API (ringan, binary kecil, compile cepat)",
        PakemMode::Fullstack => "Fullstack (baterai lengkap)",
    };

    println!();
    println!("{} Mode Pakem berhasil diubah ke {}", "✅".green(), mode_label.cyan().bold());
    println!("   {}", new_line.dimmed());
    println!(
        "   Jalankan {} atau {} untuk membangun ulang dengan mode baru.",
        "canting serve".yellow(),
        "cargo build --release".yellow()
    );
    println!();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_switch_simple_version_to_api_and_back() {
        let input = "[package]\nname = \"my-app\"\n\n[dependencies]\npakem = \"1.2.3\"\ntokio = \"1\"\n";
        let (api_toml, line) =
            rewrite_cargo_toml_mode(input, PakemMode::Api, "pgsql", &[]).unwrap();
        assert_eq!(
            line,
            "pakem = { version = \"1.2.3\", default-features = false, features = [\"api\", \"postgres\"] }"
        );
        assert!(api_toml.contains(&line));

        let (full_toml, full_line) =
            rewrite_cargo_toml_mode(&api_toml, PakemMode::Fullstack, "sqlite", &[]).unwrap();
        assert_eq!(full_line, "pakem = \"1.2.3\"");
        assert!(full_toml.contains("pakem = \"1.2.3\""));
    }

    #[test]
    fn test_switch_preserves_local_path_and_extra_features() {
        let input = "[dependencies]\npakem = { path = \"../framework\", version = \"1.2.3\" }\n";
        let extras = vec!["media".to_string(), "scheduler".to_string()];
        let (_api_toml, line) =
            rewrite_cargo_toml_mode(input, PakemMode::Api, "sqlite", &extras).unwrap();
        assert_eq!(
            line,
            "pakem = { path = \"../framework\", version = \"1.2.3\", default-features = false, features = [\"api\", \"sqlite\", \"media\", \"scheduler\"] }"
        );
    }
}
