use colored::*;
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

/// Daftar konstanta environment standar Pakem: `(KEY, DEFAULT_VALUE, DESKRIPSI)`.
pub const PAKEM_ENV_DEFAULTS: &[(&str, &str, &str)] = &[
    // Application
    ("APP_NAME", "Pakem", "Nama aplikasi"),
    ("APP_ENV", "local", "Environment aplikasi: local | staging | production"),
    ("APP_DEBUG", "true", "Aktifkan detail error debug (false di production)"),
    ("APP_HOST", "127.0.0.1", "Host/IP bind server HTTP (bisa dioverride via canting serve --host)"),
    ("APP_PORT", "8000", "Port server HTTP (bisa dioverride via canting serve --port)"),
    ("APP_URL", "http://localhost:8000", "Base URL publik aplikasi"),
    (
        "APP_TIMEZONE",
        "Asia/Jakarta",
        "Zona waktu aplikasi: Asia/Jakarta (+07:00), Asia/Makassar (+08:00), Asia/Jayapura (+09:00), UTC, atau +07:00",
    ),
    ("APP_LOCALE", "id", "Bahasa default aplikasi (id | en)"),
    ("APP_KEY", "pakem-super-secret-key-change-me-in-production", "Kunci enkripsi & signing aplikasi"),
    // Auth, Session & JWT
    ("AUTH_TRI_LAYER", "false", "true = Tri-Layer Pakem, false = standard Bcrypt"),
    ("AUTH_BCRYPT_COST", "12", "Cost factor Bcrypt (4..31)"),
    ("AUTH_ALLOW_LEGACY_WEAK_HASH", "true", "Izinkan verifikasi hash legacy SHA-1/MD5"),
    ("SESSION_LIFETIME", "120", "Batas idle logout otomatis session web dalam menit"),
    ("SESSION_SECURE_COOKIE", "false", "Set true jika berjalan penuh di HTTPS"),
    ("JWT_SECRET", "pakem-jwt-secret-key-change-me-in-production", "Secret penandatanganan token JWT"),
    ("JWT_TTL", "86400", "Masa berlaku token JWT dalam detik (86400 = 24 jam)"),
    // Database
    ("DB_CONNECTION", "sqlite", "Driver database: sqlite | mysql | pgsql | mssql"),
    ("DB_HOST", "127.0.0.1", "Host server database"),
    ("DB_PORT", "3306", "Port server database (3306 MySQL, 5432 PgSQL, 1433 MSSQL)"),
    ("DB_DATABASE", "./database.sqlite", "Nama database atau path file SQLite"),
    ("DB_USERNAME", "root", "Username database"),
    ("DB_PASSWORD", "", "Password database"),
    ("DB_MAX_CONNECTIONS", "10", "Jumlah koneksi maksimum pool database"),
    ("DB_MIN_CONNECTIONS", "1", "Jumlah koneksi minimum pool database"),
    // Monitor & WAF
    ("MONITOR_ENABLED", "true", "Aktifkan mini monitoring & telemetry /_pakem/monitor"),
    ("WAF_MODE", "monitor", "Mode WAF: off | monitor | block"),
    ("MONITOR_ROLES", "developer,admin,superadmin", "Role yang diizinkan mengakses dashboard monitor"),
    // Logging
    ("LOG_LEVEL", "info", "Level log: error | warn | info | debug | trace"),
    ("LOG_TO_FILE", "true", "Simpan log ke storage/logs"),
    // Rate Limiting
    ("RATE_LIMIT_MAX", "60", "Maksimum request per jendela waktu"),
    ("RATE_LIMIT_WINDOW", "60", "Durasi jendela rate limit dalam detik"),
    // Storage & Upload
    ("FILESYSTEM_DISK", "local", "Disk penyimpanan default: local | public | s3"),
    ("UPLOAD_MAX_SIZE_MB", "10", "Ukuran maksimal upload file dalam MB"),
    // Cache, Queue & Mail
    ("CACHE_DRIVER", "moka", "Driver cache: moka | redis"),
    ("QUEUE_CONNECTION", "database", "Driver antrean: sync | database | redis"),
    ("BROADCAST_DRIVER", "log", "Driver broadcasting: log | redis"),
    ("REDIS_URL", "redis://127.0.0.1:6379/0", "URL koneksi Redis"),
    ("MAIL_DRIVER", "log", "Driver email: log | smtp"),
    ("MAIL_HOST", "127.0.0.1", "Host SMTP server"),
    ("MAIL_PORT", "1025", "Port SMTP server"),
    ("MAIL_FROM_ADDRESS", "noreply@pakem.local", "Alamat email pengirim default"),
    ("MAIL_FROM_NAME", "Pakem App", "Nama pengirim email default"),
    // CORS & Blade
    ("CORS_ALLOWED_ORIGINS", "*", "Daftar origin CORS yang diizinkan (pisahkan dengan koma)"),
    ("CORS_ALLOW_CREDENTIALS", "false", "Izinkan kredensial/cookie pada CORS"),
    ("BLADE_PRODUCTION_SHIELD", "false", "Aktifkan proteksi anti-inspect & anti-devtools"),
    ("BLADE_MINIFY_HTML", "false", "Aktifkan minifikasi output HTML Blade"),
];

/// Ambil seluruh nama kunci aktif (`KEY=...`) dari konten berkas `.env` / `.env.example`.
pub fn parse_env_keys(content: &str) -> HashSet<String> {
    let mut keys = HashSet::new();
    for raw_line in content.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let without_export = trimmed.strip_prefix("export ").unwrap_or(trimmed).trim();
        if let Some((key, _)) = without_export.split_once('=') {
            let clean_key = key.trim();
            if !clean_key.is_empty() {
                keys.insert(clean_key.to_string());
            }
        }
    }
    keys
}

/// Kembalikan daftar item dari `PAKEM_ENV_DEFAULTS` yang belum ada pada `content`.
pub fn find_missing_env_keys(content: &str) -> Vec<(&'static str, &'static str, &'static str)> {
    let existing = parse_env_keys(content);
    PAKEM_ENV_DEFAULTS
        .iter()
        .copied()
        .filter(|(key, _, _)| !existing.contains(*key))
        .collect()
}

/// Tambahkan kunci yang belum ada ke berkas target tanpa menimpa baris yang sudah ada.
pub fn append_missing_env_keys(
    target: &Path,
    missing: &[(&str, &str, &str)],
) -> io::Result<Vec<String>> {
    if missing.is_empty() {
        return Ok(Vec::new());
    }

    let existing_content = fs::read_to_string(target).unwrap_or_default();
    let needs_leading_newline = !existing_content.is_empty() && !existing_content.ends_with('\n');

    let mut file = OpenOptions::new().create(true).append(true).open(target)?;
    if needs_leading_newline {
        writeln!(file)?;
    }
    writeln!(file)?;
    writeln!(
        file,
        "# ─── ADDED BY canting env:sync (Default Pakem Configuration) ───────────────"
    )?;
    let mut added = Vec::with_capacity(missing.len());
    for (key, default_val, desc) in missing {
        writeln!(file, "# {}", desc)?;
        writeln!(file, "{}={}", key, default_val)?;
        added.push((*key).to_string());
    }
    Ok(added)
}

/// Sinkronkan konstanta `.env` standar Pakem terhadap `.env` dan `.env.example` di `project_dir`.
pub fn run_env_sync(project_dir: &Path, write_env: bool, dry_run: bool) -> io::Result<()> {
    let env_path = project_dir.join(".env");
    let example_path = project_dir.join(".env.example");

    let env_content = fs::read_to_string(&env_path).unwrap_or_default();
    let example_content = fs::read_to_string(&example_path).unwrap_or_default();

    let missing_in_env = find_missing_env_keys(&env_content);
    let missing_in_example = find_missing_env_keys(&example_content);

    println!(
        "{}",
        "🔍 Memeriksa kelengkapan konstanta .env Pakem..."
            .bright_purple()
            .bold()
    );

    if env_path.exists() {
        println!(
            "   {} Konstanta belum tertulis di `.env`: {}",
            "•".cyan(),
            missing_in_env.len()
        );
        for (k, v, _) in &missing_in_env {
            println!("     - {} (default: {})", k.yellow(), v);
        }
    } else {
        println!("   {} File `.env` tidak ditemukan (hanya memeriksa `.env.example`).", "ℹ️".blue());
    }

    println!(
        "   {} Konstanta belum tertulis di `.env.example`: {}",
        "•".cyan(),
        missing_in_example.len()
    );

    if dry_run {
        println!(
            "   {} Mode --dry-run aktif: tidak ada file yang diubah.",
            "💡".yellow()
        );
        return Ok(());
    }

    if !missing_in_example.is_empty() {
        let added = append_missing_env_keys(&example_path, &missing_in_example)?;
        println!(
            "   {} Menambahkan {} konstanta baru ke `.env.example` tanpa mengubah nilai lama.",
            "✅".green(),
            added.len()
        );
    } else {
        println!("   {} `.env.example` sudah lengkap!", "✅".green());
    }

    if write_env && env_path.exists() {
        if !missing_in_env.is_empty() {
            let added = append_missing_env_keys(&env_path, &missing_in_env)?;
            println!(
                "   {} Menambahkan {} konstanta baru ke `.env` tanpa menimpa nilai lama.",
                "✅".green(),
                added.len()
            );
        } else {
            println!("   {} `.env` sudah lengkap!", "✅".green());
        }
    } else if !missing_in_env.is_empty() {
        println!(
            "   {} Jalankan `{}` bila ingin menambahkan kekurangannya ke `.env` juga.",
            "💡".yellow(),
            "canting env:sync --write-env".bright_cyan()
        );
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_env_keys_ignores_comments_and_handles_export() {
        let raw = r#"
# APP_PORT=8000
APP_NAME=Pakem
export SESSION_LIFETIME = 60
DB_CONNECTION=mssql
"#;
        let keys = parse_env_keys(raw);
        assert!(keys.contains("APP_NAME"));
        assert!(keys.contains("SESSION_LIFETIME"));
        assert!(keys.contains("DB_CONNECTION"));
        assert!(!keys.contains("APP_PORT"));
    }

    #[test]
    fn test_append_missing_env_keys_preserves_existing_and_is_idempotent() {
        let temp_dir = std::env::temp_dir().join(format!(
            "pakem_env_sync_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(&temp_dir).unwrap();

        let example = temp_dir.join(".env.example");
        fs::write(&example, "APP_NAME=RumahSakit\nAPP_PORT=9000\n").unwrap();

        run_env_sync(&temp_dir, false, false).unwrap();
        let after_first = fs::read_to_string(&example).unwrap();
        assert!(after_first.contains("APP_NAME=RumahSakit"));
        assert!(after_first.contains("APP_PORT=9000"));
        assert!(after_first.contains("SESSION_LIFETIME=120"));
        assert!(after_first.contains("APP_TIMEZONE=Asia/Jakarta"));
        assert_eq!(after_first.matches("APP_PORT=").count(), 1);

        // Jalankan kedua kali harus idempotent (tidak menduplikasi)
        run_env_sync(&temp_dir, false, false).unwrap();
        let after_second = fs::read_to_string(&example).unwrap();
        assert_eq!(after_second, after_first);

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
