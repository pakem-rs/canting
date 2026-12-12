//! `canting lint`: penegak Piagam Kesederhanaan Pakem berbasis AST (`syn`).
//!
//! Mengecualikan `core/`, `generated/`, serta baris dengan komentar `// pakem:izinkan(KODE) alasan`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{
    AngleBracketedGenericArguments, Attribute, Expr, ExprClosure, ExprMethodCall, ExprReturn,
    ExprTry, ItemFn, ItemUse, PatType, Type, TypeReference,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warn,
    Info,
    Off,
}

impl Severity {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().trim_matches('"').to_ascii_lowercase().as_str() {
            "error" => Some(Self::Error),
            "warn" | "warning" => Some(Self::Warn),
            "info" => Some(Self::Info),
            "off" | "none" | "disable" => Some(Self::Off),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "peringatan",
            Self::Info => "info",
            Self::Off => "off",
        }
    }
}

#[derive(Debug, Clone)]
pub struct LintConfig {
    pub severities: HashMap<String, Severity>,
}

impl Default for LintConfig {
    fn default() -> Self {
        let mut severities = HashMap::new();
        for code in [
            "L001", "L002", "L003", "L004", "L005", "L006", "L007", "L008", "L010", "L011",
        ] {
            severities.insert(code.to_string(), Severity::Error);
        }
        severities.insert("L009".to_string(), Severity::Info);
        Self { severities }
    }
}

impl LintConfig {
    /// Muat konfigurasi `[lint]` dari `canting.toml` jika tersedia.
    pub fn load_from_dir(root: &Path) -> Self {
        let mut cfg = Self::default();
        let toml_path = root.join("canting.toml");
        let Ok(raw) = fs::read_to_string(toml_path) else {
            return cfg;
        };
        let mut in_lint = false;
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if trimmed.starts_with('[') {
                in_lint = trimmed == "[lint]";
                continue;
            }
            if in_lint
                && let Some((k, v)) = trimmed.split_once('=')
            {
                let code = k.trim().to_ascii_uppercase();
                if let Some(sev) = Severity::parse(v) {
                    cfg.severities.insert(code, sev);
                }
            }
        }
        cfg
    }

    pub fn severity(&self, code: &str) -> Severity {
        self.severities.get(code).copied().unwrap_or(Severity::Error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintFinding {
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub code: &'static str,
    pub severity: Severity,
    pub message: &'static str,
    pub suggestion: &'static str,
}

impl LintFinding {
    pub fn format_id(&self) -> String {
        format!(
            "{}:{}:{} [{}] ({}) {} — Saran: {}",
            self.file,
            self.line,
            self.col,
            self.code,
            self.severity.label(),
            self.message,
            self.suggestion
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileRole {
    Controller,
    Service,
    Repository,
    Other,
}

fn classify_file(path: &Path) -> FileRole {
    let norm = path.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    if norm.contains("controller") {
        FileRole::Controller
    } else if norm.contains("repository") || norm.contains("repositories") {
        FileRole::Repository
    } else if norm.contains("service") {
        FileRole::Service
    } else {
        FileRole::Other
    }
}

fn is_excluded_path(path: &Path) -> bool {
    let norm = path.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    norm.contains("/core/") || norm.contains("/generated/") || norm.starts_with("core/") || norm.starts_with("generated/")
}

fn is_line_exempt(lines: &[&str], line_1based: usize, code: &str) -> bool {
    let Some(line) = lines.get(line_1based.saturating_sub(1)) else {
        return false;
    };
    let marker = format!("pakem:izinkan({})", code);
    if let Some(idx) = line.find(&marker) {
        let after = line[idx + marker.len()..].trim();
        // Wajib menyertakan alasan di komentar yang sama
        return !after.is_empty();
    }
    false
}

fn has_doc_comment(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| a.path().is_ident("doc"))
}

struct AstLinter<'a> {
    file: String,
    lines: Vec<&'a str>,
    role: FileRole,
    config: &'a LintConfig,
    findings: Vec<LintFinding>,
    use_count: usize,
    try_count_in_fn: usize,
    in_fn_sig: bool,
    in_local_ty: bool,
}

fn use_tree_is_prelude(tree: &syn::UseTree) -> bool {
    match tree {
        syn::UseTree::Path(p) => {
            if p.ident == "prelude" {
                matches!(&*p.tree, syn::UseTree::Glob(_))
            } else {
                use_tree_is_prelude(&p.tree)
            }
        }
        _ => false,
    }
}

impl<'a> AstLinter<'a> {
    fn report<S: Spanned>(
        &mut self,
        spanned: &S,
        code: &'static str,
        message: &'static str,
        suggestion: &'static str,
    ) {
        let severity = self.config.severity(code);
        if severity == Severity::Off {
            return;
        }
        let start = spanned.span().start();
        let line = start.line;
        let col = start.column + 1;
        if is_line_exempt(&self.lines, line, code) {
            return;
        }
        self.findings.push(LintFinding {
            file: self.file.clone(),
            line,
            col,
            code,
            severity,
            message,
            suggestion,
        });
    }
}

impl<'a> Visit<'a> for AstLinter<'a> {
    fn visit_item_use(&mut self, node: &'a ItemUse) {
        self.use_count += 1;
        let is_prelude = use_tree_is_prelude(&node.tree);
        if !is_prelude || self.use_count > 1 {
            self.report(
                node,
                "L010",
                "`use` selain satu baris prelude tidak diperlukan",
                "Hapus `use` tambahan, cukup `use crate::app::prelude::*;`",
            );
        }
        visit::visit_item_use(self, node);
    }

    fn visit_item_struct(&mut self, node: &'a syn::ItemStruct) {
        if matches!(node.vis, syn::Visibility::Public(_)) && !has_doc_comment(&node.attrs) {
            self.report(
                &node.ident,
                "L008",
                "Struct publik belum memiliki komentar dokumentasi",
                "Tambahkan komentar `/// ...` berbahasa Indonesia dan Inggris",
            );
        }
        visit::visit_item_struct(self, node);
    }

    fn visit_item_fn(&mut self, node: &'a ItemFn) {
        if matches!(node.vis, syn::Visibility::Public(_)) && !has_doc_comment(&node.attrs) {
            self.report(
                &node.sig.ident,
                "L008",
                "Fungsi publik belum memiliki komentar dokumentasi",
                "Tambahkan komentar `/// ...` berbahasa Indonesia dan Inggris",
            );
        }
        if !node.sig.generics.params.is_empty() {
            self.report(
                &node.sig.generics,
                "L001",
                "Generic `<...>` ditemukan pada tanda tangan fungsi",
                "Pakai alias tipe dari generator (mis. `PostPage`)",
            );
        }
        self.in_fn_sig = true;
        visit::visit_signature(self, &node.sig);
        self.in_fn_sig = false;

        let prev_try = self.try_count_in_fn;
        self.try_count_in_fn = 0;
        visit::visit_block(self, &node.block);
        self.try_count_in_fn = prev_try;
    }

    fn visit_impl_item_fn(&mut self, node: &'a syn::ImplItemFn) {
        if matches!(node.vis, syn::Visibility::Public(_)) && !has_doc_comment(&node.attrs) {
            self.report(
                &node.sig.ident,
                "L008",
                "Metode publik belum memiliki komentar dokumentasi",
                "Tambahkan komentar `/// ...` berbahasa Indonesia dan Inggris",
            );
        }
        if !node.sig.generics.params.is_empty() {
            self.report(
                &node.sig.generics,
                "L001",
                "Generic `<...>` ditemukan pada tanda tangan metode",
                "Pakai alias tipe dari generator (mis. `PostPage`)",
            );
        }
        self.in_fn_sig = true;
        visit::visit_signature(self, &node.sig);
        self.in_fn_sig = false;

        let prev_try = self.try_count_in_fn;
        self.try_count_in_fn = 0;
        visit::visit_block(self, &node.block);
        self.try_count_in_fn = prev_try;
    }

    fn visit_pat_type(&mut self, node: &'a PatType) {
        let prev = self.in_local_ty;
        self.in_local_ty = true;
        visit::visit_pat_type(self, node);
        self.in_local_ty = prev;
    }

    fn visit_angle_bracketed_generic_arguments(&mut self, node: &'a AngleBracketedGenericArguments) {
        if self.in_fn_sig || self.in_local_ty {
            self.report(
                node,
                "L001",
                "Generic `<...>` ditemukan pada tipe/tanda tangan",
                "Pakai alias tipe dari generator (mis. `PostPage`)",
            );
        }
        visit::visit_angle_bracketed_generic_arguments(self, node);
    }

    fn visit_type_reference(&mut self, node: &'a TypeReference) {
        self.report(
            node,
            "L002",
            "Tanda `&` pada tipe parameter tidak diizinkan oleh Piagam",
            "Oper nilai langsung atau gunakan fungsi ambient (`db()`, `user()`)",
        );
        visit::visit_type_reference(self, node);
    }

    fn visit_expr_reference(&mut self, node: &'a syn::ExprReference) {
        self.report(
            node,
            "L002",
            "Tanda `&` pada argumen ekspresi ditemukan",
            "Oper nilai langsung atau gunakan fungsi ambient",
        );
        visit::visit_expr_reference(self, node);
    }

    fn visit_expr_closure(&mut self, node: &'a ExprClosure) {
        if matches!(
            self.role,
            FileRole::Controller | FileRole::Service | FileRole::Repository
        ) {
            self.report(
                node,
                "L003",
                "Closure (`|x| ...`) tidak diizinkan di controller, service, atau repository",
                "Pakai `where_opt`, `#[filter]`, atau helper bawaan",
            );
        }
        visit::visit_expr_closure(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'a ExprMethodCall) {
        if node.method == "unwrap" || node.method == "expect" {
            self.report(
                &node.method,
                "L004",
                "Pemanggilan `unwrap()` atau `expect()` dapat memicu panic",
                "Kembalikan `Reply` dan biarkan error mengalir",
            );
        }
        visit::visit_expr_method_call(self, node);
    }

    fn visit_expr_return(&mut self, node: &'a ExprReturn) {
        if self.role == FileRole::Controller {
            self.report(
                node,
                "L005",
                "Pernyataan `return` eksplisit di dalam controller",
                "Pakai ekspresi akhir tanpa `return`",
            );
        }
        visit::visit_expr_return(self, node);
    }

    fn visit_expr_call(&mut self, node: &'a syn::ExprCall) {
        if let Expr::Path(ep) = node.func.as_ref() {
            let segs: Vec<String> = ep.path.segments.iter().map(|s| s.ident.to_string()).collect();
            if segs.len() >= 2 && segs[segs.len() - 2] == "tokio" && segs[segs.len() - 1] == "spawn" {
                self.report(
                    ep,
                    "L006",
                    "`tokio::spawn` menghilangkan konteks ambient Pakem",
                    "Pakai `pakem::spawn`",
                );
            }
            if self.role == FileRole::Repository
                && segs.len() >= 2
                && segs[segs.len() - 2].ends_with("Service")
            {
                self.report(
                    ep,
                    "L011",
                    "Repository memanggil Service secara langsung",
                    "Balikkan arah dependensi: Service memanggil Repository",
                );
            }
        }
        visit::visit_expr_call(self, node);
    }

    fn visit_expr_macro(&mut self, node: &'a syn::ExprMacro) {
        if node.mac.path.is_ident("format") {
            let tokens = node.mac.tokens.to_string().to_ascii_uppercase();
            if tokens.contains("SELECT ")
                || tokens.contains("INSERT ")
                || tokens.contains("UPDATE ")
                || tokens.contains("DELETE ")
            {
                self.report(
                    node,
                    "L007",
                    "SQL mentah dirakit menggunakan `format!`",
                    "Pakai `DB::raw` dengan parameter `?` dan string literal",
                );
            }
        }
        visit::visit_expr_macro(self, node);
    }

    fn visit_expr_try(&mut self, node: &'a ExprTry) {
        self.try_count_in_fn += 1;
        if self.try_count_in_fn > 1 {
            self.report(
                &node.question_token,
                "L009",
                "Lebih dari satu operator `?` di dalam satu fungsi",
                "Pindahkan ke service atau parameter `FromContext`",
            );
        }
        visit::visit_expr_try(self, node);
    }
}

/// Lint satu sumber berkas Rust menggunakan AST `syn`.
pub fn lint_source(file_path: &Path, source: &str, config: &LintConfig) -> Result<Vec<LintFinding>, String> {
    if is_excluded_path(file_path) {
        return Ok(Vec::new());
    }
    let ast = syn::parse_file(source).map_err(|e| format!("{}: gagal parse Rust: {}", file_path.display(), e))?;
    let mut linter = AstLinter {
        file: file_path.display().to_string(),
        lines: source.lines().collect(),
        role: classify_file(file_path),
        config,
        findings: Vec::new(),
        use_count: 0,
        try_count_in_fn: 0,
        in_fn_sig: false,
        in_local_ty: false,
    };
    linter.visit_file(&ast);
    Ok(linter.findings)
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if !is_excluded_path(&path) {
                collect_rs_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") && !is_excluded_path(&path) {
            out.push(path);
        }
    }
}

/// Jalankan `canting lint` pada direktori target (bawaan `src/app`).
pub fn run_lint(target_dir: Option<&str>) -> i32 {
    let root = Path::new(".");
    let config = LintConfig::load_from_dir(root);
    let scan_path = PathBuf::from(target_dir.unwrap_or("src/app"));
    if !scan_path.exists() {
        println!("Direktori `{}` tidak ditemukan; tidak ada berkas yang diperiksa.", scan_path.display());
        return 0;
    }

    let mut files = Vec::new();
    if scan_path.is_file() {
        files.push(scan_path);
    } else {
        collect_rs_files(&scan_path, &mut files);
    }

    let mut all_findings = Vec::new();
    for file in files {
        match fs::read_to_string(&file) {
            Ok(content) => match lint_source(&file, &content, &config) {
                Ok(mut f) => all_findings.append(&mut f),
                Err(e) => eprintln!("Peringatan parse: {}", e),
            },
            Err(e) => eprintln!("Gagal membaca {}: {}", file.display(), e),
        }
    }

    if all_findings.is_empty() {
        println!("✔ `canting lint`: seluruh berkas mematuhi Piagam Kesederhanaan Pakem.");
        return 0;
    }

    let mut has_error = false;
    for f in &all_findings {
        if f.severity == Severity::Error {
            has_error = true;
        }
        println!("{}", f.format_id());
    }
    if has_error { 1 } else { 0 }
}

// Hindari warning dead_code bila Type tidak dipakai langsung
#[allow(dead_code)]
fn _use_type(_: &Type) {}
