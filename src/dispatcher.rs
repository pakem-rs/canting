//! Thin auto-forward dispatcher untuk meneruskan perintah proyek dari `canting`
//! ke binary `pakem` milik proyek (`feature = "cli"`).
//!
//! Menjaga `stdin`/`stdout`/`stderr` tetap murni (inherit langsung) agar protokol
//! JSON-RPC seperti `mcp` dan output `--format json` tidak pernah tercampur banner.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Daftar subcommand global yang tetap dieksekusi langsung oleh `canting` tipis.
pub fn is_global_command(cmd: &str) -> bool {
    matches!(
        cmd,
        "new" | "upgrade" | "update" | "clean" | "help" | "--help" | "-h" | "--version" | "-V"
    )
}

/// Menentukan apakah subcommand harus diteruskan ke binary `pakem` milik proyek.
pub fn should_forward_command(cmd: &str) -> bool {
    !cmd.is_empty() && !is_global_command(cmd)
}

/// Mencari root proyek Pakem terdekat yang memiliki `Cargo.toml`.
pub fn find_project_root(start: &Path) -> Option<PathBuf> {
    let mut cur = start.to_path_buf();
    loop {
        let cargo_toml = cur.join("Cargo.toml");
        if cargo_toml.is_file() {
            return Some(cur);
        }
        if !cur.pop() {
            return None;
        }
    }
}

/// Mencari binary `pakem` lokal yang sudah terkompilasi di `target/`.
pub fn find_compiled_pakem_bin(project_root: &Path) -> Option<PathBuf> {
    let exe_name = if cfg!(windows) { "pakem.exe" } else { "pakem" };
    let candidates = [
        project_root.join("target").join("release").join(exe_name),
        project_root.join("target").join("debug").join(exe_name),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

/// Menjalankan perintah melalui binary `pakem` proyek dengan stdio diwarisi penuh.
pub fn forward_to_pakem_cli(project_root: &Path, args: &[String]) -> Result<i32, String> {
    let status = if let Some(bin) = find_compiled_pakem_bin(project_root) {
        Command::new(bin)
            .current_dir(project_root)
            .args(args)
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .status()
            .map_err(|e| format!("Gagal menjalankan binary `pakem` proyek: {e}"))?
    } else {
        Command::new("cargo")
            .current_dir(project_root)
            .args(["run", "--quiet", "--features", "pakem/cli", "--bin", "pakem", "--"])
            .args(args)
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .status()
            .map_err(|e| format!("Gagal menjalankan `cargo run --bin pakem`: {e}"))?
    };

    Ok(status.code().unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dispatcher_classifies_global_vs_project_commands() {
        assert!(is_global_command("new"));
        assert!(is_global_command("upgrade"));
        assert!(is_global_command("--version"));
        assert!(!should_forward_command("new"));

        assert!(should_forward_command("serve"));
        assert!(should_forward_command("manifest"));
        assert!(should_forward_command("make:module"));
        assert!(should_forward_command("mcp"));
    }

    #[test]
    fn dispatcher_finds_project_root_with_cargo_toml() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("canting_disp_{nanos}"));
        let sub = dir.join("src").join("modules");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname=\"demo\"\n").unwrap();

        assert_eq!(find_project_root(&sub), Some(dir.clone()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
