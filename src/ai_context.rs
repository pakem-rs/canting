use std::fs;
use std::io;
use std::path::Path;

/// Generate universal `AGENTS.md` context instructions for any AI agent (Antigravity, Cline, Windsurf, ChatGPT, etc.)
pub fn generate_agents_md(app_name: &str) -> String {
    format!(
        r#"# 🤖 Pakem Framework — Developer & AI Agent Guidelines ({app_name})

> **Visi Inti Pakem:**  
> *"Pakem Framework — Konvensi Sederhana, Kecepatan Native Rust, Aman untuk Era AI."*

Dokumen ini adalah pedoman mutlak (**Rules & Standards**) bagi seluruh AI Agent (Antigravity, Cursor, Copilot, Claude Code, ChatGPT, dsb.) dan developer yang menulis, mengedit, atau melakukan maintenance kode pada proyek **{app_name}**.

> **Aturan Utama AI:** Selalu utamakan API native, macro, dan helper bawaan Pakem (`req.view(...)`, `PakemResult`, `PakemModel`, `pakem::support::*`, `pakem::fluent::*`, `canting doctor`, `canting manifest --context`). **Jangan** menulis ulang boilerplate manual atau menambah crate eksternal untuk fitur yang sudah disediakan Pakem.

---

## 🏛️ 1. Prinsip Utama Desain Kode

1. **Pakem-First (Zero Boilerplate)**: Sebelum menulis helper sendiri atau menambahkan dependensi baru, selalu cek `pakem::support::*`, `pakem::fluent::*`, dan macro Pakem.
2. **Rust Raw Speed & Safety**: Tokio async runtime, Axum engine, zero-cost abstractions, tanpa `.unwrap()`/`.expect()` di handler publik — gunakan operator `?` dan `PakemResult`.
3. **Batteries-Included**: ORM, Blade view engine, autentikasi, validasi, upload, pagination, WebSocket, scheduler, queue, dan diagnostik (`canting doctor`/`manifest`/`mcp`) sudah terintegrasi.
4. **Atomic Module Layout**: Fitur baru wajib menggunakan pola `src/modules/<feature>/{{mod.rs,dto.rs,controller.rs,service.rs}}` (scaffold cepat via `canting make:module <feature>`).

---

## 🎮 2. Rules Mutlak untuk Controller (`src/modules/<feature>/controller.rs`)

### A. Unified `Request` Bundle & Macro Controller
- ❌ **DILARANG KERAS** menggunakan extractor mentah Axum (`State(state)`, `Path(id)`, `Query(q)`, `Session(s)`, `CsrfToken`, dsb.) di controller aplikasi.
- ✅ **WAJIB** menggunakan satu parameter tunggal `req: Request` (dari `pakem::prelude::*`), atau macro deklaratif `#[controller("/prefix")]` dengan `#[get]`, `#[post]`, `#[put]`, `#[patch]`, `#[delete]`.
- Untuk mode `strict-auth`, setiap handler mutasi (`#[post]`/`#[put]`/`#[patch]`/`#[delete]`) wajib diberi `#[authorize("izin")]`, `#[can("aksi", model)]`, atau `#[public]`.

### B. Standardisasi Return Type (`PakemResult`)
- **Web HTML View & RESTful API JSON** sama-sama **WAJIB** mengembalikan `PakemResult` (alias `Result<Response, AppError>`) agar operator `?` langsung bekerja tanpa `.unwrap_or_default()` maupun `.expect(...)`.
- **Render Blade View** menggunakan `req.view("nama.view").with("kunci", nilai).render().await` (tanpa argumen `req`, **bukan** `View::make(...).render(req)`).
  ```rust
  pub async fn index(req: Request) -> PakemResult {{
      let user = req.user_or_fail()?;
      let (page, per_page) = req.pagination();
      let paginator = Product::paginate(req.db(), page, per_page).await?;

      req.view("products.index")
          .with("title", "Daftar Produk — {app_name}")
          .with("user", user)
          .with("paginator", paginator)
          .render()
          .await
  }}
  ```
- **RESTful API (JSON)** memanfaatkan shortcut bawaan `Request`:
  - `req.ok(data)` ➔ HTTP 200 `{{ "success": true, "data": ... }}`
  - `req.success(data, "Pesan sukses")` ➔ HTTP 200 dengan pesan
  - `req.created_with(data, "Pesan dibuat")` ➔ HTTP 201
  - `req.paginate(paginator)` ➔ HTTP 200 dengan metadata paginasi lengkap
  - `req.not_found("...")`, `req.bad_request("...")`, `req.unauthorized("...")`

### C. Validasi Input & Akses Kontekstual
- **Form Web**: `ValidatedForm<T>` (auto-redirect dengan flash error & old input) atau macro `#[request]`.
- **REST API**: `ValidatedJson<T>` (auto-return HTTP 422 JSON) atau macro `#[request]`.
- **Akses Kontekstual**: `req.db()`, `req.user_or_fail()?`, `req.id_or_fail()?`, `req.query_val("search")`, `req.pagination()`, `req.storage()`, `req.mail()`.
- **Redirect Fluen**: `req.redirect("/products").with_success("Berhasil disimpan!").go().await` (tanpa `&req`).
- **Upload File/Gambar**: `form.store_image(req.storage(), "image", "items", 2, Some((300, 300))).await`.

---

## 🧩 3. Standar Modul Atomik (`src/modules/<feature>/`) & Dual-Method (`pakem::fluent`)

```text
src/modules/<feature>/
├── mod.rs          # Exports & registrasi route
├── dto.rs          # Typed DTO (Metode A) + hybrid #[serde(flatten)] pub extra: JsonMap
├── controller.rs   # Layer HTTP tipis (tanpa struct inline, SQL mentah, atau .unwrap())
└── service.rs      # Logika bisnis, transaksi, dan query database
```

| Situasi | Gunakan | Alasan |
| :--- | :--- | :--- |
| Form / API terprediksi | **Metode A: Typed DTO (`dto.rs`)** | Kontrak compile-time, autocomplete IDE, paling cepat |
| Mayoritas bertipe + field tambahan opsional | **Metode A Hybrid (`#[serde(flatten)] pub extra: JsonMap`)** | Validasi inti ketat + ekstensi fleksibel |
| JSON sangat dinamis / webhook / array bersarang bebas | **Metode B: `PakemData` (`pakem::fluent`)** | Akses dot-path aman tanpa panic; pakai `raw_array()` / `raw_chunks()` untuk array besar |

Alias resmi yang tersedia di `pakem::fluent` / `pakem::prelude::*`: `PakemData`, `JsonValue`, `JsonMap`, `JsonArray`, `JsonContract`, `json_merge`.

---

## 🗄️ 4. Rules untuk Model & ORM (`PakemModel`-First)

1. **Derive Wajib**:
   ```rust
   #[derive(Debug, Serialize, Deserialize, Clone, Default, PakemModel)]
   #[table("products")]
   pub struct Product {{
       pub id: i64,
       pub name: String,
       pub price: f64,
       pub created_at: Option<String>,
       pub updated_at: Option<String>,
       pub deleted_at: Option<String>,
   }}
   ```
2. **Fluent Query Builder & Relasi**:
   ```rust
   let products = Product::query(req.db())
       .where_eq("is_active", true)
       .with("category") // cegah N+1 query
       .order_by("created_at", "DESC")
       .limit(10)
       .get()
       .await?;
   ```
   Relasi 1 baris: `has_many!`, `has_one!`, `belongs_to!`, `belongs_to_many!`.
3. **Zero-Closure Field Chaining (`PakemFields`)**:
   Tambahkan `#[derive(PakemFields)]` pada struct untuk menghasilkan konstanta `{{Model}}Fields` (`Field<T, V>`) yang dapat dipakai bersama `PakemListExt`.
4. **Pengambilan Kolom Dinamis (`Row`)**:
   Saat memakai `req.table(...)` / `tx.table(...)`, gunakan getter `Row` (`row.string("name")?`, `row.text("kode")?`, `row.int("id")?`), **bukan** `row.get("col").and_then(|v| v.as_str()).unwrap_or("").to_string()`.
5. **Service & Transaksi**:
   Pisahkan logika bisnis multi-model ke `service.rs` (atau `#[service]` + `#[transactional]` untuk auto commit/rollback/savepoint).
6. **Seeding & Testing**:
   Gunakan `Model::factory()` dan `Faker` untuk data dummy lokal.

---

## 🧰 5. Helper, Macro & Utility Native Bawaan — Wajib Dipakai!

**DILARANG** menambah crate eksternal atau menulis fungsi/loop manual untuk kebutuhan berikut:

| Kategori | Wajib Gunakan Bawaan Pakem | Hindari |
| :--- | :--- | :--- |
| **Pagination** | `PaginationView`, `Page`, `LengthAwarePaginator`, `CursorPaginator` | Merakit HTML/metadata pagination manual |
| **Date & Time** | `PakemDate`, `PakemDateTime`, `PakemDateStrExt`, `PakemOptionDateStrExt`, `date_id`, `date_short`, `now_wib`, `today_wib`, `parse_date`, `parse_datetime` | Parsing/format tanggal & offset WIB manual |
| **String & Ext** | `PakemStrExt`, `PakemOptionStrExt`, `PakemResultExt`, `PakemF64Ext`, `mask`, `pad_left`, `digits`, `slug`, `limit` | Boilerplate `.map(...).unwrap_or(...)` / regex manual |
| **Collections** | `PakemList`, `PakemListExt`, `distinct_by!`, `group_by!`, `key_by!`, `pluck!`, `sum_by!` | Loop `HashMap`/accumulator manual |
| **Uang & Validasi** | `rupiah`, `thousands`, `terbilang`, `terbilang_rupiah`, `Rules` (`check_nik`, `check_phone_id`) | Format rupiah, terbilang, & validasi NIK/HP manual |
| **Hex & Base64** | `pakem::support::hex::{{encode, decode}}`, `pakem::support::base64::{{encode, decode}}` | Crate `hex`/`base64` atau loop `format!("{{b:02x}}")` |
| **Media & Gambar** | `pakem::support::media::{{data_url, sniff_mime, strip_ole_header}}` | Hardcode data URI / deteksi ekstensi saja |
| **JSON & Fluent** | `pakem::support::json::{{json_encode, json_decode}}`, `pakem::fluent::*` | `.as_str().unwrap_or("")` bertingkat |

---

## 🎨 6. Rules untuk View (Blade Engine — `resources/views/`)

1. File template berekstensi `.blade.rs` di `resources/views/`.
2. **Gaya utama tanpa `$`**: `@foreach(items as item)`, `{{{{ item.name }}}}`, `loop.index`, `loop.first`, `loop.last`, `@if(is_active)`. (Tanda `$` hanya opsional untuk kompatibilitas template lama.)
3. Pewarisan layout: `@extends('layouts.app')`, `@section('content')`, `@yield('content')`.
4. Pipeline filter: `{{{{ nominal | rupiah }}}}`, `{{{{ title | slug | uppercase }}}}`.
5. Form security: setiap `<form method="POST">` **wajib** menyertakan `@csrf`, serta `@method('PUT')` / `@method('DELETE')` untuk update/hapus.

---

## ⚡ 7. Pakem Live (Reactive Server-Driven UI)

- Gunakan direktif `kilat:*`, `wire:*`, atau `live:*` (contoh: `<button wire:click="increment">+</button>`).
- Komponen backend mengimplementasikan trait `PakemLiveComponent`.

---

## 📋 8. Standard Atomic CRUD Blueprint (`canting make:module products`)

```rust
// src/modules/products/controller.rs
use pakem::prelude::*;
use super::dto::CreateProductDto;
use super::service::ProductService;

pub struct ProductController;

impl ProductController {{
    pub async fn index(req: Request) -> PakemResult {{
        let (page, per_page) = req.pagination();
        let paginator = ProductService::paginate(req.db(), page, per_page).await?;
        req.view("products.index")
            .with("title", "Produk")
            .with("paginator", paginator)
            .render()
            .await
    }}

    pub async fn store(req: Request, ValidatedForm(dto): ValidatedForm<CreateProductDto>) -> PakemResult {{
        ProductService::create(req.db(), dto).await?;
        req.redirect("/products").with_success("Produk berhasil ditambahkan!").go().await
    }}

    pub async fn api_index(req: Request) -> PakemResult {{
        let (page, per_page) = req.pagination();
        let paginator = ProductService::paginate(req.db(), page, per_page).await?;
        req.paginate(paginator)
    }}

    pub async fn api_store(req: Request, ValidatedJson(dto): ValidatedJson<CreateProductDto>) -> PakemResult {{
        let saved = ProductService::create(req.db(), dto).await?;
        req.created_with(saved, "Produk berhasil dibuat")
    }}
}}
```

---

## 🚫 9. Larangan Keras (Strict Prohibitions)

1. ❌ **DILARANG** memakai extractor mentah Axum (`State(state)`, `Path(id)`) di controller aplikasi.
2. ❌ **DILARANG** menulis `unwrap()` / `expect()` di handler publik — wajib `?` dan `PakemResult`.
3. ❌ **DILARANG** merakit SQL mentah dengan `format!` — selalu pakai `PakemModel` / `QueryBuilder` / query berparameter.
4. ❌ **DILARANG** memakai pola usang `View::make(...).render(req)` atau `.go(&req)` pada kode baru — gunakan `req.view(...).render().await` dan `.go().await`.
5. ❌ **DILARANG** membuat helper hex/base64/tanggal/json manual bila sudah tersedia di `pakem::support::*` atau `pakem::fluent::*`.

---

## 🛠️ 10. Perintah Toolchain (`canting`)

- `canting serve` / `canting watch` — Jalankan server / hot-reload
- `canting make:module <feature>` — Scaffold modul atomik (`mod.rs`, `dto.rs`, `controller.rs`, `service.rs`)
- `canting make:crud <Model>` — Scaffold CRUD lengkap
- `canting migrate` / `canting db:seed` — Migrasi & seeding database
- `canting doctor` — Diagnostik proyek (read-only)
- `canting manifest --context` — Konteks route/request/slot proyek untuk AI Agent
- `canting mcp` — Server MCP read-only untuk integrasi IDE/AI Agent
- `canting make:ai-context` — Perbarui `AGENTS.md`, `.cursorrules`, `copilot-instructions.md`, dan `CLAUDE.md`

---

## 🛡️ 11. Perlindungan Data, Privasi & AI Governance

1. Patuhi `.aiignore`, `.cursorignore`, dan `.gitignore` (jangan indeks `.env`, `.pem`, `.key`, `.sql`, `storage/`).
2. Jangan gunakan data produksi di lokal — selalu gunakan `Model::factory()` / `Faker`.
3. Gunakan *approval mode* untuk perintah destruktif / migrasi berisiko.
4. Pastikan opsi *training opt-out* aktif pada akun AI; gunakan model lokal (Ollama / LM Studio) untuk logika rahasia.

---

*Pakem Framework: Konvensi sederhana dengan ketelitian canting dan kecepatan native Rust.*
"#,
        app_name = app_name
    )
}

/// Generate `.cursorrules` optimized for Cursor IDE AI Agent and Composer
pub fn generate_cursorrules(app_name: &str) -> String {
    format!(
        r#"# Cursor Rules for Pakem Framework ({app_name})
# Philosophy: "Pakem Framework — Simple Conventions, Native Rust Speed, Safe for the AI Era"

## Core Controller Rules
- ALWAYS use a single parameter for controllers: `req: Request` from `pakem::prelude::*` (or `#[controller]` / `#[get]` / `#[post]` macros).
- NEVER use raw Axum extractors (`State(...)`, `Path(...)`, `Query(...)`, `Form(...)`) in application controllers.
- ALWAYS return `PakemResult` (alias for `Result<Response, AppError>`) for both Web HTML and JSON API handlers.
- Web HTML: render with `req.view("view.name").with("key", val).render().await` (no `View::make(...).render(req)`).
- Redirects: `req.redirect("/path").with_success("...").go().await` (no `&req`).
- REST API: `req.ok(data)`, `req.created_with(data, msg)`, `req.paginate(paginator)`, `req.not_found(msg)`.
- Under `strict-auth`, mutation routes (`#[post]`/`#[put]`/`#[patch]`/`#[delete]`) require `#[authorize(...)]`, `#[can(...)]`, or `#[public]`.

## Atomic Module Layout (`src/modules/<feature>/`)
- Scaffold with `canting make:module <feature>` (`mod.rs`, `dto.rs`, `controller.rs`, `service.rs`).
- Primary: Typed DTO (`dto.rs`) + optional hybrid `#[serde(flatten)] pub extra: JsonMap`.
- Dynamic payloads: `PakemData` (`pakem::fluent`), using `raw_array()` / `raw_chunks()` for large arrays.

## Built-In Helpers & Macros (`pakem::support::*`) — Mandatory Reuse!
- **Pagination**: `PaginationView`, `Page`, `LengthAwarePaginator`, `CursorPaginator`.
- **Date & Time**: `PakemDate`, `PakemDateTime`, `PakemDateStrExt`, `PakemOptionDateStrExt`, `date_id`, `date_short`, `now_wib`, `today_wib`, `parse_date`, `parse_datetime`.
- **String & Ext**: `PakemStrExt`, `PakemOptionStrExt`, `PakemResultExt`, `PakemF64Ext`, `mask`, `pad_left`, `digits`, `slug`, `limit`.
- **Collections**: `PakemList`, `PakemListExt`, `distinct_by!`, `group_by!`, `key_by!`, `pluck!`, `sum_by!`.
- **Money & Validation**: `rupiah`, `thousands`, `terbilang`, `terbilang_rupiah`, `Rules` (`check_nik`, `check_phone_id`).
- **Hex/Base64/Media/JSON**: `pakem::support::hex::{{encode, decode}}`, `pakem::support::base64::{{encode, decode}}`, `pakem::support::media::*`, `pakem::support::json::*`, `pakem::fluent::*`.
- NEVER add external crates or write manual loops for utilities already provided by Pakem.

## Model & ORM Rules
- Entities MUST derive `#[derive(Debug, Serialize, Deserialize, Clone, Default, PakemModel)]` and `#[table("table_name")]`.
- Use `#[derive(PakemFields)]` for zero-closure collection chaining.
- Dynamic `Row`: use `row.string("col")?`, `row.text("col")?`, `row.int("col")?`.
- Eager load with `.with("relation")` to prevent N+1 queries.

## Validation & Blade Views
- Web forms: `ValidatedForm<T>` / `#[request]`. API: `ValidatedJson<T>` / `#[request]`.
- Blade templates (`.blade.rs` in `resources/views/`): prefer Rust-style without `$` (`@foreach(items as item)`, `{{{{ item.name }}}}`, `loop.index`).
- POST forms require `@csrf`. Reactive UI uses `kilat:*`, `wire:*`, `live:*`.

## CLI Commands
- `canting serve` / `canting watch` / `canting tinker`
- `canting make:module <feature>` / `canting make:crud <Name>`
- `canting doctor` / `canting manifest --context` / `canting mcp`
- `canting migrate` / `canting make:ai-context`
"#
    )
}

/// Generate `.github/copilot-instructions.md` for GitHub Copilot Workspace
pub fn generate_copilot_instructions(app_name: &str) -> String {
    format!(
        r#"# GitHub Copilot Instructions for {app_name} (Pakem Framework)

You are an expert Pakem Framework developer. Always prefer Pakem's canonical Rust APIs, macros, and built-in `pakem::support::*` / `pakem::fluent::*` helpers over manual boilerplate or extra crates.

## Architectural Mandates
1. **Controllers & Modules**:
   - Use atomic modules in `src/modules/<feature>/{{mod.rs,dto.rs,controller.rs,service.rs}}` (`canting make:module`).
   - Single signature: `pub async fn handler_name(req: Request) -> PakemResult` (or `#[controller]` / `#[get]` / `#[post]`).
   - Do NOT suggest raw Axum extractors (`State(state)`, `Path(id)`). Use `req.db()`, `req.user_or_fail()?`, `req.id_or_fail()?`, `req.query_val()`, `req.pagination()`.
   - Render views with `req.view("path").with("key", value).render().await`; redirect with `req.redirect("/path").with_success("...").go().await`.
   - API responses: `req.ok(data)`, `req.paginate(paginator)`, `req.created_with(data, msg)`.

2. **Built-In Utilities & Macros (Mandatory Reuse Before Writing Custom Code)**:
   - **Pagination**: `PaginationView`, `Page`, `LengthAwarePaginator`, `CursorPaginator`.
   - **Date & Time**: `PakemDate`, `PakemDateTime`, `PakemDateStrExt`, `PakemOptionDateStrExt`, `date_id`, `date_short`, `now_wib`, `today_wib`, `parse_date`, `parse_datetime`.
   - **String & Ext**: `PakemStrExt`, `PakemOptionStrExt`, `PakemResultExt`, `PakemF64Ext`, `mask`, `pad_left`, `digits`, `slug`, `limit`.
   - **Collections**: `PakemList`, `PakemListExt`, `distinct_by!`, `group_by!`, `key_by!`, `pluck!`, `sum_by!`.
   - **Money & Validation**: `rupiah`, `thousands`, `terbilang`, `terbilang_rupiah`, `Rules` (`check_nik`, `check_phone_id`).
   - **Other**: `pakem::support::hex`, `pakem::support::base64`, `pakem::support::media`, `pakem::support::json`, `pakem::fluent::{{PakemData, JsonValue, JsonMap, JsonArray, JsonContract, json_merge}}`.

3. **Models & Database**:
   - Derive `PakemModel` (and optional `PakemFields` for zero-closure chaining).
   - Fluent queries: `User::query(req.db()).where_eq("is_active", true).with("posts").get().await?`.
   - Dynamic `Row`: use `row.string("col")?` / `row.int("col")?`.

4. **Views**:
   - Blade templates in `resources/views/**/*.blade.rs` using clean syntax without `$` (`@foreach(items as item)`, `{{{{ item.name }}}}`, `loop.index`, `@csrf`).

5. **Safety**:
   - Avoid `unwrap()` / `expect()` in public handlers; use `?` and `AppError`.
   - Never build SQL with `format!`; always use `PakemModel`, `QueryBuilder`, or parameterized queries.
"#
    )
}

/// Generate `CLAUDE.md` for Anthropic Claude Code CLI
pub fn generate_claude_md(app_name: &str) -> String {
    format!(
        r#"# CLAUDE.md — {app_name} (Pakem Framework)

This document guides Claude Code when working in this Pakem repository.

## Commands
- Run server / auto-reload: `canting serve` / `canting watch`
- Interactive REPL shell: `canting tinker`
- Database migrations & seeding: `canting migrate` / `canting db:seed`
- Scaffold atomic module / CRUD: `canting make:module <feature>` / `canting make:crud <ModelName>`
- Diagnostics & AI context: `canting doctor` / `canting manifest --context` / `canting mcp`
- Run tests: `cargo test`

## Architecture & Pakem-First Conventions
- **Atomic Modules**: `src/modules/<feature>/{{mod.rs,dto.rs,controller.rs,service.rs}}` (Typed DTO primary, or `PakemData` for dynamic JSON).
- **Controllers**: Always return `PakemResult` with `req: Request` (or `#[controller]` macros). Render with `req.view("...").render().await` and redirect with `req.redirect("...").go().await`. Never use raw Axum extractors.
- **ORM**: Derive `PakemModel` (and optional `PakemFields`). Use `Model::query(req.db())` with `.with("rel")`. Use `Row` getters (`row.string(...)?.`) for dynamic rows.
- **Built-in Helpers (Mandatory)**:
  - Pagination: `PaginationView`, `Page`, `LengthAwarePaginator`, `CursorPaginator`
  - Date & Time: `PakemDate`, `PakemDateTime`, `PakemDateStrExt`, `PakemOptionDateStrExt`, `date_id`, `date_short`, `now_wib`, `today_wib`, `parse_date`, `parse_datetime`
  - String & Ext: `PakemStrExt`, `PakemOptionStrExt`, `PakemResultExt`, `PakemF64Ext`, `mask`, `pad_left`, `digits`, `slug`, `limit`
  - Collections: `PakemList`, `PakemListExt`, `distinct_by!`, `group_by!`, `key_by!`, `pluck!`, `sum_by!`
  - Money & Validation: `rupiah`, `thousands`, `terbilang`, `terbilang_rupiah`, `Rules` (`check_nik`, `check_phone_id`)
  - Encoding/Media/JSON: `pakem::support::{{hex, base64, media, json}}` and `pakem::fluent::*`
- **Views**: Blade templates in `resources/views/*.blade.rs`, pure Rust-style without `$` (`@foreach(items as item)`, `{{{{ item.name }}}}`).
- **Error Handling**: Use `AppError` and `?` instead of `unwrap()` / `expect()`.
"#
    )
}

/// Scaffold all universal AI context files in the given project base path
pub fn scaffold_ai_context(base: &Path, app_name: &str) -> io::Result<()> {
    // 1. Ensure .github folder exists
    let github_dir = base.join(".github");
    if !github_dir.exists() {
        fs::create_dir_all(&github_dir)?;
    }

    // 2. Write AGENTS.md
    fs::write(base.join("AGENTS.md"), generate_agents_md(app_name))?;

    // 3. Write .cursorrules
    fs::write(base.join(".cursorrules"), generate_cursorrules(app_name))?;

    // 4. Write .github/copilot-instructions.md
    fs::write(
        github_dir.join("copilot-instructions.md"),
        generate_copilot_instructions(app_name),
    )?;

    // 5. Write CLAUDE.md
    fs::write(base.join("CLAUDE.md"), generate_claude_md(app_name))?;

    // 6. Write .aiignore and .cursorignore (Data Protection & AI Governance)
    let ai_ignore_content = r#"# ==============================================================================
# Pakem Framework - AI Context & Training Ignore Policy (.aiignore / .cursorignore)
# Mencegah file rahasia, data pengguna, sertifikat, dan dump database
# terbaca atau terindeks oleh AI Agents (Antigravity, Cursor, Copilot, dll.)
# ==============================================================================

# 1. Environment Secrets & Credentials
.env
.env.*
!.env.example
*.env
*.secret
secrets.*

# 2. Certificates & Private Keys
*.pem
*.key
*.crt
*.pfx
*.p12
*.cer
*.der
id_rsa
id_rsa.pub
*.pub
*.token

# 3. Database Dumps, Backups & Real Customer Data
*.sql
*.dump
*.sqlite
*.sqlite3
*.db
database/dumps/
database/backups/
storage/backups/
backup/
backups/

# 4. Storage Uploads, User Private Data & Logs
storage/logs/
storage/app/private/
storage/app/public/uploads/
storage/cache/
*.log

# 5. Build Artifacts & Compiled Binaries
/target/
*.exe
*.dll
*.so
*.dylib
*.wasm
*.tar.gz
*.zip
"#;
    fs::write(base.join(".aiignore"), ai_ignore_content)?;
    fs::write(base.join(".cursorignore"), ai_ignore_content)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_agents_md_contains_canting_rules_and_crud() {
        let content = generate_agents_md("TokoApp");
        assert!(content.contains("Pakem Framework — Developer & AI Agent Guidelines (TokoApp)"));
        assert!(content.contains("req: Request"));
        assert!(content.contains("PakemModel"));
        assert!(content.contains("PakemFields"));
        assert!(content.contains("Standard Atomic CRUD Blueprint"));
        assert!(content.contains("req.view(\"products.index\")"));
        assert!(content.contains("PakemResult"));
        assert!(content.contains("pakem::support::hex"));
        assert!(content.contains("LengthAwarePaginator"));
        assert!(content.contains("CursorPaginator"));
        assert!(content.contains("today_wib"));
        assert!(content.contains("parse_datetime"));
        assert!(content.contains("distinct_by!"));
        assert!(content.contains("sum_by!"));
        assert!(content.contains("terbilang_rupiah"));
        assert!(content.contains("check_nik"));
        assert!(content.contains("check_phone_id"));
        assert!(content.contains("src/modules/<feature>/"));
        assert!(content.contains("PakemData"));
        assert!(content.contains("req.paginate"));
        assert!(content.contains("DILARANG KERAS"));
        assert!(!content.contains("View::make(\"dashboard.index\")"));
        assert!(!content.contains(".go(&req).await"));
    }

    #[test]
    fn test_generate_cursorrules_contains_rules() {
        let content = generate_cursorrules("TokoApp");
        assert!(content.contains("Cursor Rules for Pakem Framework (TokoApp)"));
        assert!(content.contains("ALWAYS use a single parameter for controllers: `req: Request`"));
        assert!(content.contains("NEVER use raw Axum extractors"));
    }

    #[test]
    fn test_generate_copilot_instructions_contains_mandates() {
        let content = generate_copilot_instructions("TokoApp");
        assert!(content.contains("GitHub Copilot Instructions for TokoApp (Pakem Framework)"));
        assert!(content.contains("Do NOT suggest raw Axum extractors"));
    }

    #[test]
    fn test_generate_claude_md_contains_commands_and_conventions() {
        let content = generate_claude_md("TokoApp");
        assert!(content.contains("CLAUDE.md — TokoApp (Pakem Framework)"));
        assert!(content.contains("canting serve"));
        assert!(content.contains("canting tinker"));
        assert!(content.contains("canting make:crud"));
    }

    #[test]
    fn test_scaffold_ai_context_creates_all_files() {
        let temp_dir = std::env::temp_dir().join(format!("canting_ai_test_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(&temp_dir).expect("Failed to create temp dir");

        let res = scaffold_ai_context(&temp_dir, "TestApp");
        assert!(res.is_ok());

        assert!(temp_dir.join("AGENTS.md").exists());
        assert!(temp_dir.join(".cursorrules").exists());
        assert!(temp_dir.join(".github/copilot-instructions.md").exists());
        assert!(temp_dir.join("CLAUDE.md").exists());
        assert!(temp_dir.join(".aiignore").exists());
        assert!(temp_dir.join(".cursorignore").exists());

        let agents = fs::read_to_string(temp_dir.join("AGENTS.md")).unwrap();
        assert!(agents.contains("TestApp"));

        // Clean up
        let _ = fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_skeleton_includes_ai_context() {
        let temp_dir = std::env::temp_dir().join(format!("canting_skel_test_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(&temp_dir).expect("Failed to create temp dir");

        crate::skeleton::create_full_skeleton(&temp_dir, "SkelApp", "sqlite");

        assert!(temp_dir.join("Cargo.toml").exists());
        assert!(temp_dir.join(".gitignore").exists());
        assert!(temp_dir.join(".aiignore").exists());
        assert!(temp_dir.join(".cursorignore").exists());
        assert!(temp_dir.join("AGENTS.md").exists());
        assert!(temp_dir.join(".cursorrules").exists());
        assert!(temp_dir.join(".github/copilot-instructions.md").exists());
        assert!(temp_dir.join("CLAUDE.md").exists());

        // Clean up
        let _ = fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_generate_ai_context_command() {
        let temp_dir = std::env::temp_dir().join(format!("canting_ctx_cmd_test_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(temp_dir.join("src/app")).expect("Failed to create src/app");
        fs::write(temp_dir.join("Cargo.toml"), "[package]\nname = \"test_ctx_app\"\nversion = \"0.1.0\"\n").unwrap();

        crate::generator::generate_ai_context_at(&temp_dir, "all", true);

        assert!(temp_dir.join("AGENTS.md").exists());
        assert!(temp_dir.join(".cursorrules").exists());
        assert!(temp_dir.join(".github/copilot-instructions.md").exists());
        assert!(temp_dir.join("CLAUDE.md").exists());

        let agents_content = fs::read_to_string(temp_dir.join("AGENTS.md")).unwrap();
        assert!(agents_content.contains("test_ctx_app"));

        let _ = fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_generate_ai_skill_creates_schemas_and_stubs() {
        let temp_dir = std::env::temp_dir().join(format!("canting_skill_test_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(temp_dir.join("src/app")).expect("Failed to create src/app");
        fs::write(temp_dir.join("Cargo.toml"), "[package]\nname = \"test_skill_app\"\nversion = \"0.1.0\"\n").unwrap();

        let fields = vec!["keyword:string".to_string(), "limit:i64".to_string()];
        crate::generator::generate_ai_skill_at(&temp_dir, "SearchProducts", &fields, "all");

        assert!(temp_dir.join("app/ai/tools/search_products.json").exists());
        assert!(temp_dir.join("app/ai/skills/search_products/SKILL.md").exists());
        assert!(temp_dir.join("src/app/services/ai/search_products_tool.rs").exists());

        let json_content = fs::read_to_string(temp_dir.join("app/ai/tools/search_products.json")).unwrap();
        assert!(json_content.contains("openai_tool"));
        assert!(json_content.contains("gemini_declaration"));
        assert!(json_content.contains("claude_tool"));

        let rust_code = fs::read_to_string(temp_dir.join("src/app/services/ai/search_products_tool.rs")).unwrap();
        assert!(rust_code.contains("pub struct SearchProductsInput"));
        assert!(rust_code.contains("pub keyword: String"));
        assert!(rust_code.contains("pub limit: i64"));
        assert!(rust_code.contains("SearchProductsTool"));

        let _ = fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_generate_ai_skill_reverse_engineer() {
        let temp_dir = std::env::temp_dir().join(format!("canting_rev_test_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(temp_dir.join("src/app")).expect("Failed to create src/app");
        fs::write(temp_dir.join("Cargo.toml"), "[package]\nname = \"test_rev_app\"\nversion = \"0.1.0\"\n").unwrap();

        crate::generator::generate_ai_skill_at(&temp_dir, "ReverseEngineer", &[], "all");

        assert!(temp_dir.join("app/ai/tools/reverse_engineer.json").exists());
        assert!(temp_dir.join("app/ai/skills/reverse_engineer/SKILL.md").exists());
        assert!(temp_dir.join("src/app/services/ai/reverse_engineer_tool.rs").exists());

        let skill_doc = fs::read_to_string(temp_dir.join("app/ai/skills/reverse_engineer/SKILL.md")).unwrap();
        assert!(skill_doc.contains("Reverse Engineer"));
        assert!(skill_doc.contains("Pakem Live"));
        assert!(skill_doc.contains("Tailwind"));

        let rust_code = fs::read_to_string(temp_dir.join("src/app/services/ai/reverse_engineer_tool.rs")).unwrap();
        assert!(rust_code.contains("ReverseEngineerInput"));
        assert!(rust_code.contains("ReverseEngineerTool"));

        let _ = fs::remove_dir_all(temp_dir);
    }
}
