use colored::*;
use std::fs;
use std::path::Path;
use std::process::Command;

pub fn init_desktop_config(title: Option<&str>, width: u32, height: u32) {
    init_desktop_config_at(Path::new("."), title, width, height);
}

pub fn init_desktop_config_at(base: &Path, title: Option<&str>, width: u32, height: u32) {
    if !base.join("Cargo.toml").exists() {
        println!("{}", "❌ Error: This command must be run inside a Pakem project root.".red().bold());
        return;
    }

    let app_name = fs::read_to_string(base.join("Cargo.toml"))
        .ok()
        .and_then(|c| {
            for line in c.lines() {
                if line.trim().starts_with("name =") {
                    return Some(line.split('=').nth(1)?.trim().trim_matches('"').to_string());
                }
            }
            None
        })
        .unwrap_or_else(|| "pakem_app".to_string());

    let win_title = title.unwrap_or(&app_name);

    println!(
        "{}",
        format!("🖥️  Initializing Pakem Desktop Engine for [{}]...", win_title)
            .bright_purple()
            .bold()
    );

    // ── 1. Generate desktop.toml ──────────────────────────────────────────────
    let desktop_toml = format!(
        r#"# Pakem Desktop Application Configuration
[app]
name = "{app_name}"
title = "{win_title}"
version = "1.0.0"

[window]
width = {width}
height = {height}
min_width = 800
min_height = 600
resizable = true
fullscreen = false
decorations = true
always_on_top = false

[server]
host = "127.0.0.1"
port = 0 # 0 means ephemeral dynamic port selection
embedded_database = true
"#,
        app_name = app_name,
        win_title = win_title,
        width = width,
        height = height
    );

    let toml_path = base.join("desktop.toml");
    let _ = fs::write(&toml_path, desktop_toml);
    println!(
        "  {} {}",
        "✅".green(),
        format!("Generated {}", toml_path.display()).bright_green()
    );

    // ── 2. Generate src/bin/desktop.rs ───────────────────────────────────────
    //
    //    Arsitektur yang benar:
    //      a) Bind listener di port ephemeral dan JANGAN di-drop (zero race condition)
    //      b) Serahkan listener langsung ke Axum server di background OS thread
    //         (BUKAN `cargo run` rekursif dari dalam cargo — ini bug kritis yang lama)
    //      c) Buka native WebView window menggunakan crate `wry`
    //         (BUKAN membuka browser default dengan `cmd /c start`)
    //      d) Event loop wry memblok main thread hingga window ditutup
    //
    //    Hasilnya: 1 binary .exe mandiri, tampak seperti native desktop app.
    let bin_dir = base.join("src/bin");
    fs::create_dir_all(&bin_dir).ok();

    // lib crate name: nama paket dengan '-' diganti '_'
    let lib_name = app_name.replace('-', "_");

    let desktop_rs = format!(
        r#"//! Pakem Desktop Application Entrypoint
//! Runs internal Axum web server and opens a native WebView window via `wry`.
//!
//! Architecture:
//!   1. Bind to an ephemeral loopback port (keep the TcpListener alive — no race condition)
//!   2. Spawn the Pakem Axum server in a background OS thread using the already-bound listener
//!   3. Open a native WebView window (wry) pointing at that local URL
//!   4. Block the main thread in the wry event loop until the window is closed

fn main() -> Result<(), Box<dyn std::error::Error>> {{
    // ── 1. Bind ephemeral port dan simpan listener (jangan di-drop!) ──────────
    //    Menyerahkan listener langsung ke server menghilangkan race condition
    //    di mana OS bisa memberikan port ke proses lain di antara drop() dan bind().
    let std_listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    std_listener.set_nonblocking(true)?;
    let port = std_listener.local_addr()?.port();
    let target_url = format!("http://127.0.0.1:{{}}", port);

    println!("🚀 [Pakem Desktop] Internal server akan listen di {{}}", target_url);

    // ── 2. Spawn Axum server di dedicated OS thread ───────────────────────────
    //    Thread ini memiliki Tokio runtime-nya sendiri dan menerima listener yang
    //    sudah di-bind — tanpa cargo run di dalam cargo run (bug kritis yang lama).
    let server_url = target_url.clone();
    std::thread::spawn(move || {{
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("Gagal membuat Tokio runtime untuk Pakem server");

        rt.block_on(async move {{
            // Convert std listener ke tokio listener
            let tokio_listener = tokio::net::TcpListener::from_std(std_listener)
                .expect("Gagal mengkonversi TcpListener ke tokio");

            println!("⚡ [Pakem Desktop] Server siap di {{}}", server_url);

            // Gunakan fungsi create_router_and_serve() dari lib crate pakem app.
            // Pastikan src/lib.rs mengekspor fungsi ini — lihat petunjuk desktop:init.
            if let Err(e) = {lib_name}::create_router_and_serve(tokio_listener).await {{
                eprintln!("❌ [Pakem Desktop] Server error: {{}}", e);
            }}
        }});
    }});

    // ── 3. Tunggu sebentar agar server siap menerima koneksi ─────────────────
    std::thread::sleep(std::time::Duration::from_millis(400));

    // ── 4. Buka native WebView window menggunakan wry ─────────────────────────
    //    wry menggunakan WebView2 (Windows), WKWebView (macOS), WebKitGTK (Linux).
    //    Hasilnya: native window, bukan tab browser biasa.
    println!("🖥️  [Pakem Desktop] Membuka native window: {{}}", target_url);

    let event_loop = tao::event_loop::EventLoop::new();

    let window = tao::window::WindowBuilder::new()
        .with_title("{win_title}")
        .with_inner_size(tao::dpi::LogicalSize::new({width}u32, {height}u32))
        .with_min_inner_size(tao::dpi::LogicalSize::new(800u32, 600u32))
        .build(&event_loop)?;

    let _webview = wry::WebViewBuilder::new()
        .with_url(&target_url)
        .build(&window)?;

    println!("✨ [Pakem Desktop] Aplikasi berjalan. Tutup jendela untuk keluar.");

    // ── 5. Jalankan event loop (memblok hingga window ditutup) ────────────────
    event_loop.run(move |event, _, control_flow| {{
        use tao::event::{{Event, WindowEvent}};
        use tao::event_loop::ControlFlow;

        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent {{
            event: WindowEvent::CloseRequested,
            ..
        }} = event
        {{
            println!("🛑 [Pakem Desktop] Window ditutup. Shutting down.");
            *control_flow = ControlFlow::Exit;
        }}
    }});
}}
"#,
        lib_name = lib_name,
        win_title = win_title,
        width = width,
        height = height,
    );

    let desktop_bin_path = bin_dir.join("desktop.rs");
    let _ = fs::write(&desktop_bin_path, desktop_rs);
    println!(
        "  {} {}",
        "✅".green(),
        format!("Generated {}", desktop_bin_path.display()).bright_green()
    );

    // ── 3. Inject [[bin]] desktop ke Cargo.toml proyek user ──────────────────
    //    INI ADALAH BUG UTAMA yang menyebabkan `cargo run --bin desktop` dan
    //    `cargo build --bin desktop` selalu gagal — entry [[bin]] tidak pernah ditambahkan.
    inject_cargo_bin_entry(base);

    // ── 4. Inject dependensi wry ke Cargo.toml proyek user ───────────────────
    inject_wry_dependency(base);

    // ── 5. Pastikan src/lib.rs memiliki create_router_and_serve ──────────────
    let lib_ready = ensure_desktop_lib_entrypoint(base);

    println!();
    println!("  ✨ Desktop mode initialized successfully!");
    println!();
    if !lib_ready {
        println!(
            "  {} Tambahkan fungsi ini ke {} proyek kamu:",
            "📌".bright_yellow(),
            "src/lib.rs".bright_white()
        );
        println!("  {}", "pub async fn create_router_and_serve(".bright_cyan());
        println!("  {}", "    listener: tokio::net::TcpListener,".bright_cyan());
        println!("  {}", ") -> Result<(), Box<dyn std::error::Error>> {".bright_cyan());
        println!("  {}", "    dotenvy::dotenv().ok();".bright_cyan());
        println!("  {}", "    let app = Application::new()".bright_cyan());
        println!("  {}", "        .with_web(routes::web::router())".bright_cyan());
        println!("  {}", "        .with_api(routes::api::router());".bright_cyan());
        println!("  {}", "    app.serve_listener(listener).await;".bright_cyan());
        println!("  {}", "    Ok(())".bright_cyan());
        println!("  {}", "}".bright_cyan());
        println!();
    }
    println!("  💡 Run desktop  : {}", "canting desktop:run".bright_cyan());
    println!("  💡 Build .exe   : {}", "canting desktop:build".bright_cyan());
}

fn ensure_desktop_lib_entrypoint(base: &Path) -> bool {
    let lib_path = base.join("src/lib.rs");
    if lib_path.exists() {
        let content = fs::read_to_string(&lib_path).unwrap_or_default();
        if content.contains("create_router_and_serve") {
            println!(
                "  {} {}",
                "ℹ️ ".bright_blue(),
                "src/lib.rs sudah memiliki create_router_and_serve — siap.".bright_blue()
            );
            return true;
        }
        return false;
    }

    let _ = fs::create_dir_all(base.join("src"));
    let cargo_toml = fs::read_to_string(base.join("Cargo.toml")).unwrap_or_default();
    let dotenv_line = if cargo_toml.contains("dotenvy") {
        "    dotenvy::dotenv().ok();\n\n"
    } else if cargo_toml.contains("dotenv") {
        "    dotenv::dotenv().ok();\n\n"
    } else {
        ""
    };
    let mut router_chain = String::from("    let app = Application::new()");
    if base.join("src/routes/web.rs").exists() {
        router_chain.push_str("\n        .with_web(routes::web::router())");
    }
    if base.join("src/routes/api.rs").exists() {
        router_chain.push_str("\n        .with_api(routes::api::router())");
    }
    router_chain.push(';');

    let lib_rs = format!(
        r#"pub mod app;
pub mod routes;

use pakem::prelude::*;

/// Entrypoint router untuk Pakem Desktop Engine (`canting desktop:run`).
pub async fn create_router_and_serve(
    listener: tokio::net::TcpListener,
) -> Result<(), Box<dyn std::error::Error>> {{
{dotenv_line}{router_chain}

    app.serve_listener(listener).await;
    Ok(())
}}
"#
    );
    match fs::write(&lib_path, lib_rs) {
        Ok(_) => {
            println!(
                "  {} {}",
                "✅".green(),
                format!("Generated {} (dengan create_router_and_serve)", lib_path.display())
                    .bright_green()
            );
            true
        }
        Err(e) => {
            println!("  {} Gagal membuat src/lib.rs: {}", "⚠️ ".yellow(), e);
            false
        }
    }
}

/// Menambahkan entry `[[bin]] name = "desktop"` ke Cargo.toml proyek user.
/// Tanpa ini, `cargo run --bin desktop` dan `cargo build --bin desktop` selalu gagal.
fn inject_cargo_bin_entry(base: &Path) {
    let cargo_path = base.join("Cargo.toml");
    let Ok(content) = fs::read_to_string(&cargo_path) else {
        return;
    };

    if content.contains("name = \"desktop\"") {
        println!(
            "  {} {}",
            "ℹ️ ".bright_blue(),
            "[[bin]] desktop sudah ada di Cargo.toml — dilewati.".bright_blue()
        );
        return;
    }

    let bin_entry = "\n[[bin]]\nname = \"desktop\"\npath = \"src/bin/desktop.rs\"\n";
    match fs::write(&cargo_path, content + bin_entry) {
        Ok(_) => println!(
            "  {} {}",
            "✅".green(),
            "Injected [[bin]] desktop entry ke Cargo.toml".bright_green()
        ),
        Err(e) => println!("  {} Gagal update Cargo.toml: {}", "⚠️ ".yellow(), e),
    }
}

/// Menambahkan dependensi `wry` dan `tao` ke Cargo.toml proyek user.
fn inject_wry_dependency(base: &Path) {
    let cargo_path = base.join("Cargo.toml");
    let Ok(mut content) = fs::read_to_string(&cargo_path) else {
        return;
    };

    let has_wry = content.contains("wry");
    let has_tao = content.contains("tao");
    if has_wry && has_tao {
        println!(
            "  {} {}",
            "ℹ️ ".bright_blue(),
            "wry & tao dependency sudah ada — dilewati.".bright_blue()
        );
        return;
    }

    let mut insert_block = String::new();
    if !has_wry {
        insert_block.push_str("\nwry = \"0.47\"");
    }
    if !has_tao {
        insert_block.push_str("\ntao = \"0.30\"");
    }

    // Sisipkan tepat setelah baris "[dependencies]"
    content = if let Some(pos) = content.find("[dependencies]") {
        let insert_at = pos + "[dependencies]".len();
        let mut s = content;
        s.insert_str(insert_at, &insert_block);
        s
    } else {
        format!("{}\n[dependencies]{}\n", content, insert_block)
    };

    match fs::write(&cargo_path, content) {
        Ok(_) => println!(
            "  {} {}",
            "✅".green(),
            "Ditambahkan wry/tao ke [dependencies] Cargo.toml".bright_green()
        ),
        Err(e) => println!("  {} Gagal menambahkan wry/tao: {}", "⚠️ ".yellow(), e),
    }
}

fn cargo_needs_desktop_feature(cargo_content: &str) -> bool {
    cargo_content.contains("required-features") && cargo_content.contains("\"desktop\"")
}

pub fn run_desktop(port: u16) {
    if !Path::new("Cargo.toml").exists() {
        println!(
            "{}",
            "❌ Error: This command must be run inside a Pakem project root."
                .red()
                .bold()
        );
        return;
    }

    if !Path::new("desktop.toml").exists() {
        println!(
            "{}",
            "⚠️  desktop.toml not found. Initializing desktop config first..."
                .bright_yellow()
        );
        init_desktop_config(None, 1200, 800);
    }

    // Guard: pastikan [[bin]] desktop sudah ada sebelum memanggil cargo
    let cargo_content = fs::read_to_string("Cargo.toml").unwrap_or_default();
    if !cargo_content.contains("name = \"desktop\"") {
        println!(
            "{}",
            "⚠️  [[bin]] desktop tidak ditemukan di Cargo.toml.\n   Jalankan `canting desktop:init` terlebih dahulu."
                .bright_yellow()
        );
        return;
    }

    println!(
        "{}",
        "🖥️  Starting Pakem Desktop Window...".bright_purple().bold()
    );

    if port > 0 {
        // SAFETY: set_var dipanggil di single-threaded CLI sebelum spawn child process
        unsafe {
            std::env::set_var("PORT", port.to_string());
        }
    }

    let mut args = vec!["run", "--bin", "desktop"];
    if cargo_needs_desktop_feature(&cargo_content) {
        args.extend(["--features", "desktop"]);
    }
    let status = Command::new("cargo").args(&args).status();
    if let Err(e) = status {
        println!("{} Failed to launch desktop app: {}", "❌".red(), e);
    }
}

pub fn build_desktop(release: bool) {
    if !Path::new("Cargo.toml").exists() {
        println!(
            "{}",
            "❌ Error: This command must be run inside a Pakem project root."
                .red()
                .bold()
        );
        return;
    }

    if !Path::new("desktop.toml").exists() {
        println!(
            "{}",
            "⚠️  desktop.toml not found. Initializing desktop config first..."
                .bright_yellow()
        );
        init_desktop_config(None, 1200, 800);
    }

    // Guard: pastikan [[bin]] desktop sudah ada sebelum memanggil cargo
    let cargo_content = fs::read_to_string("Cargo.toml").unwrap_or_default();
    if !cargo_content.contains("name = \"desktop\"") {
        println!(
            "{}",
            "⚠️  [[bin]] desktop tidak ditemukan di Cargo.toml.\n   Jalankan `canting desktop:init` terlebih dahulu."
                .bright_yellow()
        );
        return;
    }

    println!(
        "{}",
        "📦 Compiling Standalone Pakem Desktop Executable..."
            .bright_purple()
            .bold()
    );

    let mut args = vec!["build", "--bin", "desktop"];
    if cargo_needs_desktop_feature(&cargo_content) {
        args.extend(["--features", "desktop"]);
    }
    if release {
        args.push("--release");
    }

    let status = Command::new("cargo").args(&args).status();
    match status {
        Ok(s) if s.success() => {
            let target_sub = if release { "release" } else { "debug" };
            let exe_name = if cfg!(target_os = "windows") {
                "desktop.exe"
            } else {
                "desktop"
            };
            let output_path = format!("target/{}/{}", target_sub, exe_name);

            println!(
                "  {} {}",
                "✅".green(),
                "Standalone Desktop compilation succeeded!".bold()
            );
            println!(
                "  📂 Output executable: {}",
                output_path.bright_green()
            );
            println!("  💡 Single .exe mandiri siap didistribusikan — tidak perlu browser terinstall.");
        }
        Ok(_) => {
            println!("{} Compilation failed.", "❌".red());
        }
        Err(e) => {
            println!("{} Failed to run cargo: {}", "❌".red(), e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_init_desktop_config_creates_files() {
        let temp_dir = std::env::temp_dir().join(format!(
            "pakem_desk_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(temp_dir.join("src")).expect("create src");
        // Sertakan [dependencies] agar injection bisa berjalan dengan benar
        fs::write(
            temp_dir.join("Cargo.toml"),
            "[package]\nname = \"kasir_pos\"\nversion = \"1.0.0\"\n\n[dependencies]\n",
        )
        .unwrap();

        init_desktop_config_at(&temp_dir, Some("Kasir POS Pintar"), 1366, 768);

        // desktop.toml harus ada
        let toml_file = temp_dir.join("desktop.toml");
        assert!(toml_file.exists(), "desktop.toml harus dibuat");
        let toml_content = fs::read_to_string(toml_file).unwrap();
        assert!(toml_content.contains("Kasir POS Pintar"));
        assert!(toml_content.contains("width = 1366"));
        assert!(toml_content.contains("height = 768"));

        // src/bin/desktop.rs harus ada dan berisi wry
        let bin_file = temp_dir.join("src/bin/desktop.rs");
        assert!(bin_file.exists(), "src/bin/desktop.rs harus dibuat");
        let bin_content = fs::read_to_string(&bin_file).unwrap();
        assert!(bin_content.contains("wry"), "desktop.rs harus menggunakan wry");
        assert!(bin_content.contains("kasir_pos"), "lib crate name harus kasir_pos");

        // Cargo.toml harus punya [[bin]] desktop dan wry
        let cargo_content = fs::read_to_string(temp_dir.join("Cargo.toml")).unwrap();
        assert!(
            cargo_content.contains("name = \"desktop\""),
            "[[bin]] desktop harus diinjeksi ke Cargo.toml"
        );
        assert!(
            cargo_content.contains("wry"),
            "wry dependency harus diinjeksi ke Cargo.toml"
        );

        let _ = fs::remove_dir_all(temp_dir);
    }
}
