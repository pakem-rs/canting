use clap::{Parser, Subcommand};
use colored::*;
use indicatif::{ProgressBar, ProgressStyle};
use std::fs;
use std::path::Path;

mod ai_context;
mod assets;
mod audit;
mod checker;
mod cloner;
mod desktop;
mod doctor;
mod env_sync;
mod generator;
mod key_generator;
mod linter;
mod manifest;
mod mcp;
mod migrator;
mod module_gen;
mod number_seed;
mod skeleton;
mod switcher;
mod tinker;
mod upgrader;

#[derive(Parser)]
#[command(
    name = "canting",
    author,
    version,
    about = "⚡ Canting CLI — The official Pakem Framework toolchain. Build fast, build safely.",
    long_about = None
)]
struct CantingCli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum AssetsAction {
    /// Hash-bust static files and write pakem-assets.json (kind: pakem-asset-manifest)
    Build {
        /// Input assets directory
        #[arg(long = "in", default_value = "resources/assets")]
        input: String,
        /// Output build directory
        #[arg(long = "out", default_value = "public/build")]
        output: String,
        /// Manifest filename inside output directory
        #[arg(long, default_value = "pakem-assets.json")]
        manifest: String,
        /// Public URL prefix
        #[arg(long, default_value = "/build")]
        prefix: String,
        /// Remove stale hashed files inside <out>/assets/
        #[arg(long)]
        clean: bool,
    },
}

#[derive(Subcommand)]
enum Commands {
    /// Create a new Pakem project
    New {
        /// The name of the new project
        name: String,
        /// Database engine to configure: sqlite, postgres, mysql, mssql (interaktif jika dikosongkan)
        #[arg(short, long)]
        db: Option<String>,
        /// Force offline generation using embedded templates without fetching from GitHub
        #[arg(long)]
        offline: bool,
    },

    /// Start the application server (cargo run)
    Serve {
        /// Host/IP address to bind (default: APP_HOST or 127.0.0.1)
        #[arg(long)]
        host: Option<String>,
        /// Port to listen on (default: APP_PORT or 8000)
        #[arg(short, long)]
        port: Option<u16>,
    },

    /// Start the server with auto-reload on code change (cargo-watch)
    Watch {
        /// Host/IP address to bind (default: APP_HOST or 127.0.0.1)
        #[arg(long)]
        host: Option<String>,
        /// Port to listen on (default: APP_PORT or 8000)
        #[arg(short, long)]
        port: Option<u16>,
    },

    /// Start interactive REPL shell (Pakem Tinker)
    Tinker,

    /// Clean unused build artifacts, compiler cache, and temporary files
    Clean {
        /// Force full clean (cargo clean) instead of smart sweep
        #[arg(long)]
        purge: bool,
    },

    /// Upgrade Canting CLI toolchain (and optionally sync project dependencies)
    #[command(name = "upgrade")]
    Upgrade {
        /// Upgrade only the CLI toolchain without updating the current project
        #[arg(long)]
        cli_only: bool,
        /// Update only current project dependencies without upgrading the CLI
        #[arg(long)]
        project_only: bool,
        /// Upgrade CLI from a local directory path instead of crates.io / GitHub
        #[arg(long)]
        local: Option<String>,
    },

    /// Update current project dependencies (like `composer update`)
    #[command(name = "update")]
    Update {
        /// Specific package name to update (e.g., pakem, sqlx). Omit to update all
        package: Option<String>,
        /// Preview dependency updates without modifying Cargo.lock
        #[arg(long)]
        dry_run: bool,
        /// Update only the Pakem framework package (-p pakem)
        #[arg(long)]
        pakem_only: bool,
        /// Check crates.io and bump `pakem` version in Cargo.toml to the latest release
        #[arg(long)]
        latest: bool,
    },

    /// Switch Pakem dependency mode between lightweight `api` and `fullstack`
    #[command(name = "switch")]
    Switch {
        /// Target mode: `api` (ringan) or `fullstack` (lengkap)
        mode: String,
        /// Database driver for api mode: sqlite, postgres, mysql, mssql (auto-detected from .env if omitted)
        #[arg(long)]
        db: Option<String>,
        /// Extra optional features (comma-separated, e.g. media,scheduler)
        #[arg(long)]
        extra: Option<String>,
    },

    // ─── Generators ──────────────────────────────────────────────────────────
    /// Generate a new Controller
    #[command(name = "make:controller")]
    MakeController {
        /// The name of the controller (e.g., PostController)
        name: String,
    },

    /// Generate a new Request validation struct (Phase 9 #[request])
    #[command(name = "make:request")]
    MakeRequest {
        /// The name of the model/request (e.g., Post)
        name: String,
    },

    /// Generate a new Filter struct (Phase 9 #[filter])
    #[command(name = "make:filter")]
    MakeFilter {
        /// The name of the model/filter (e.g., Post)
        name: String,
    },

    /// Generate a new Service struct (Phase 9 #[service])
    #[command(name = "make:service")]
    MakeService {
        /// The name of the model/service (e.g., Post)
        name: String,
    },

    /// Generate a new Middleware function (Phase 9 #[middleware])
    #[command(name = "make:middleware")]
    MakeMiddleware {
        /// The name of the middleware function (e.g., only_admin)
        name: String,
    },

    /// Tegakkan Piagam Kesederhanaan Pakem pada kode aplikasi (AST syn)
    #[command(name = "lint")]
    Lint {
        /// Direktori atau berkas target (bawaan: src/app)
        path: Option<String>,
    },

    /// Jalankan cargo check dan terjemahkan error compiler ke bahasa Indonesia
    #[command(name = "check")]
    Check {
        /// Argumen tambahan yang diteruskan ke `cargo check`
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },

    /// Generate a new Model and its migration file
    #[command(name = "make:model")]
    MakeModel {
        /// The name of the model (e.g., User, Product)
        name: String,
    },

    /// Generate a new empty migration file
    #[command(name = "make:migration")]
    MakeMigration {
        /// Description of the migration (e.g., create_posts_table)
        name: String,
    },

    /// Generate an atomic feature module (src/modules/<feature>/{mod,dto,controller,service}.rs)
    #[command(name = "make:module")]
    MakeModule {
        /// Feature name (snake_case or PascalCase)
        name: String,
        /// Payload mode: dto (Method A) or dynamic (Method B PakemData)
        #[arg(long, default_value = "dto")]
        mode: String,
        /// Overwrite existing files if present
        #[arg(long)]
        force: bool,
    },

    /// Generate a full CRUD setup (Model, Controller, Migration, Views)
    #[command(name = "make:crud")]
    MakeCrud {
        /// The name of the CRUD resource (e.g., Post, Article)
        name: String,
        /// Optional field definitions e.g. "title:string body:text"
        #[arg(trailing_var_arg = true)]
        fields: Vec<String>,
    },

    /// Generate a ready-to-use Authentication system (Register & Login)
    #[command(name = "make:auth")]
    MakeAuth,

    /// Install Pakem Aurora starter kit (Auth, Dashboard, Profile, Blade views & Tailwind)
    #[command(name = "aurora:install")]
    AuroraInstall,

    /// Generate a new Model Factory for testing and seeding
    #[command(name = "make:factory")]
    MakeFactory {
        /// The name of the factory (e.g., UserFactory)
        name: String,
    },

    /// Generate a new Database Seeder class
    #[command(name = "make:seeder")]
    MakeSeeder {
        /// The name of the seeder (e.g., UserSeeder, ProductSeeder)
        name: String,
    },

    /// Generate a new Blade view template (e.g., products.index)
    #[command(name = "make:view")]
    MakeView {
        /// The name of the view (e.g., products.index or auth.profile)
        name: String,
    },

    /// Generate a new Background Job class (e.g., SendWelcomeEmail)
    #[command(name = "make:job")]
    MakeJob {
        /// The name of the job (e.g., SendWelcomeEmail or ProcessInvoice)
        name: String,
    },

    /// Generate a new Pakem Live reactive component
    #[command(name = "make:live")]
    MakeLive {
        /// The name of the live component (e.g., Counter, SearchUser)
        name: String,
    },

    // ─── AI Agents & Skills ──────────────────────────────────────────────────
    /// Generate or refresh AI Agent context files (AGENTS.md, .cursorrules, .github, CLAUDE.md)
    #[command(name = "make:ai-context", alias = "ai:init")]
    MakeAiContext {
        /// Target specific agent format: all, cursor, copilot, claude, agents [default: all]
        #[arg(short, long, default_value = "all")]
        target: String,
        /// Overwrite existing context files if they already exist
        #[arg(short, long)]
        force: bool,
    },

    /// Generate an AI Skill & Tool Calling stub (Gemini, Claude, OpenAI, Antigravity)
    #[command(name = "make:ai-skill", alias = "ai:skill")]
    MakeAiSkill {
        /// Name of the skill (e.g. SearchProducts, ReverseEngineer)
        name: String,
        /// Optional fields/parameters e.g. "keyword:string category_id:i64"
        #[arg(trailing_var_arg = true)]
        fields: Vec<String>,
        /// Model provider schema to generate: all, gemini, claude, openai, antigravity [default: all]
        #[arg(short, long, default_value = "all")]
        provider: String,
    },

    // ─── Queue & Background Workers ──────────────────────────────────────────
    /// Start processing background jobs from the queue
    #[command(name = "queue:work")]
    QueueWork {
        /// The queue name to listen to (default: default)
        #[arg(short, long, default_value = "default")]
        queue: String,
    },

    // ─── Security & Auditing ──────────────────────────────────────────────────
    /// Create a symbolic link from "public/storage" to "storage/app/public"
    #[command(name = "storage:link", alias = "storage-link")]
    StorageLink,

    /// Run Pakem Shield to audit security, secrets, and environment configuration
    Audit,

    /// Set the application encryption key (APP_KEY)
    #[command(name = "key:generate", alias = "key-generate")]
    KeyGenerate {
        /// Display the key instead of modifying files
        #[arg(long)]
        show: bool,

        /// Force the operation to run when in production
        #[arg(long)]
        force: bool,

        /// Custom path to environment file (default: .env)
        #[arg(long, default_value = ".env")]
        env: String,

        /// Cipher format: base64 (default) or hex
        #[arg(long, default_value = "base64")]
        cipher: String,

        /// Also generate and set a fresh JWT_SECRET
        #[arg(long)]
        jwt: bool,
    },

    // ─── Database ─────────────────────────────────────────────────────────────
    /// Run all pending database migrations
    Migrate,

    /// Rollback the last database migration
    #[command(name = "migrate:rollback")]
    MigrateRollback,

    /// Show the status of each migration (Ran or Pending)
    #[command(name = "migrate:status")]
    MigrateStatus,

    /// Seed the database with initial dummy data or via a specific Seeder class
    #[command(name = "db:seed")]
    DbSeed {
        /// Specific seeder class to run (e.g., UserSeeder)
        #[arg(long, short)]
        class: Option<String>,
    },

    // ─── Reverse Engineering & Logic Cloning ─────────────────────────────────
    /// Reverse engineer an existing database into Pakem Models, Relations, and Migrations
    #[command(name = "clone:db", alias = "db:reverse")]
    CloneDb {
        /// Database URL (e.g., sqlite://./database.sqlite, postgres://..., mysql://...)
        /// If omitted, reads DB_CONNECTION / DATABASE_URL from .env
        #[arg(short, long)]
        url: Option<String>,

        /// Comma-separated list of specific tables to clone (e.g. users,orders,products)
        #[arg(short, long)]
        tables: Option<String>,

        /// Perform a dry-run without writing any files to disk
        #[arg(long)]
        dry_run: bool,

        /// Also generate RESTful API CRUD Controllers for cloned models
        #[arg(long)]
        with_controllers: bool,

        /// Also generate Model Factories for testing and seeding
        #[arg(long)]
        with_factories: bool,

        /// Output directory for models (default: src/app/models)
        #[arg(long, default_value = "src/app/models")]
        models_dir: String,

        /// Output directory for migrations (default: database/migrations)
        #[arg(long, default_value = "database/migrations")]
        migrations_dir: String,
    },

    /// Clone DTO, routes, and controllers from an OpenAPI / Swagger JSON spec (URL or file)
    #[command(name = "clone:api", alias = "api:clone")]
    CloneApi {
        /// URL or local file path to the OpenAPI / Swagger JSON specification
        source: String,

        /// Perform a dry-run without writing files to disk
        #[arg(long)]
        dry_run: bool,

        /// Only transpile DTO schemas
        #[arg(long)]
        dto_only: bool,

        /// Only transpile Routes
        #[arg(long)]
        routes_only: bool,

        /// Also generate Controllers based on detected endpoints
        #[arg(long)]
        with_controllers: bool,

        /// Output directory (default: current directory ".")
        #[arg(short, long, default_value = ".")]
        output: String,
    },

    // ─── DevOps / Deployment ──────────────────────────────────────────────────
    /// Generate production Dockerfile, docker-compose.yml & aaPanel/Nginx reverse proxy
    #[command(name = "make:docker")]
    MakeDocker {
        /// Project / domain / service name (e.g., pos.sugandi.my.id or service_pos_event)
        name: Option<String>,
        /// Port to expose on the host (default: 8000)
        #[arg(short, long)]
        port: Option<u16>,
    },

    /// Generate production Nginx reverse proxy configuration
    #[command(name = "make:nginx")]
    MakeNginx,

    /// Generate Supervisor daemon configuration
    #[command(name = "make:supervisor")]
    MakeSupervisor,

    /// Generate VPS internal runner templates (systemd service, Nginx, deploy.sh, .env.production.example)
    #[command(name = "deploy:init")]
    DeployInit {
        /// Project / service name (optional, defaults to Cargo.toml package name)
        name: Option<String>,
        /// Port to bind on localhost (default: 8000)
        #[arg(short, long)]
        port: Option<u16>,
    },

    /// Cocokkan konstanta .env Pakem dan tambahkan yang belum tertulis ke .env.example
    #[command(name = "env:sync")]
    EnvSync {
        /// Tambahkan juga konstanta yang belum ada ke file .env tanpa menimpa nilai lama
        #[arg(long)]
        write_env: bool,
        /// Hanya tampilkan kekurangan tanpa menulis ke file apa pun
        #[arg(long)]
        dry_run: bool,
    },

    /// Seed nilai awal sequence `pakem_sequences` dari data tabel lama
    #[command(name = "number:seed")]
    NumberSeed {
        /// Nama sequence (mis. spj)
        name: String,
        /// Sumber tabel dan kolom (format: tabel.kolom atau skema.tabel.kolom)
        #[arg(long)]
        from: String,
        /// Scope reset (kosong = selamanya, 2026 = tahunan, 2026-12 = bulanan)
        #[arg(long, default_value = "")]
        scope: String,
        /// Langsung simpan tanpa prompt konfirmasi (Y/N)
        #[arg(long, short = 'y')]
        yes: bool,
    },

    // ─── WebAssembly Plugins ──────────────────────────────────────────────────
    /// Generate a new WASM plugin starter crate in plugins/<name>
    #[command(name = "plugin:new")]
    PluginNew {
        /// Name of the plugin (e.g. rupiah, markdown, sensor)
        name: String,
    },

    /// Compile WASM plugin crate(s) to target wasm32 and copy to plugins/<name>.wasm
    #[command(name = "plugin:build")]
    PluginBuild {
        /// Name of the plugin (optional, builds all if omitted)
        name: Option<String>,
    },

    /// List all installed WASM plugins and Indonesian Script files
    #[command(name = "plugin:list")]
    PluginList,

    /// Show WASM sandbox performance metrics and execution stats
    #[command(name = "plugin:metrics")]
    PluginMetrics,

    /// Trigger manual zero-downtime hot-reload of all WASM plugins
    #[command(name = "plugin:reload")]
    PluginReload,

    // ─── API Documentation & Tooling ─────────────────────────────────────────
    /// Generate OpenAPI v3 specification (JSON or YAML) from application routes
    #[command(name = "route:openapi")]
    RouteOpenApi {
        /// Output file path (default: openapi.json)
        #[arg(short, long, default_value = "openapi.json")]
        output: String,
        /// Format: json or yaml (default: json)
        #[arg(short, long, default_value = "json")]
        format: String,
        /// Project API title
        #[arg(long, default_value = "Pakem Application API")]
        title: String,
        /// API version
        #[arg(long, default_value = "1.0.0")]
        version: String,
    },

    /// Export Postman collection v2.1 from application routes
    #[command(name = "export:postman")]
    ExportPostman {
        /// Output file path (default: pakem_collection.json)
        #[arg(short, long, default_value = "pakem_collection.json")]
        output: String,
        /// Name of the Postman collection
        #[arg(long, default_value = "Pakem API Collection")]
        name: String,
        /// API version
        #[arg(long, default_value = "1.0.0")]
        version: String,
    },

    /// Generate AI-friendly pakem-manifest.json or pakem-manifest.md from the project
    #[command(name = "manifest")]
    Manifest {
        /// Output file path (default: pakem-manifest.json or pakem-manifest.md)
        #[arg(short, long)]
        out: Option<String>,
        /// Output format: json or markdown (default: json)
        #[arg(short, long, default_value = "json")]
        format: String,
        /// Pretty-print JSON output
        #[arg(long)]
        pretty: bool,
        /// Include module stability tiers (stable/beta/experimental) from STABILITY.md
        #[arg(long)]
        with_stability: bool,
        /// Include read-only canting doctor summary (errors, warnings, strict_ok, check IDs)
        #[arg(long)]
        with_doctor: bool,
        /// Include latest 1-2 entries from CHANGELOG.md
        #[arg(long)]
        with_changelog: bool,
        /// Alias for `--format markdown` (compact AI-ready context snapshot)
        #[arg(long)]
        context: bool,
    },

    /// Run read-only project diagnostics (cargo, env, blade, manifest, i18n, safety, flow)
    #[command(name = "doctor")]
    Doctor {
        /// Project root directory (default: .)
        #[arg(long, default_value = ".")]
        path: String,
        /// Output format: human, compact, or json (default: human)
        #[arg(long, default_value = "human")]
        format: String,
        /// Treat warnings as exit code 1
        #[arg(long)]
        strict: bool,
        /// Comma-separated check names to skip (cargo,env,blade,manifest,i18n,safety,flow)
        #[arg(long)]
        skip: Option<String>,
        /// Relative path to pakem-manifest.json
        #[arg(long, default_value = "pakem-manifest.json")]
        manifest: String,
    },

    /// Start the read-only Pakem MCP stdio server for AI agents
    #[command(name = "mcp")]
    Mcp {
        /// Project root directory (default: .)
        #[arg(long, default_value = ".")]
        root: String,
        /// Relative path to pakem-manifest.json
        #[arg(long, default_value = "pakem-manifest.json")]
        manifest: String,
        /// Maximum output payload bytes per response (4096..=262144, default: 65536)
        #[arg(long, default_value_t = 65_536)]
        max_output_bytes: usize,
        /// Validate project root and manifest without starting stdio loop
        #[arg(long)]
        check_config: bool,
    },

    /// Build hash-busted static assets and generate pakem-assets.json
    #[command(name = "assets")]
    Assets {
        #[command(subcommand)]
        action: AssetsAction,
    },

    // ─── Desktop Compilation Engine ──────────────────────────────────────────
    /// Initialize desktop mode configurations (desktop.toml & src/bin/desktop.rs)
    #[command(name = "desktop:init", alias = "desktop:ini")]
    DesktopInit {
        /// Window title [default: project name]
        #[arg(short, long)]
        title: Option<String>,
        /// Window width [default: 1200]
        #[arg(long, default_value_t = 1200)]
        width: u32,
        /// Window height [default: 800]
        #[arg(long, default_value_t = 800)]
        height: u32,
    },

    /// Run the application as a native desktop GUI window
    #[command(name = "desktop:run")]
    DesktopRun {
        /// Port for local embedded server (default: 0 for dynamic loopback port)
        #[arg(short, long, default_value_t = 0)]
        port: u16,
    },

    /// Compile application into a single standalone native desktop executable
    #[command(name = "desktop:build")]
    DesktopBuild {
        /// Build with release optimizations
        #[arg(long, default_value_t = true)]
        release: bool,
    },
}

fn main() {
    let handle = std::thread::Builder::new()
        .name("canting-main".to_string())
        .stack_size(8 * 1024 * 1024)
        .spawn(run_cli);

    match handle {
        Ok(h) => {
            if let Err(err) = h.join() {
                std::panic::resume_unwind(err);
            }
        }
        Err(_) => run_cli(),
    }
}

fn run_cli() {
    upgrader::cleanup_old_binary();
    let args = CantingCli::parse();

    match args.command {
        Commands::New { name, db, offline } => {
            handle_new_project(&name, db.as_deref(), offline);
        }
        Commands::Serve { host, port } => {
            generator::cmd_serve(host.as_deref(), port);
        }
        Commands::Watch { host, port } => {
            generator::cmd_watch(host.as_deref(), port);
        }
        Commands::Tinker => {
            tokio::runtime::Runtime::new()
                .expect("Failed to start Tokio runtime for Tinker")
                .block_on(tinker::run());
        }
        Commands::Clean { purge } => {
            generator::cmd_clean(purge);
        }
        Commands::Switch { mode, db, extra } => {
            if let Err(e) = switcher::run_switch(&mode, db.as_deref(), extra.as_deref()) {
                eprintln!("{} {}", "✖ [ERROR]".red().bold(), e);
                std::process::exit(1);
            }
        }
        Commands::MakeController { name } => {
            generator::generate_controller(&name);
        }
        Commands::MakeRequest { name } => {
            let content = generator::build_clean_request_code(&name);
            let path = format!("src/app/requests/{}_request.rs", name.to_lowercase());
            let _ = std::fs::create_dir_all("src/app/requests");
            let _ = std::fs::write(&path, content);
            println!("✔ Request dibuat: {}", path);
        }
        Commands::MakeFilter { name } => {
            let content = generator::build_clean_filter_code(&name);
            let path = format!("src/app/filters/{}_filter.rs", name.to_lowercase());
            let _ = std::fs::create_dir_all("src/app/filters");
            let _ = std::fs::write(&path, content);
            println!("✔ Filter dibuat: {}", path);
        }
        Commands::MakeModule { name, mode, force } => {
            match module_gen::generate_module(Path::new("."), &name, &mode, force) {
                Ok(dir) => println!("✔ Modul atomik dibuat: {dir}"),
                Err(e) => {
                    eprintln!("{} {}", "❌ Error:".bold().red(), e);
                    std::process::exit(1);
                }
            }
        }
        Commands::MakeService { name } => {
            let plural = format!("{}s", name.to_lowercase());
            let content = generator::build_clean_service_code(&name, &plural);
            let path = format!("src/app/services/{}_service.rs", name.to_lowercase());
            let _ = std::fs::create_dir_all("src/app/services");
            let _ = std::fs::write(&path, content);
            println!("✔ Service dibuat: {}", path);
        }
        Commands::MakeMiddleware { name } => {
            let content = generator::build_clean_middleware_code(&name);
            let path = format!("src/app/middleware/{}.rs", name.to_lowercase());
            let _ = std::fs::create_dir_all("src/app/middleware");
            let _ = std::fs::write(&path, content);
            println!("✔ Middleware dibuat: {}", path);
        }
        Commands::Lint { path } => {
            let code = linter::run_lint(path.as_deref());
            if code != 0 {
                std::process::exit(code);
            }
        }
        Commands::Check { args } => {
            let code = checker::run_check(&args);
            if code != 0 {
                std::process::exit(code);
            }
        }
        Commands::MakeModel { name } => {
            generator::generate_model(&name);
        }
        Commands::MakeMigration { name } => {
            generator::generate_migration(&name);
        }
        Commands::MakeCrud { name, fields } => {
            generator::generate_crud(&name, &fields);
        }
        Commands::MakeAuth => {
            generator::generate_auth();
        }
        Commands::AuroraInstall => {
            generator::generate_aurora();
        }
        Commands::MakeFactory { name } => {
            generator::generate_factory(&name);
        }
        Commands::MakeSeeder { name } => {
            generator::generate_seeder(&name);
        }
        Commands::MakeView { name } => {
            generator::generate_view(&name);
        }
        Commands::MakeJob { name } => {
            generator::generate_job(&name);
        }
        Commands::MakeLive { name } => {
            generator::generate_live(&name);
        }
        Commands::MakeAiContext { target, force } => {
            generator::generate_ai_context(&target, force);
        }
        Commands::MakeAiSkill {
            name,
            fields,
            provider,
        } => {
            generator::generate_ai_skill(&name, &fields, &provider);
        }
        Commands::QueueWork { queue } => {
            tokio::runtime::Runtime::new()
                .expect("Failed to start Tokio runtime for queue worker")
                .block_on(migrator::run_queue_worker_async(&queue));
        }
        Commands::StorageLink => {
            match skeleton::create_storage_link(std::path::Path::new(".")) {
                Ok(true) => println!("{} Link [public/storage] berhasil dihubungkan ke [storage/app/public].", "✅".green()),
                Ok(false) => println!("{} Link [public/storage] sudah tersedia.", "ℹ️ ".cyan()),
                Err(e) => {
                    eprintln!("{} Gagal membuat symlink public/storage: {}", "✖ [ERROR]".red().bold(), e);
                    std::process::exit(1);
                }
            }
        }
        Commands::Audit => {
            audit::run_audit();
        }
        Commands::KeyGenerate {
            show,
            force,
            env,
            cipher,
            jwt,
        } => {
            if let Err(e) = key_generator::run_key_generate(show, force, &env, &cipher, jwt) {
                eprintln!("{} {}", "✖ [ERROR]".red().bold(), e);
                std::process::exit(1);
            }
        }
        Commands::Migrate => {
            tokio::runtime::Runtime::new()
                .expect("Failed to start Tokio runtime for migration")
                .block_on(migrator::run_migrate_async());
        }
        Commands::MigrateRollback => {
            tokio::runtime::Runtime::new()
                .expect("Failed to start Tokio runtime for migration")
                .block_on(migrator::run_rollback_async());
        }
        Commands::MigrateStatus => {
            tokio::runtime::Runtime::new()
                .expect("Failed to start Tokio runtime for migration")
                .block_on(migrator::run_status_async());
        }
        Commands::DbSeed { class } => {
            tokio::runtime::Runtime::new()
                .expect("Failed to start Tokio runtime for seeding")
                .block_on(migrator::run_seed_async(class.as_deref()));
        }
        Commands::CloneDb {
            url,
            tables,
            dry_run,
            with_controllers,
            with_factories,
            models_dir,
            migrations_dir,
        } => {
            let options = cloner::CloneDbOptions {
                url,
                tables,
                dry_run,
                with_controllers,
                with_factories,
                models_dir,
                migrations_dir,
            };
            tokio::runtime::Runtime::new()
                .expect("Failed to start Tokio runtime for db cloner")
                .block_on(async {
                    if let Err(e) = cloner::DbCloner::run(options).await {
                        eprintln!("{} {}", "❌ Error:".bold().red(), e);
                        std::process::exit(1);
                    }
                });
        }
        Commands::CloneApi {
            source,
            dry_run,
            dto_only,
            routes_only,
            with_controllers,
            output,
        } => {
            let options = cloner::CloneApiOptions {
                source,
                dry_run,
                dto_only,
                routes_only,
                with_controllers,
                output,
            };
            if let Err(e) = cloner::ApiCloner::run(options) {
                eprintln!("{} {}", "❌ Error:".bold().red(), e);
                std::process::exit(1);
            }
        }
        Commands::MakeDocker { name, port } => {
            generator::generate_docker(name, port);
        }
        Commands::MakeNginx => {
            generator::generate_nginx();
        }
        Commands::MakeSupervisor => {
            generator::generate_supervisor();
        }
        Commands::DeployInit { name, port } => {
            generator::generate_deploy_init(name, port);
        }
        Commands::EnvSync { write_env, dry_run } => {
            if let Err(e) = env_sync::run_env_sync(Path::new("."), write_env, dry_run) {
                eprintln!("{} {}", "❌ Error:".bold().red(), e);
                std::process::exit(1);
            }
        }
        Commands::NumberSeed {
            name,
            from,
            scope,
            yes,
        } => {
            tokio::runtime::Runtime::new()
                .expect("Failed to start Tokio runtime for number:seed")
                .block_on(async {
                    if let Err(e) = number_seed::run_number_seed(&name, &from, &scope, yes).await {
                        eprintln!("{} {}", "❌ Error:".bold().red(), e);
                        std::process::exit(1);
                    }
                });
        }
        Commands::PluginNew { name } => {
            generator::generate_plugin_new(&name);
        }
        Commands::PluginBuild { name } => {
            generator::cmd_plugin_build(name.as_deref());
        }
        Commands::PluginList => {
            generator::cmd_plugin_list();
        }
        Commands::PluginMetrics => {
            generator::cmd_plugin_metrics();
        }
        Commands::PluginReload => {
            generator::cmd_plugin_reload();
        }
        Commands::RouteOpenApi {
            output,
            format,
            title,
            version,
        } => {
            generator::generate_openapi(&output, &format, &title, &version);
        }
        Commands::ExportPostman {
            output,
            name,
            version,
        } => {
            generator::export_postman(&output, &name, &version);
        }
        Commands::Manifest {
            out,
            format,
            pretty,
            with_stability,
            with_doctor,
            with_changelog,
            context,
        } => {
            let opts = manifest::ManifestOptions {
                out: out.as_deref(),
                format: &format,
                pretty,
                with_stability,
                with_doctor,
                with_changelog,
                context,
            };
            if let Err(e) = manifest::run_manifest_with_options(&opts) {
                eprintln!("{} {}", "❌ Error:".bold().red(), e);
                std::process::exit(1);
            }
        }
        Commands::Doctor {
            path,
            format,
            strict,
            skip,
            manifest,
        } => {
            let fmt = match doctor::OutputFormat::parse(&format) {
                Ok(f) => f,
                Err(e) => {
                    eprintln!("{} {}", "❌ Error:".bold().red(), e);
                    std::process::exit(3);
                }
            };
            let skip_vec = skip
                .map(|s| s.split(',').map(|x| x.trim().to_string()).collect())
                .unwrap_or_default();
            let opts = doctor::DoctorOptions {
                path: std::path::PathBuf::from(path),
                format: fmt,
                strict,
                skip: skip_vec,
                manifest,
            };
            match doctor::run_doctor(&opts) {
                Ok(report) => match opts.format_output(&report) {
                    Ok((output, code)) => {
                        println!("{output}");
                        std::process::exit(code);
                    }
                    Err(e) => {
                        eprintln!("{} {}", "❌ Error:".bold().red(), e);
                        std::process::exit(3);
                    }
                },
                Err(e) => {
                    eprintln!("{} {}", "❌ Error:".bold().red(), e);
                    std::process::exit(3);
                }
            }
        }
        Commands::Mcp {
            root,
            manifest,
            max_output_bytes,
            check_config,
        } => {
            let cfg = mcp::McpServerConfig {
                root: std::path::PathBuf::from(root),
                manifest,
                max_output_bytes,
            };
            let server = match mcp::McpServer::new(cfg) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("{} {}", "❌ Error:".bold().red(), e);
                    std::process::exit(2);
                }
            };
            let rt = tokio::runtime::Runtime::new()
                .expect("Failed to start Tokio runtime for canting mcp");
            rt.block_on(async move {
                if check_config {
                    match server.check_config().await {
                        Ok(summary) => {
                            eprintln!("{summary}");
                            std::process::exit(0);
                        }
                        Err(e) => {
                            eprintln!("{} {}", "❌ MCP check-config gagal:".bold().red(), e);
                            std::process::exit(2);
                        }
                    }
                } else if let Err(e) = server.serve_stdio().await {
                    eprintln!("{} {}", "❌ MCP server error:".bold().red(), e);
                    std::process::exit(2);
                }
            });
        }
        Commands::Assets { action } => match action {
            AssetsAction::Build {
                input,
                output,
                manifest,
                prefix,
                clean,
            } => {
                let opts = assets::AssetBuildOptions {
                    input_dir: std::path::PathBuf::from(input),
                    output_dir: std::path::PathBuf::from(output),
                    manifest_name: manifest,
                    public_prefix: prefix,
                    clean,
                };
                match assets::build_assets(&opts) {
                    Ok(summary) => {
                        let kib = (summary.total_bytes as f64) / 1024.0;
                        println!(
                            "✔ Built {} assets ({:.1} KiB) -> {}",
                            summary.count,
                            kib,
                            summary.manifest_path.display()
                        );
                    }
                    Err(e) => {
                        eprintln!("{} {}", "❌ Error:".bold().red(), e);
                        std::process::exit(1);
                    }
                }
            }
        },
        Commands::DesktopInit {
            title,
            width,
            height,
        } => {
            desktop::init_desktop_config(title.as_deref(), width, height);
        }
        Commands::DesktopRun { port } => {
            desktop::run_desktop(port);
        }
        Commands::DesktopBuild { release } => {
            desktop::build_desktop(release);
        }
        Commands::Upgrade {
            cli_only,
            project_only,
            local,
        } => {
            upgrader::run_upgrade(cli_only, project_only, local);
        }
        Commands::Update {
            package,
            dry_run,
            pakem_only,
            latest,
        } => {
            upgrader::run_update_with_options(package, dry_run, pakem_only, latest);
        }
    }
}

fn prompt_line(label: &str, default: &str) -> String {
    use std::io::Write;
    print!("{} [{}]: ", label, default.bright_cyan());
    let _ = std::io::stdout().flush();
    let mut buf = String::new();
    if std::io::stdin().read_line(&mut buf).is_ok() {
        let trimmed = buf.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    default.to_string()
}

fn resolve_db_setup(name: &str, db_arg: Option<&str>) -> skeleton::DbSetupOptions {
    let db_type = match db_arg {
        Some(raw) => skeleton::parse_db_choice(raw).to_string(),
        None => {
            use std::io::Write;
            println!("{}", "🗄️  Pilih database yang akan digunakan:".bright_cyan().bold());
            println!("   {} SQLite (default)", "[0]".bright_green());
            println!("   {} MySQL / MariaDB", "[1]".bright_yellow());
            println!("   {} PostgreSQL", "[2]".bright_yellow());
            println!("   {} SQL Server (MSSQL)", "[3]".bright_yellow());
            print!("   Pilihan Anda [0]: ");
            let _ = std::io::stdout().flush();

            let mut choice = String::new();
            let _ = std::io::stdin().read_line(&mut choice);
            skeleton::parse_db_choice(&choice).to_string()
        }
    };

    if db_type == "sqlite" {
        return skeleton::DbSetupOptions::sqlite();
    }

    let default_db_name = format!("{}_db", name.replace('-', "_"));
    let default_user = skeleton::default_db_username(&db_type);
    let port = skeleton::default_db_port(&db_type).to_string();

    println!(
        "\n{}",
        format!("⚙️  Konfigurasi koneksi {} (password diisi manual di .env):", db_type.to_uppercase())
            .bright_purple()
    );
    let host = prompt_line("   Host", "127.0.0.1");
    let database = prompt_line("   Nama database", &default_db_name);
    let username = prompt_line("   Username", default_user);
    println!(
        "   {} Password dikosongkan — silakan isi `DB_PASSWORD` di `.env` secara manual.\n",
        "ℹ️".blue()
    );

    skeleton::DbSetupOptions {
        db_type,
        host,
        port,
        database,
        username,
    }
}

fn handle_new_project(name: &str, db_arg: Option<&str>, offline: bool) {
    println!("{}", "✨ Welcome to Pakem Framework".bright_purple().bold());
    let db_setup = resolve_db_setup(name, db_arg);
    let db_normalized = db_setup.db_type.clone();
    println!(
        "🚀 Creating new project: {} (Database: {})\n",
        name.bright_blue(),
        db_normalized.bright_yellow()
    );

    let pb = ProgressBar::new_spinner();
    pb.set_style(
        ProgressStyle::default_spinner()
            .template("{spinner:.green} {msg}")
            .unwrap(),
    );

    pb.set_message("Preparing Pakem project...");
    pb.enable_steady_tick(std::time::Duration::from_millis(120));

    let path = Path::new(name);
    if path.exists() {
        pb.finish_with_message("❌ Error: Directory already exists!");
        std::process::exit(1);
    }

    let mut cloned_successfully = false;

    // Fetch live template from GitHub (pakem-rs/pakem) unless offline flag is set
    if !offline {
        pb.set_message("Fetching latest starter template from GitHub (pakem-rs/pakem)...");
        let git_clone_status = std::process::Command::new("git")
            .args([
                "clone",
                "--depth",
                "1",
                "https://github.com/pakem-rs/pakem.git",
                name,
            ])
            .output();

        if let Ok(output) = git_clone_status {
            if output.status.success() {
                // Clean up cloned .git folder
                let _ = fs::remove_dir_all(path.join(".git"));
                // Personalize Cargo.toml with project name
                let cargo_path = path.join("Cargo.toml");
                if let Ok(content) = fs::read_to_string(&cargo_path) {
                    let customized = content
                        .replace("name = \"pakem-app\"", &format!("name = \"{}\"", name))
                        .replace("name = \"pakem-app\"", &format!("name = \"{}\"", name));
                    let _ = fs::write(&cargo_path, customized);
                }
                // Initialize fresh git repo
                let _ = std::process::Command::new("git")
                    .args(["init", name])
                    .output();
                // Ensure AI context files are created
                ai_context::scaffold_ai_context(path, name).ok();
                cloned_successfully = true;
            }
        }
    }

    if !cloned_successfully {
        pb.set_message("Building project using internal offline template...");
        if let Err(e) = fs::create_dir_all(path) {
            pb.finish_with_message(format!("❌ Error: Could not create directory: {}", e));
            std::process::exit(1);
        }
        skeleton::create_full_skeleton(path, name, &db_normalized);
    }

    skeleton::apply_db_config_to_project(path, &db_setup);

    pb.finish_with_message("✅ Project created successfully!");

    println!("\n{}", "Next steps:".bright_green().bold());
    println!("  cd {}", name.bright_cyan());
    println!("  canting serve\n");
    println!(
        "  {} AI Agents Ready: AGENTS.md, .cursorrules, .github/copilot-instructions.md, CLAUDE.md",
        "🤖".bright_magenta()
    );
    println!(
        "{}",
        "Happy coding with Pakem & Canting! 🦀🎨".bright_yellow()
    );
}
