//! Binary `canting-thin`: dispatcher ringan tanpa dependensi `pakem`, `sqlx`, `tokio`, `wasmi`, atau `rustyline`.
//!
//! Seluruh perintah proyek (`serve`, `manifest`, `doctor`, `mcp`, `assets:build`, `make:module`,
//! `number:seed`, `tinker`, dll.) diteruskan langsung ke binary `pakem` milik proyek dengan
//! stdio murni (`inherit`).

use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn find_project_root(start: &Path) -> Option<PathBuf> {
    let mut cur = start.to_path_buf();
    loop {
        if cur.join("Cargo.toml").is_file() {
            return Some(cur);
        }
        if !cur.pop() {
            return None;
        }
    }
}

fn find_compiled_pakem_bin(project_root: &Path) -> Option<PathBuf> {
    let exe_name = if cfg!(windows) { "pakem.exe" } else { "pakem" };
    [
        project_root.join("target").join("release").join(exe_name),
        project_root.join("target").join("debug").join(exe_name),
    ]
    .into_iter()
    .find(|p| p.is_file())
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "--help" | "-h" | "help") {
        println!("canting-thin {} — Thin dispatcher for Pakem CLI", env!("CARGO_PKG_VERSION"));
        println!("Usage: canting-thin <COMMAND> [ARGS...]");
        println!("Forwards project commands to the local `pakem` binary (feature = \"cli\").");
        return;
    }
    if matches!(args[0].as_str(), "--version" | "-V") {
        println!("canting-thin {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let Some(root) = find_project_root(&cwd) else {
        eprintln!("❌ Cargo.toml tidak ditemukan. Jalankan dari dalam proyek Pakem.");
        std::process::exit(1);
    };

    let status = if let Some(bin) = find_compiled_pakem_bin(&root) {
        Command::new(bin)
            .current_dir(&root)
            .args(&args)
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .status()
    } else {
        Command::new("cargo")
            .current_dir(&root)
            .args(["run", "--quiet", "--features", "pakem/cli", "--bin", "pakem", "--"])
            .args(&args)
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .status()
    };

    match status {
        Ok(s) => std::process::exit(s.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("❌ Gagal meneruskan perintah ke `pakem`: {e}");
            std::process::exit(1);
        }
    }
}
