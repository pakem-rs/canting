//! `canting check`: membungkus `cargo check --message-format=json`
//! dan menerjemahkan kode galat Rust yang umum ke bahasa Indonesia + saran Pakem.

use serde_json::Value;
use std::process::Command;

/// Terjemahkan kode error Rust ke penjelasan bahasa Indonesia + saran Pakem.
/// Mengembalikan `None` jika kode tidak dikenal agar pesan asli compiler tetap tampil apa adanya.
pub fn explain_rust_error_code(code: &str) -> Option<&'static str> {
    match code {
        "E0382" => Some(
            "Nilai sudah dipindahkan (borrow of moved value): variabel hanya boleh dipakai sekali, gunakan `.clone()` bila perlu salinan.",
        ),
        "E0308" => Some(
            "Tipe tidak cocok: periksa tipe kembalian fungsi, biasanya harus `Reply` pada controller/service.",
        ),
        "E0277" => Some(
            "Tipe tidak memenuhi trait: sering kali `FromContext`, `FromRoute`, `IntoReply`, atau `Resource` belum diturunkan.",
        ),
        "E0599" => Some(
            "Method tidak ditemukan: periksa ejaan nama method, atau pastikan `use crate::app::prelude::*;` sudah ada.",
        ),
        "E0425" | "E0433" => Some(
            "Nama atau modul tidak ditemukan: tambahkan tipe/fungsi ke prelude aplikasi (`crate::app::prelude::*`).",
        ),
        "E0499" | "E0502" => Some(
            "Peminjaman (borrow) bentrok: ambil data yang dibutuhkan lebih dulu sebelum meminjam ulang.",
        ),
        "E0106" => Some(
            "Lifetime hilang: ganti tipe pinjaman (`&str`) dengan tipe yang dimiliki (`String`).",
        ),
        _ => None,
    }
}

/// Terjemahkan keluaran `cargo check --message-format=json` baris demi baris.
pub fn translate_cargo_json_lines(stdout: &str) -> (Vec<String>, bool) {
    let mut output_lines = Vec::new();
    let mut has_error = false;

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if val.get("reason").and_then(Value::as_str) != Some("compiler-message") {
            continue;
        }
        let Some(msg) = val.get("message") else {
            continue;
        };
        let level = msg.get("level").and_then(Value::as_str).unwrap_or("");
        if level != "error" {
            continue;
        }
        has_error = true;

        let code = msg
            .get("code")
            .and_then(|c| c.get("code"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let rendered = msg
            .get("rendered")
            .and_then(Value::as_str)
            .unwrap_or_else(|| msg.get("message").and_then(Value::as_str).unwrap_or(""));

        if let Some(id_explanation) = explain_rust_error_code(code) {
            let loc = msg
                .get("spans")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .map(|s| {
                    let f = s.get("file_name").and_then(Value::as_str).unwrap_or("<berkas>");
                    let l = s.get("line_start").and_then(Value::as_u64).unwrap_or(0);
                    let c = s.get("column_start").and_then(Value::as_u64).unwrap_or(0);
                    format!("{}:{}:{}", f, l, c)
                })
                .unwrap_or_else(|| "<lokasi>".to_string());

            output_lines.push(format!(
                "{} [{}] {}\n  Detail compiler: {}",
                loc,
                code,
                id_explanation,
                msg.get("message").and_then(Value::as_str).unwrap_or("")
            ));
        } else {
            // Kode tidak dikenal: tampilkan pesan asli compiler tanpa diubah
            output_lines.push(rendered.trim_end().to_string());
        }
    }

    (output_lines, has_error)
}

/// Jalankan `cargo check --message-format=json` dan cetak hasil berbahasa Indonesia.
pub fn run_check(extra_args: &[String]) -> i32 {
    let mut cmd = Command::new("cargo");
    cmd.arg("check").arg("--message-format=json");
    cmd.args(extra_args);

    match cmd.output() {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let (lines, has_error) = translate_cargo_json_lines(&stdout);
            if lines.is_empty() && out.status.success() {
                println!("✔ `canting check`: tidak ditemukan error kompilasi.");
                return 0;
            }
            for item in lines {
                println!("{}", item);
            }
            if has_error || !out.status.success() {
                1
            } else {
                0
            }
        }
        Err(e) => {
            eprintln!("✖ Gagal menjalankan `cargo check`: {}", e);
            1
        }
    }
}
