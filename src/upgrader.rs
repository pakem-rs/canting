use colored::*;
use indicatif::{ProgressBar, ProgressStyle};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

#[derive(Default)]
struct StreamSummary {
    success: bool,
    downloaded: usize,
    download_crates: Vec<String>,
    compiled: usize,
    updated: usize,
    added: usize,
    removed: usize,
    upgraded_packages: Vec<(String, String)>,
    error_lines: Vec<String>,
}

fn new_spinner(initial_msg: &str) -> ProgressBar {
    let pb = ProgressBar::new_spinner();
    pb.set_style(
        ProgressStyle::default_spinner()
            .tick_chars("⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏ ")
            .template("{spinner:.green.bold} {msg}")
            .unwrap(),
    );
    pb.set_message(initial_msg.to_string());
    pb.enable_steady_tick(Duration::from_millis(80));
    pb
}

fn print_cli_header(title: &str, subtitle: &str) {
    println!();
    println!("{}", "╭────────────────────────────────────────────────────────────────────────╮".bright_purple());
    println!("│ {:<70} │", format!("⚡ {}", title).bright_white().bold());
    println!("│ {:<70} │", subtitle.dimmed());
    println!("{}", "╰────────────────────────────────────────────────────────────────────────╯".bright_purple());
}

fn format_arrow(text: &str) -> String {
    text.replace("->", "➜")
}

/// Menjalankan perintah cargo dengan streaming stdout/stderr secara real-time dan interaktif
fn run_cargo_streaming(args: &[&str], spinner_label: &str, composer_mode: bool) -> StreamSummary {
    let mut summary = StreamSummary::default();
    let pb = new_spinner(spinner_label);
    let start_time = Instant::now();

    let mut child = match Command::new("cargo")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            pb.finish_with_message(format!("✖ Gagal menjalankan cargo: {}", e).red().to_string());
            return summary;
        }
    };

    let (tx, rx) = mpsc::channel::<String>();

    if let Some(stdout) = child.stdout.take() {
        let tx_out = tx.clone();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let _ = tx_out.send(line);
            }
        });
    }

    if let Some(stderr) = child.stderr.take() {
        let tx_err = tx.clone();
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let _ = tx_err.send(line);
            }
        });
    }
    drop(tx);

    for raw in rx {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }

        if composer_mode {
            if let Some(rest) = trimmed.strip_prefix("Updating ") {
                if rest.contains("->") {
                    summary.updated += 1;
                    let parts: Vec<&str> = rest.split("->").map(|s| s.trim()).collect();
                    if parts.len() == 2 {
                        summary.upgraded_packages.push((parts[0].to_string(), parts[1].to_string()));
                    }
                    pb.println(format!("  {} {}", "↑ Upgrading".green().bold(), format_arrow(rest).bright_cyan()));
                } else {
                    pb.println(format!("  {} Mengindeks registry: {}", "↻".cyan().bold(), rest.white()));
                    pb.set_message(format!("Mengindeks {}", rest));
                }
            } else if let Some(rest) = trimmed.strip_prefix("Adding ") {
                summary.added += 1;
                pb.println(format!("  {} {}", "+ Installing".cyan().bold(), rest.white().bold()));
            } else if let Some(rest) = trimmed.strip_prefix("Removing ") {
                summary.removed += 1;
                pb.println(format!("  {} {}", "- Removing".red().bold(), rest.dimmed()));
            } else if let Some(rest) = trimmed.strip_prefix("Downgrading ") {
                summary.updated += 1;
                pb.println(format!("  {} {}", "↓ Downgrading".yellow().bold(), format_arrow(rest).yellow()));
            } else if trimmed.starts_with("Locking ") {
                pb.set_message(format!("Menulis pembaruan {}", trimmed));
            } else if trimmed.starts_with("error") || trimmed.starts_with("Caused by:") {
                summary.error_lines.push(trimmed.to_string());
            }
        } else {
            // CLI Toolchain Upgrade Streaming Mode
            if trimmed.starts_with("Updating ") {
                pb.println(format!("  {} {}", "↻ Registry".cyan().bold(), trimmed.dimmed()));
                pb.set_message("Memperbarui crates.io index...");
            } else if let Some(crate_info) = trimmed.strip_prefix("Downloading ") {
                summary.download_crates.push(crate_info.to_string());
                pb.println(format!("  {} {}", "⬇ Downloading".bright_blue().bold(), crate_info.white()));
                pb.set_message(format!("Mengunduh: {}", crate_info));
            } else if trimmed.starts_with("Downloaded ") {
                summary.downloaded += 1;
            } else if let Some(compiled_info) = trimmed.strip_prefix("Compiling ") {
                summary.compiled += 1;
                pb.set_message(format!("Mengompilasi [{}]: {}", summary.compiled, compiled_info));
                if compiled_info.contains("pakem")
                    || compiled_info.contains("canting")
                    || compiled_info.contains("sqlx")
                    || compiled_info.contains("axum")
                    || compiled_info.contains("tokio")
                {
                    pb.println(format!("  {} {}", "⚙ Building".yellow().bold(), compiled_info.bright_yellow()));
                }
            } else if trimmed.starts_with("Installing ") || trimmed.starts_with("Replacing ") {
                pb.println(format!("  {} {}", "★ Linking Binary".bright_magenta().bold(), trimmed.white().bold()));
                pb.set_message("Menginstal binary ke sistem...");
            } else if trimmed.starts_with("Finished ") {
                pb.println(format!("  {} {}", "✔ Compiled".bright_green().bold(), trimmed.bright_green()));
            } else if trimmed.starts_with("error") || trimmed.starts_with("Caused by:") {
                summary.error_lines.push(trimmed.to_string());
            }
        }
    }

    match child.wait() {
        Ok(status) => {
            summary.success = status.success();
            let elapsed = start_time.elapsed();
            if summary.success {
                pb.finish_and_clear();
                println!("  {} Selesai dalam {:.2} detik.", "⚡".green(), elapsed.as_secs_f32());
            } else {
                pb.finish_with_message("✖ Proses cargo gagal dieksekusi.".red().to_string());
            }
        }
        Err(e) => {
            pb.finish_with_message(format!("✖ Gagal menunggu proses cargo: {}", e).red().to_string());
        }
    }

    summary
}

/// Eksekusi perintah: canting upgrade (fokus CLI toolchain + opsional sync proyek)
pub fn run_upgrade(cli_only: bool, project_only: bool, local_path: Option<String>) {
    print_cli_header(
        "CANTING TOOLCHAIN UPGRADE ENGINE",
        "Look like Laravel, Run at Rust Speed — Self-Updater & Tooling Suite",
    );

    println!("  • Current CLI Version : {}", format!("v{}", env!("CARGO_PKG_VERSION")).bright_cyan().bold());

    let in_project = is_pakem_project();

    // 1. Upgrade CLI Toolchain
    if !project_only {
        let source_label = if let Some(ref local) = local_path {
            format!("Local Path: {}", local)
        } else {
            "crates.io (Official Registry) ➔ Fallback: GitHub (pakem-rs/framework)".to_string()
        };
        println!("  • Target Source       : {}", source_label.bright_yellow());
        println!("  • Target Binary       : {}", "canting (Global CLI)".white().bold());
        println!();
        println!("{} Memulai proses peningkatan Canting CLI...", "▸".bright_purple().bold());

        #[cfg(windows)]
        prepare_windows_binary_for_replacement();

        let summary = if let Some(local) = local_path {
            let cli_folder = Path::new(&local).join("canting");
            let target = if cli_folder.exists() {
                cli_folder
            } else {
                Path::new(&local).to_path_buf()
            };
            let target_str = target.to_string_lossy().to_string();
            run_cargo_streaming(
                &["install", "--path", &target_str, "--force"],
                "Mempersiapkan kompilasi CLI dari direktori lokal...",
                false,
            )
        } else {
            let res = run_cargo_streaming(
                &["install", "canting", "--force"],
                "Menghubungi crates.io untuk memeriksa versi terbaru...",
                false,
            );
            if res.success {
                res
            } else {
                println!("\n  {} Crates.io tidak merespons atau build gagal. Mencoba rilis GitHub upstream...", "↻ [FALLBACK]".yellow().bold());
                run_cargo_streaming(
                    &["install", "--git", "https://github.com/pakem-rs/framework.git", "canting", "--force"],
                    "Mengunduh & mengompilasi canting dari GitHub pakem-rs/framework...",
                    false,
                )
            }
        };

        if summary.success {
            println!();
            println!("  {}", "╔══════════════════════════════════════════════════════════════╗".bright_green());
            println!("  {} {:<60} {}", "║".bright_green(), "✔ CANTING CLI BERHASIL DIPERBARUI KE VERSI TERBARU!".green().bold(), "║".bright_green());
            println!("  {} {:<60} {}", "║".bright_green(), format!("Total Crate Diunduh  : {}", summary.downloaded).white(), "║".bright_green());
            println!("  {} {:<60} {}", "║".bright_green(), format!("Total Unit Dikompilasi: {}", summary.compiled).white(), "║".bright_green());
            println!("  {}", "╚══════════════════════════════════════════════════════════════╝".bright_green());
        } else {
            println!("\n  {} Gagal memperbarui Canting CLI toolchain.", "✖ [UPGRADE GAGAL]".red().bold());
            for line in summary.error_lines.iter().take(8) {
                println!("    {}", line.dimmed());
            }
            println!("\n  {} Anda dapat mencoba instalasi manual:", "Saran:".cyan().bold());
            println!("    cargo install canting --force");
            println!("    cargo install --git https://github.com/pakem-rs/framework.git canting --force");
        }
    }

    // 2. Opsional sinkronisasi dependensi proyek Pakem
    if !cli_only {
        if in_project {
            println!();
            println!("{} Menyinkronkan dependensi & Cargo.toml proyek Pakem lokal...", "▸".bright_cyan().bold());
            run_update_with_options(None, false, true, true);
        } else if project_only {
            println!("\n{} Tidak ditemukan berkas Cargo.toml proyek Pakem di direktori aktif.", "ℹ [INFO]".blue());
        }
    }

    println!();
    println!("{}", "────────────────────────────────────────────────────────────────────────".dimmed());
    println!("✨ Proses selesai. Menenun mahakarya perangkat lunak berkecepatan Rust! 🦀");
}

/// Mengambil versi terbaru crate dari API crates.io (`max_version`).
pub fn fetch_latest_crates_io_version(crate_name: &str) -> Result<String, String> {
    let url = format!("https://crates.io/api/v1/crates/{}", crate_name);
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .user_agent("canting-cli (https://pakem.my.id)")
        .build()
        .map_err(|e| format!("Gagal membuat HTTP client: {}", e))?;

    let resp = client
        .get(&url)
        .send()
        .map_err(|e| format!("Gagal menghubungi crates.io: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("crates.io mengembalikan status {}", resp.status()));
    }

    let json: serde_json::Value = resp
        .json()
        .map_err(|e| format!("Gagal parsing respons crates.io: {}", e))?;

    json["crate"]["max_version"]
        .as_str()
        .or_else(|| json["crate"]["newest_version"].as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| format!("Versi terbaru '{}' tidak ditemukan di respons crates.io.", crate_name))
}

/// Memperbarui versi dependensi `pakem` di konten `Cargo.toml` jika belum sama dengan `latest_version`.
/// Mengembalikan `Ok(Some((old_version, updated_toml)))` jika ada perubahan, atau `Ok(None)` jika sudah mutakhir.
pub fn sync_pakem_version_in_cargo_toml(
    cargo_toml: &str,
    latest_version: &str,
) -> Result<Option<(String, String)>, String> {
    let re_line = regex::Regex::new(r#"(?m)^pakem\s*=\s*(.+)$"#).expect("valid pakem dep regex");
    let caps = re_line
        .captures(cargo_toml)
        .ok_or_else(|| "Dependensi `pakem = ...` tidak ditemukan di Cargo.toml.".to_string())?;

    let rhs = caps[1].trim();
    if rhs.starts_with('"') {
        let old = rhs.trim_matches('"').to_string();
        if old == latest_version {
            return Ok(None);
        }
        let new_line = format!("pakem = \"{}\"", latest_version);
        let updated = re_line.replace(cargo_toml, new_line.as_str()).to_string();
        return Ok(Some((old, updated)));
    }

    let re_ver = regex::Regex::new(r#"version\s*=\s*"([^"]+)""#).expect("valid version regex");
    if let Some(ver_caps) = re_ver.captures(rhs) {
        let old = ver_caps[1].to_string();
        if old == latest_version {
            return Ok(None);
        }
        let new_rhs = re_ver
            .replace(rhs, format!("version = \"{}\"", latest_version).as_str())
            .to_string();
        let new_line = format!("pakem = {}", new_rhs);
        let updated = re_line.replace(cargo_toml, new_line.as_str()).to_string();
        return Ok(Some((old, updated)));
    }

    Err("Format dependensi `pakem` di Cargo.toml tidak memiliki field `version`.".to_string())
}

/// Eksekusi perintah: canting update (layaknya `composer update` untuk dependensi proyek)
#[allow(dead_code)]
pub fn run_update(package: Option<String>, dry_run: bool, pakem_only: bool) {
    run_update_with_options(package, dry_run, pakem_only, false);
}

/// Eksekusi `canting update` dengan opsi `--latest` untuk menyinkronkan versi `pakem` di `Cargo.toml`.
pub fn run_update_with_options(
    package: Option<String>,
    dry_run: bool,
    pakem_only: bool,
    latest: bool,
) {
    let cargo_path = Path::new("Cargo.toml");
    if !cargo_path.exists() {
        println!("{} Tidak ditemukan Cargo.toml di direktori aktif.", "✖ [ERROR]".red().bold());
        return;
    }

    if latest && (package.is_none() || package.as_deref() == Some("pakem")) {
        println!("{} Mengecek versi terbaru `pakem` di crates.io...", "▸".cyan().bold());
        match fetch_latest_crates_io_version("pakem") {
            Ok(latest_ver) => {
                if let Ok(toml_content) = fs::read_to_string(cargo_path) {
                    match sync_pakem_version_in_cargo_toml(&toml_content, &latest_ver) {
                        Ok(Some((old_ver, updated_toml))) => {
                            if dry_run {
                                println!(
                                    "  {} [Dry-Run] Cargo.toml akan diperbarui: pakem {} → {}",
                                    "ℹ".blue(),
                                    old_ver,
                                    latest_ver.bright_green().bold()
                                );
                            } else if let Err(e) = fs::write(cargo_path, updated_toml) {
                                println!("  {} Gagal menulis Cargo.toml: {}", "✖ [ERROR]".red().bold(), e);
                            } else {
                                println!(
                                    "  {} Cargo.toml diperbarui: pakem {} → {}",
                                    "✔".bright_green().bold(),
                                    old_ver.dimmed(),
                                    latest_ver.bright_green().bold()
                                );
                            }
                        }
                        Ok(None) => {
                            println!(
                                "  {} Cargo.toml sudah menggunakan pakem versi terbaru ({}).",
                                "✔".bright_green().bold(),
                                latest_ver
                            );
                        }
                        Err(e) => {
                            println!("  {} {}", "⚠ [WARN]".yellow(), e);
                        }
                    }
                }
            }
            Err(e) => {
                println!("  {} Gagal cek versi terbaru di crates.io: {}", "⚠ [WARN]".yellow(), e);
            }
        }
        println!();
    }

    let project_name = read_project_name(cargo_path).unwrap_or_else(|| "pakem-project".to_string());
    let target_desc = if let Some(ref pkg) = package {
        format!("Spesifik Package ({})", pkg)
    } else if pakem_only {
        "Pakem Core Framework Package (-p pakem)".to_string()
    } else {
        "Semua Pustaka Ekosistem (Cargo.lock)".to_string()
    };
    let mode_desc = if dry_run {
        "Dry-Run (Simulasi - Tanpa Menulis Lockfile)".yellow().bold().to_string()
    } else {
        "Live Sync (Sinkronisasi Cargo.lock)".bright_green().bold().to_string()
    };

    print_cli_header(
        "PAKEM DEPENDENCY UPDATER (canting update)",
        "Automated Lockfile Resolution, SemVer Upgrade & Package Streaming",
    );

    println!("  • Proyek Aktif : {}", project_name.bright_white().bold());
    println!("  • Target Crate : {}", target_desc.bright_yellow());
    println!("  • Mode Operasi : {}", mode_desc);
    println!();
    println!("{} Memindai indeks crates.io dan menganalisis graph dependensi...", "▸".cyan().bold());

    let mut args: Vec<String> = vec!["update".to_string()];
    if let Some(ref pkg) = package {
        args.push("-p".to_string());
        args.push(pkg.clone());
    } else if pakem_only {
        args.push("-p".to_string());
        args.push("pakem".to_string());
    }
    if dry_run {
        args.push("--dry-run".to_string());
    }

    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let summary = run_cargo_streaming(&arg_refs, "Menyinkronkan dan memecahkan konflik versi paket...", true);

    if summary.success {
        println!();
        if summary.updated == 0 && summary.added == 0 && summary.removed == 0 {
            println!("  {} Nothing to install, update or remove — seluruh dependensi sudah mutakhir.", "✔".bright_green().bold());
        } else {
            println!("  {}", "╭──────────────────────────────────────────────────────────────╮".bright_cyan());
            println!("  │ {:<60} │", "✔ RINGKASAN PEMBARUAN DEPENDENSI (CARGO.LOCK)".bright_white().bold());
            println!("  │                                                              │");
            println!("  │  • Ditingkatkan (Upgraded) : {:<31} │", summary.updated.to_string().green().bold());
            println!("  │  • Dipasang Baru (Installed): {:<31} │", summary.added.to_string().cyan().bold());
            println!("  │  • Dihapus (Removed)        : {:<31} │", summary.removed.to_string().red().bold());
            println!("  {}", "╰──────────────────────────────────────────────────────────────╯".bright_cyan());

            if !summary.upgraded_packages.is_empty() {
                println!("\n  {} Paket Utama yang Diperbarui:", "Daftar:".white().bold());
                for (from_pkg, to_ver) in summary.upgraded_packages.iter().take(12) {
                    println!("    {} {} ➜ {}", "•".cyan(), from_pkg.white(), to_ver.bright_green().bold());
                }
                if summary.upgraded_packages.len() > 12 {
                    println!("    {} ... dan {} paket lainnya.", "•".dimmed(), summary.upgraded_packages.len() - 12);
                }
            }
        }
        if dry_run {
            println!("\n  {} Mode simulasi (--dry-run) aktif: Berkas Cargo.lock tidak diubah secara fisik.", "ℹ [SIMULASI]".bright_yellow().bold());
        }
    } else {
        println!("\n  {} Gagal memperbarui dependensi proyek Pakem.", "✖ [UPDATE GAGAL]".red().bold());
        for line in summary.error_lines.iter().take(6) {
            println!("    {}", line.dimmed());
        }
    }
}

fn read_project_name(cargo_path: &Path) -> Option<String> {
    let content = fs::read_to_string(cargo_path).ok()?;
    for line in content.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("name") {
            let rest = rest.trim();
            if let Some(val) = rest.strip_prefix('=') {
                return Some(val.trim().trim_matches('"').to_string());
            }
        }
    }
    None
}

fn is_pakem_project() -> bool {
    let cargo_path = Path::new("Cargo.toml");
    if !cargo_path.exists() {
        return false;
    }
    if let Ok(content) = fs::read_to_string(cargo_path) {
        return content.contains("pakem");
    }
    false
}

/// Menyiapkan executable Windows yang sedang aktif untuk di-overwrite oleh cargo install
/// dengan me-rename ke .old (karena Windows mengizinkan rename running exe).
#[cfg(windows)]
fn prepare_windows_binary_for_replacement() {
    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(parent) = current_exe.parent() {
            let old_exe = parent.join("canting.exe.old");
            let _ = fs::remove_file(&old_exe);
            let _ = fs::rename(&current_exe, &old_exe);
        }
    }
}

/// Menghapus sisa canting.exe.old jika ada saat aplikasi dijalankan
pub fn cleanup_old_binary() {
    #[cfg(windows)]
    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(parent) = current_exe.parent() {
            let old_exe = parent.join("canting.exe.old");
            if old_exe.exists() {
                let _ = fs::remove_file(&old_exe);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sync_pakem_version_simple_and_table() {
        let simple = "[dependencies]\npakem = \"1.2.4\"\ntokio = \"1\"\n";
        let res = sync_pakem_version_in_cargo_toml(simple, "1.3.0").unwrap().unwrap();
        assert_eq!(res.0, "1.2.4");
        assert!(res.1.contains("pakem = \"1.3.0\""));

        let same = sync_pakem_version_in_cargo_toml(&res.1, "1.3.0").unwrap();
        assert!(same.is_none());

        let table = "[dependencies]\npakem = { version = \"1.2.4\", default-features = false, features = [\"api\", \"sqlite\"] }\n";
        let res2 = sync_pakem_version_in_cargo_toml(table, "1.3.0").unwrap().unwrap();
        assert_eq!(res2.0, "1.2.4");
        assert!(res2.1.contains("pakem = { version = \"1.3.0\", default-features = false, features = [\"api\", \"sqlite\"] }"));
    }
}
