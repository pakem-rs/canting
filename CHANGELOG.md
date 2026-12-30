# 📝 Changelog — `canting`

Semua perubahan penting pada perkakas CLI **Canting** (`canting`) didokumentasikan di dalam berkas ini.

Format pencatatan mengacu pada [Keep a Changelog](https://keepachangelog.com/en/1.0.0/) dan mengikuti standar [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [1.11.2] - 2026-12-31

### ✨ Pembaruan Standar AI Context (`AGENTS.md`, `.cursorrules`, `copilot-instructions.md`, `CLAUDE.md`)
- **Modernisasi `src/ai_context.rs`**:
  - Mengganti pola usang (`impl IntoResponse`, `View::make(...).render(req)`, `.go(&req)`, `.expect(...)`, `$item`) ke standar modern Pakem (`PakemResult`, `req.view(...).render().await`, `.go().await`, `req.user_or_fail()?`, Blade tanpa `$`, dan `#[controller]` / `#[authorize]` / `#[can]` / `#[public]`).
  - Menambahkan standar modul atomik `src/modules/<feature>/{mod.rs,dto.rs,controller.rs,service.rs}`, Dual-Method (`Typed DTO` / `PakemData`), `#[derive(PakemFields)]`, getter `Row`, serta daftar CLI modern (`canting make:module`, `canting doctor`, `canting manifest --context`, `canting mcp`).
  - Menetapkan penggunaan wajib helper/macro bawaan Pakem: Pagination (`PaginationView`, `Page`, `LengthAwarePaginator`, `CursorPaginator`), Date & Time (`PakemDate`, `PakemDateTime`, `PakemDateStrExt`, `PakemOptionDateStrExt`, `date_id`, `date_short`, `now_wib`, `today_wib`, `parse_date`, `parse_datetime`), String & Ext (`PakemStrExt`, `PakemOptionStrExt`, `PakemResultExt`, `PakemF64Ext`, `mask`, `pad_left`, `digits`, `slug`, `limit`), Collections (`PakemList`, `PakemListExt`, `distinct_by!`, `group_by!`, `key_by!`, `pluck!`, `sum_by!`), Uang & Validasi (`rupiah`, `thousands`, `terbilang`, `terbilang_rupiah`, `Rules` termasuk `check_nik`, `check_phone_id`), serta `pakem::support::{hex, base64, media, json}`.

---

## [1.11.1] - 2026-12-30

### 🐛 Perbaikan `.env` Saat `canting new`
- **Fallback `.env.example` di `apply_db_config_to_project` (`src/skeleton.rs`)**:
  - Menyalin `.env.example` ke `.env` terlebih dahulu ketika hasil clone starter belum memiliki `.env` (termasuk untuk pilihan `sqlite`), sehingga seluruh kunci konfigurasi (`APP_*`, `AUTH_*`, `MONITOR_*`, `LOG_*`, `SESSION_*`, `JWT_*`, dll.) tetap utuh saat konfigurasi `DB_*` disisipkan.
  - Menambahkan fallback membaca `.env.example` bila `.env` belum ada atau kosong serta unit test regresi `test_apply_db_config_copies_env_example_when_env_missing`.

---

## [1.11.0] - 2026-12-30

### ✨ Pemangkasan Dependensi & Dispatcher Tipis `canting-thin`
- **Pemangkasan `pakem` Default (`Cargo.toml`, `src/lib.rs`)**:
  - Mengubah `pakem` menjadi `default-features = false, features = ["blade", "sqlite", "postgres", "mysql", "tinker", "wasm"]` (menghapus `media`, `monitor`, `echo`, `scheduler`, `backup`, `socialite`, `compression` → turun dari 520 menjadi 439 crate pada mode penuh).
  - Menjadikan `pakem`, `sqlx`, `tokio`, `rustyline`, `syn`, dan `proc-macro2` opsional di balik feature `legacy-all`.
- **Dispatcher Tipis (`src/dispatcher.rs`, `src/bin/canting_thin.rs`)**:
  - Menambahkan `canting::dispatcher` dan binary `canting-thin` (**190 crate unik**, turun **63%** dari 520 crate) yang meneruskan perintah proyek ke binary `pakem` lokal dengan `stdin`/`stdout`/`stderr` murni (`inherit`).

---

## [1.10.0] - 2026-12-29

### ✨ `canting manifest` Context Flags & Auto-Detect Driver `.env` di `canting serve`
- **Perluasan `canting manifest` (`src/manifest.rs`, `src/main.rs`)**:
  - Menambahkan flag opsional backward-compatible (`schema_version = 1`): `--with-stability`, `--with-doctor`, `--with-changelog`, serta `--format markdown` / alias `--context`.
  - Menambahkan peringatan & field `routes_note` saat `routes == []` (registrasi manual via `Router::new().get(...)`), serta stack `8 MiB` pada `fn main()` untuk mencegah stack overflow CLI debug di Windows.
- **Auto-Detect Driver `.env` (`src/generator.rs`)**:
  - `canting serve` dan `canting watch` otomatis mendeteksi `DB_CONNECTION` / `DATABASE_URL` dari `.env` untuk melewati driver DB yang tidak dipakai bila `default` di `Cargo.toml` memuat banyak driver.
- **MSRV & Sinkronisasi (`Cargo.toml`, `README.md`)**:
  - Menetapkan `rust-version = "1.85"`, membersihkan identitas CLI ke terminologi mandiri Pakem, dan menyinkronkan dependensi `pakem` ke `1.14.0`.

---

## [1.9.0] - 2026-12-25

### ✨ Generator Modul Atomik (`canting make:module`)
- **CLI Generator (`src/module_gen.rs`, `src/lib.rs`, `src/main.rs`)**:
  - Menambahkan `canting make:module <feature> [--mode dto|dynamic] [--force]` untuk menghasilkan struktur `src/modules/<feature>/{mod.rs,dto.rs,controller.rs,service.rs}` dengan komentar rustdoc dwibahasa (Indonesia + English).
  - Mendukung `--mode dto` (Metode A: Typed DTO + Hybrid `JsonMap`) dan `--mode dynamic` (Metode B: `PakemData` + `raw_chunks`), serta menolak menimpa file yang ada tanpa `--force`.
- **Sinkronisasi Starter (`src/skeleton.rs`, `Cargo.toml`)**:
  - Memperbarui dependensi `pakem` ke `1.13.0`.

---

## [1.8.0] - 2026-12-23

### ✨ Phase 12 — `canting assets build` & Validator `compat.toml` / `testing` Leak
- **Pure-Rust Asset Pipeline (`canting assets build`, `src/assets.rs`)**:
  - Menambahkan `canting assets build [--in] [--out] [--manifest] [--prefix] [--clean]` (SHA-256 12-hex, SRI `sha384-`, penulisan atomik `pakem-assets.json` dengan `kind: "pakem-asset-manifest"`, skip dotfile/`.rs`/`.toml`/`.map`/`node_modules`, symlink escape guard).
- **Doctor Compat & Guard Checks (`src/doctor/checks.rs`)**:
  - Menambahkan `validate_compat_toml` (`kind = "pakem-compat-matrix"`), `check_testing_feature_leak` (`DOC-E005`), dan `check_asset_manifest` (`DOC-E008`/`DOC-W008`).
- **Sinkronisasi Starter (`src/skeleton.rs`, `Cargo.toml`)**:
  - Memperbarui dependensi `pakem` ke `1.12.0`.

---

## [1.7.1] - 2026-12-22

### 🐛 Perbaikan Issue #28 — Sinyal Env Var & Verifikasi Output `canting manifest`
- **Manifest Export Reliability (`src/manifest.rs`)**:
  - Meneruskan env var `PAKEM_EXPORT_MANIFEST`, `PAKEM_EXPORT_FORMAT`, dan `PAKEM_EXPORT_PRETTY` ke `cargo run --features pakem/manifest` serta memvalidasi keberadaan file output sebelum melaporkan sukses.
- **Sinkronisasi Starter (`src/skeleton.rs`, `Cargo.toml`)**:
  - Memperbarui dependensi `pakem` ke `1.11.2`.

---

## [1.7.0] - 2026-12-22

### ✨ `canting doctor` & Read-Only `canting mcp` Stdio Server
- **Diagnostik Read-Only (`canting doctor`, `src/doctor/`)**:
  - Menambahkan `canting doctor` (`--path`, `--format human|compact|json`, `--strict`, `--skip`, `--manifest`) dengan 7 pemeriksaan *read-only* (`cargo`, `env`, `blade`, `manifest`, `i18n`, `safety`, `flow`) serta redaksi nilai `.env` agar rahasia tidak pernah bocor.
- **Read-Only MCP Stdio Server (`canting mcp`, `src/mcp/`)**:
  - Menambahkan server JSON-RPC 2.0 `canting mcp` (`--root`, `--manifest`, `--max-output-bytes`, `--check-config`) lengkap dengan `SafeProjectRoot`, denylist file sensitif, cache manifest berbasis `Arc`/`RwLock` yang *mtime-aware*, 7 tool *read-only* (`pakem_status`, `pakem_list_routes`, `pakem_describe_route`, `pakem_list_requests`, `pakem_describe_request`, `pakem_list_slots`, `pakem_doctor`), dan 3 resource (`pakem://manifest/summary`, `pakem://manifest/json`, `pakem://doctor/latest`).
- **Sinkronisasi Starter (`src/skeleton.rs`, `Cargo.toml`)**:
  - Memperbarui dependensi `pakem` ke `1.11.1`.

---

## [1.6.0] - 2026-12-21

### ✨ Subcommand `canting manifest` & Sinkronisasi Starter ke `pakem v1.10.0`
- **Subcommand `canting manifest` (`src/manifest.rs`, `src/main.rs`)**:
  - Menambahkan `canting manifest` (`--out`, `--format json|md`, `--pretty`) dengan validasi path relatif aman di dalam proyek untuk mengekspor `pakem-manifest.json` atau `pakem-manifest.md`.
- **Sinkronisasi `canting new` (`src/skeleton.rs`, `Cargo.toml`)**:
  - Memperbarui dependensi `pakem` ke `1.10.0`.

---

## [1.5.2] - 2026-12-20

### 🔄 Sinkronisasi Starter ke `pakem v1.9.1` (Fix #26 & #27)
- Memperbarui template `canting new` (`src/skeleton.rs`) ke `pakem = "1.9.1"`.

---

## [1.5.1] - 2026-12-19

### 🔄 Sinkronisasi Starter `canting new` ke `pakem v1.9.0` (Phase 10b)
- **Update Versi Starter (`src/skeleton.rs`)**:
  - Menyelaraskan dependensi starter `pakem` pada template `canting new` ke `pakem = "1.9.0"` (mengikuti rilis Phase 10b).

---

## [1.5.0] - 2026-12-14

### ✨ Phase 10 — `canting lint` (`L012`–`L017`), `env:sync`, `number:seed`, & Tooling Ergonomi
- **Aturan `canting lint` `L012`–`L017` (`src/linter.rs`)**:
  - Menambahkan 6 aturan AST `Severity::Info` untuk mendeteksi pola manual (ekstraksi digit `L012`, `.get().and_then(|v| v.as_str())` `L013`, `format!("%...%")` bersama `where_raw` `L014`, `.split('/').collect()` `L015`, loop `for` pencari max `L016`, serta ≥ 3 `.clone().into()` di `where_raw` `L017`) dan menyarankan helper Phase 10.
- **`canting number:seed` (`src/number_seed.rs`)**:
  - Subperintah baru `canting number:seed <name> --from=<tabel.kolom> --scope=<scope> [--yes]` untuk mengisi nilai awal `pakem_sequences` dari data tabel lama secara aman dengan konfirmasi interaktif.
- **`canting env:sync` (`src/env_sync.rs`)**:
  - Mencocokkan konstanta `.env` standar Pakem dan menambahkan kekurangannya secara idempoten ke `.env.example` (atau `.env` lewat `--write-env`) tanpa menimpa nilai lama.
- **`canting serve` & `canting watch` Dinamis (`src/main.rs`, `src/generator.rs`)**:
  - Menambahkan flag `--host` dan `--port` (`APP_HOST` / `APP_PORT`).
- **`canting clean` untuk Crate Internal & Konfirmasi `cargo-sweep` (`src/generator.rs`)**:
  - Cukup memeriksa keberadaan `Cargo.toml` agar dapat dipakai di seluruh crate internal, ditambah prompt interaktif `(Y/N)` saat `cargo-sweep` belum terpasang.
- **Desktop Engine (`src/desktop.rs`)**:
  - `desktop:init` otomatis membuat `src/lib.rs` (`create_router_and_serve` memanggil `serve_listener`), diperbarui ke `wry 0.47` + `tao 0.30`, dan `desktop:run`/`desktop:build` otomatis meneruskan `--features desktop`.
- **Dependensi**: Memperbarui `pakem` ke `1.8.0`.

---

## [1.4.1] - 2026-12-14

### ⚡ Optimasi Ukuran `target/` Starter (`canting new`) & Perbaikan Feature Forwarding (`src/skeleton.rs`)
- **Profil Dev Ramping (`[profile.dev]` & `[profile.dev.package."*"]`)**:
  - Menambahkan `debug = "line-tables-only"` pada crate aplikasi dan `opt-level = 1` + `debug = 0` pada seluruh crate dependency di template `Cargo.toml`, memangkas ukuran `target/` awal dari 3–8 GB menjadi ~1,26 GB.
- **Dependensi Modular & Feature Forwarding**:
  - Memperbarui template `Cargo.toml` ke `edition = "2024"`, `pakem = { version = "1.6.5", default-features = false, features = ["api", "blade", "storage"] }`, `tokio` ramping (`rt-multi-thread`, `macros`, `signal`), `axum 0.8`, `dotenvy 0.15`, dan meneruskan `sqlite`/`postgres`/`mysql`/`mssql`/`fullstack` ke `pakem/*`.
  - Memperbaiki normalisasi driver `mssql` / `sqlsrv` / `sqlserver` di `create_full_skeleton`.

---

## [1.4.0] - 2026-12-12

### ✨ Phase 9 — `canting lint`, `canting check`, & Generator Bersih
- **`canting lint` (`src/linter.rs`)**:
  - Penegak Piagam Kesederhanaan Pakem berbasis AST `syn` dengan 11 aturan (`L001`–`L011`), pengecualian folder `core/` & `generated/`, komentar `// pakem:izinkan(KODE) alasan`, dan konfigurasi per aturan lewat `canting.toml` (`[lint]`).
- **`canting check` (`src/checker.rs`)**:
  - Membungkus `cargo check --message-format=json` untuk menerjemahkan kode error Rust umum (`E0382`, `E0308`, `E0277`, `E0599`, `E0425`, `E0433`, `E0499`, `E0502`, `E0106`) ke bahasa Indonesia sambil menjaga kode tak dikenal apa adanya.
- **Generator Phase 9 (`src/generator.rs`, `src/main.rs`)**:
  - Menambahkan subperintah `make:request`, `make:filter`, `make:service`, `make:middleware`, serta generator CRUD bersih `generate_clean_crud_at` yang lolos `canting lint` tanpa peringatan.
- **Dependensi**: Memperbarui `pakem` ke `1.7.0`.

---

## [1.3.2] - 2026-12-11

### ✨ Pemetaan Tipe `clone:db` & `CodeGenerator` Model Bertipe (Phase 8)
- **`map_sql_type_to_rust` (`src/cloner/introspector.rs`)**:
  - Memetakan `BIGINT UNSIGNED` → `u64`, `INT UNSIGNED` → `u32`, `TINYINT(1)`/`BOOLEAN`/`BIT` → `bool`, `DECIMAL`/`NUMERIC`/`MONEY` → `Decimal`, `DATE` → `NaiveDate`, `DATETIME`/`TIMESTAMP` → `NaiveDateTime`, `TIMESTAMPTZ`/`DATETIMEOFFSET` → `DateTime<Utc>`, `TIME` → `String`, `JSON`/`JSONB` → `serde_json::Value`, `BLOB`/`BYTEA`/`VARBINARY`/`IMAGE` → `Vec<u8>`.
- **`CodeGenerator::generate_model` (`src/cloner/codegen.rs`)**:
  - Menambahkan `#[primary_key]`, `#[pakem(lazy)]` untuk kolom `Vec<u8>`, serta import `chrono::{DateTime, NaiveDate, NaiveDateTime, Utc}` otomatis.

---

## [1.3.1] - 2026-12-09

### ⚡ Dukungan `canting switch lite` & Sinkronisasi `pakem` `1.5.1`
- **`canting switch lite` (`src/switcher.rs`)**: Menambahkan mode `PakemMode::Lite` untuk beralih ke preset minimal `pakem` (`default-features = false, features = ["lite"]`).
- **Dependensi**: Memperbarui `pakem` ke `1.5.1`.

---

## [1.3.0] - 2026-12-09

### ✨ Sinkronisasi Versi Terbaru `pakem` (`--latest`) & `canting upgrade`
- **`canting update --latest` (`src/main.rs`, `src/upgrader.rs`)**:
  - Menambahkan flag `--latest` pada `canting update` untuk memeriksa `max_version` terbaru `pakem` di `crates.io` dan memperbarui entri `pakem` di `Cargo.toml` proyek lokal secara otomatis (mendukung format string maupun inline table serta mode `--dry-run`).
- **`canting upgrade`**:
  - Otomatis menyinkronkan `Cargo.toml` proyek Pakem lokal ke rilis `pakem` terbaru saat dijalankan di dalam folder proyek.
- **Pengujian**: Menambahkan unit test `test_sync_pakem_version_simple_and_table`.
- **Dependensi**: Memperbarui `pakem` ke `1.5.0`.

---

## [1.2.0] - 2026-12-04

### 🧹 Pembersihan CLI Cloner & Penyelarasan Generator
- **Hapus `clone:laravel` & `clone:ci`**: Menghapus subcommand `clone:laravel` dan `clone:ci` dari CLI serta modul `cloner/mod.rs`, menyisakan `canting clone:db` dan `canting clone:api`.
- **Penyelarasan `generate_auth()` & `build_crud_controller()`**:
  - `generate_auth()` kini memakai `req: Request -> impl IntoResponse`, `View::make(...)`, dan `req.redirect(...).go(req).await` (bebas `State(state)`).
  - `build_crud_controller()` kini memakai `PakemResult`, `Model::query(req.db())` (Eloquent-first), `req.id_or_fail()?`, dan `.or_404(...)?` tanpa menyembunyikan error database.
- **Dependensi**: Memperbarui `pakem` ke `1.3.0`.

---

## [1.1.4] - 2026-12-03

### 🎛️ `canting switch` (`api`/`fullstack`) & Mini Monitor Widget
- **Command `canting switch <api|fullstack>`**: Menambahkan subcommand baru untuk berpindah dengan cepat antara mode `api` (ringan, binary kecil, compile cepat; otomatis mendeteksi `DB_CONNECTION` dari `.env` atau via `--db`/`--extra`) dan mode `fullstack` (baterai lengkap).
- **Widget Mini Monitor di Skeleton**: Template `welcome.blade.rs` dan `.env.example` pada `canting new` kini menyertakan widget live **System Health & Mini WAF Monitor** (`/_pakem/monitor`) serta konfigurasi `MONITOR_ENABLED=true`, `WAF_MODE=monitor`, `MONITOR_ROLES=developer,admin,superadmin`.
- **Dependensi**: Memperbarui `pakem` ke `1.2.4`.

---

## [1.1.3] - 2026-12-03

### ⚙️ Sinkronisasi `.env`, Auto-Generate Key & `storage:link`
- **Sinkronisasi `.env` & Auto-Generate Key**: `canting new` kini menyertakan `APP_TIMEZONE=Asia/Jakarta`, `APP_LOCALE=id`, `AUTH_TRI_LAYER=false` (default full Bcrypt), dan `AUTH_BCRYPT_COST=12`, serta otomatis men-generate `APP_KEY` dan `JWT_SECRET` acak di file `.env`.
- **Command `canting storage:link`**: Menambahkan subcommand `canting storage:link` serta auto-linking best-effort `public/storage` -> `storage/app/public` saat membuat proyek baru (symlink Unix & symlink/NTFS junction Windows), sekaligus mengabaikan `public/storage` di `.gitignore`.
- **Dependensi**: Memperbarui `pakem` ke `1.2.3`.

---

## [1.1.2] - 2026-12-03

### 🚀 Scaffolding Deployment VPS (`deploy:init`) & Penyelarasan Filosofi PAKEM
- Menambahkan subcommand `canting deploy:init [name] [--port 8000]` untuk menghasilkan template runner VPS internal (`deploy/<name>.service` systemd unit, `deploy/nginx.conf`, `deploy/deploy.sh`, dan `deploy/.env.production.example`).
- Memperbarui dependensi `pakem` ke `1.2.2` serta menyelaraskan `README.md` dengan filosofi PAKEM (*Productivity · Performance · Safety · Simplicity*) dan identitas *Canting*.

---

## [1.1.1] - 2026-12-01

### ⚡ Fase P6 — Pembaruan Template `make:model` & `make:crud` (ORM Native & Typed Columns)
- `make:model` kini menghasilkan atribut `#[pakem(table = "...", naming = "snake_plural")]` beserta contoh penggunaan `Model::native(req.db()).order_col(Model::ID.desc())` dan kolom `deleted_at` di migrasi awal.
- `make:crud` (`build_crud_controller`) diperbarui agar mengikuti standar `AGENTS.md` (`req: Request`, `impl IntoResponse`, `View::make(...).render(req).await`) serta memakai `Model::native(req.db())` + `Model::ID.desc()`.

---

## [1.1.0] - 2026-11-30

### 🖥️ Fix Kritis: `desktop:init`, `desktop:run`, `desktop:build` — Native WebView dengan `wry`

#### 🔴 Bug yang Diperbaiki

- **[Critical] `desktop:init` tidak inject `[[bin]]` ke `Cargo.toml` user** — Root cause utama
  mengapa `canting desktop:run` dan `canting desktop:build` selalu gagal dengan error
  `"no bin target named desktop"`. Sekarang `desktop:init` secara otomatis menyuntikkan
  entry `[[bin]] name = "desktop"` ke `Cargo.toml` proyek user.

- **[Critical] `src/bin/desktop.rs` yang di-generate berisi `cargo run` rekursif** —
  Binary `desktop` lama memanggil `cargo run --bin <app>` dari dalam proses yang sendiri
  sudah di-jalankan `cargo run`, menyebabkan deadlock dan kegagalan startup.
  Sekarang server Axum di-spawn langsung di OS thread terpisah menggunakan Tokio runtime
  mandiri — tanpa cargo di dalam cargo.

- **[Critical] Port race condition** — Listener ephemeral di-`drop()` sebelum child process
  sempat bind, membuat OS bebas memberikan port tersebut ke proses lain. Sekarang listener
  yang sudah di-bind diserahkan langsung ke Axum server (via `tokio::net::TcpListener::from_std`)
  tanpa pernah di-drop.

- **[Major] "Native WebView" palsu** — Implementasi lama hanya membuka URL di browser default
  (`cmd /c start <url>`) bukan native window. Sekarang menggunakan crate `wry` (by Tauri team)
  yang menghasilkan native WebView window: **WebView2** di Windows, **WKWebView** di macOS,
  dan **WebKitGTK** di Linux.

- **[Minor] Typo alias `desktop:ini`** — Ditambahkan alias `desktop:ini` agar toleran terhadap
  typo umum (tanpa `t` di akhir).

#### ✅ Perubahan Baru

- `desktop:init` sekarang otomatis:
  1. Membuat `desktop.toml` (konfigurasi window)
  2. Membuat `src/bin/desktop.rs` yang benar (wry-based, monolithic, tanpa cargo rekursif)
  3. Menyuntikkan `[[bin]] name = "desktop"` ke `Cargo.toml`
  4. Menyuntikkan `wry = "0.47"` ke `[dependencies]` di `Cargo.toml`

- Output `desktop:init` kini menampilkan panduan `create_router_and_serve()` yang perlu
  ditambahkan developer ke `src/lib.rs` agar binary desktop bisa memanggil server Axum.

- Guard check di `desktop:run` dan `desktop:build`: mendeteksi bila `desktop:init` belum
  dijalankan dan memberikan pesan error yang informatif, bukan langsung crash.

- Unit test `test_init_desktop_config_creates_files` diperbarui untuk memverifikasi:
  - `desktop.toml` terbuat dengan nilai yang benar
  - `src/bin/desktop.rs` menggunakan `wry` dan lib crate name yang benar
  - `Cargo.toml` mendapat entry `[[bin]] desktop` dan dependensi `wry`

---

## [1.0.6] - 2026-11-28

### 📦 Sinkronisasi `pakem v1.0.6` & Dokumentasi
- Memperbarui dependensi inti ke `pakem = "1.0.6"` (terhubung ke `pakem-derive = "1.0.5"` dan `wasmi 2.0.3`).
- Menambahkan logo resmi Pakem Canting SVG dan memperbarui panduan `README.md` (`Rust 2024`, `canting update`, URL `pakem-rs/canting`).

---

## [1.0.5] - 2026-11-27

### ⚡ Interactive Toolchain Upgrade & Dependency Updater
- **Penyempurnaan `canting upgrade` (CLI Self-Update)**:
  - Header visual elegan dengan informasi status versi saat ini, target rilis, dan sumber instalasi.
  - Streaming progress real-time yang menampilkan proses pengunduhan crate (`⬇ Downloading <crate>`), kompilasi unit (`⚙ Building`), dan linking binary.
  - Ringkasan statistik akhir dalam kotak status visual: total crate diunduh, unit yang dikompilasi, dan durasi eksekusi dalam detik.
- **Penyempurnaan `canting update` (Modern Composer-like UX)**:
  - Tampilan visual pembaruan dependensi ala `composer update`: `↑ Upgrading <pkg> vA ➜ vB`, `+ Installing`, `- Removing`, dan `↓ Downgrading`.
  - Box ringkasan lockfile: jumlah paket yang di-upgrade, diinstal baru, dan dihapus.
  - Daftar rincian 12 paket utama yang di-upgrade dengan visual panah modern `➜`.
  - Dukungan filter `--dry-run`, `--pakem-only`, dan pembaruan spesifik package (`canting update <pkg>`).

### 🦀 Rust 2024 Edition & Axum 0.8 Stack
- Migrasi manifest ke Rust 2024 Edition (`edition = "2024"`).
- Sinkronisasi dependensi dan integrasi runtime web Axum 0.8.
- Pembersihan tag author personal dari manifest Cargo.

---

## [1.0.4] - 2026-11-26

### 🔑 Application Key Generator (`canting key:generate`)
- Menambahkan perintah `canting key:generate` (alias: `pakem key:generate`) untuk membuat `APP_KEY` 256-bit berbasis CSPRNG.
- Flag `--show`, `--force`, `--env <path>`, dan `--jwt` untuk sinkronisasi `JWT_SECRET`.
- Auto-generate `APP_KEY` saat scaffolding proyek baru (`canting new`).
