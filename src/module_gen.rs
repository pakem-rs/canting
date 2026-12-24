//! Generator modul atomik (`canting make:module <feature> [--mode dto|dynamic] [--force]`).

use std::fs;
use std::path::Path;

fn to_snake_case(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_underscore = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() && !out.is_empty() && !prev_underscore {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
            prev_underscore = false;
        } else if !out.is_empty() && !prev_underscore {
            out.push('_');
            prev_underscore = true;
        }
    }
    out.trim_matches('_').to_string()
}

fn to_pascal_case(snake: &str) -> String {
    snake
        .split('_')
        .filter(|s| !s.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

pub fn generate_module(
    base_dir: &Path,
    feature: &str,
    mode: &str,
    force: bool,
) -> Result<String, String> {
    let snake = to_snake_case(feature);
    if snake.is_empty() {
        return Err("Nama modul tidak valid (harus mengandung huruf/angka)".to_string());
    }
    let pascal = to_pascal_case(&snake);
    let mode_norm = mode.trim().to_ascii_lowercase();
    if mode_norm != "dto" && mode_norm != "dynamic" {
        return Err(format!(
            "Mode '{}' tidak dikenal. Gunakan `dto` atau `dynamic`.",
            mode
        ));
    }

    let mod_dir = base_dir.join("src").join("modules").join(&snake);
    fs::create_dir_all(&mod_dir)
        .map_err(|e| format!("Gagal membuat folder '{}': {e}", mod_dir.display()))?;

    let files: [(&str, String); 4] = if mode_norm == "dto" {
        [
            (
                "mod.rs",
                format!(
                    "//! Modul atomik `{snake}` (Metode A — Typed DTO).\n//!\n//! Atomic module `{snake}` (Method A — Typed DTO).\n\npub mod controller;\npub mod dto;\npub mod service;\n"
                ),
            ),
            (
                "dto.rs",
                format!(
                    "use pakem::prelude::*;\nuse serde::{{Deserialize, Serialize}};\n\n/// Kontrak request utama untuk `{snake}` (Metode A - Typed DTO).\n///\n/// Main request contract for `{snake}` (Method A - Typed DTO).\n#[derive(Debug, Deserialize)]\npub struct {pascal}RequestDto {{\n    /// Nama atau label data utama. / Primary item name or label.\n    pub name: String,\n    /// Field tambahan dinamis opsional. / Optional dynamic extra fields.\n    #[serde(flatten)]\n    pub extra: JsonMap,\n}}\n\n/// Kontrak respons aman untuk `{snake}`.\n///\n/// Safe response contract for `{snake}`.\n#[derive(Debug, Serialize)]\npub struct {pascal}ResponseDto {{\n    /// Identifier hasil proses. / Processed record identifier.\n    pub id: String,\n    /// Status singkat operasi. / Short operation status.\n    pub status: &'static str,\n}}\n"
                ),
            ),
            (
                "controller.rs",
                format!(
                    "use super::dto::{{{pascal}RequestDto, {pascal}ResponseDto}};\nuse super::service;\nuse pakem::prelude::*;\n\n/// Menyimpan data `{snake}` melalui Typed DTO.\n///\n/// Stores `{snake}` data via a validated Typed DTO.\npub async fn store(req: Request, dto: {pascal}RequestDto) -> PakemResult<Response> {{\n    let id = service::store(req.db(), &dto).await?;\n    Ok(Json({pascal}ResponseDto {{ id, status: \"ok\" }}).into_response())\n}}\n"
                ),
            ),
            (
                "service.rs",
                format!(
                    "use super::dto::{pascal}RequestDto;\nuse pakem::prelude::*;\n\n/// Memproses logika bisnis `{snake}` berbasis Typed DTO.\n///\n/// Executes `{snake}` business logic from a Typed DTO.\npub async fn store(_db: &DatabasePool, dto: &{pascal}RequestDto) -> PakemResult<String> {{\n    Ok(format!(\"{snake}-{{}}\", dto.name))\n}}\n"
                ),
            ),
        ]
    } else {
        [
            (
                "mod.rs",
                format!(
                    "//! Modul atomik `{snake}` (Metode B — `PakemData` dinamis).\n//!\n//! Atomic module `{snake}` (Method B — dynamic `PakemData`).\n\npub mod controller;\npub mod dto;\npub mod service;\n"
                ),
            ),
            (
                "dto.rs",
                format!(
                    "use serde::Serialize;\n\n/// Kontrak respons aman untuk `{snake}`.\n///\n/// Safe response contract for `{snake}`.\n#[derive(Debug, Serialize)]\npub struct {pascal}ResponseDto {{\n    /// Jumlah item yang diproses. / Number of processed items.\n    pub total_item: usize,\n    /// Status singkat operasi. / Short operation status.\n    pub status: &'static str,\n}}\n"
                ),
            ),
            (
                "controller.rs",
                format!(
                    "use super::dto::{pascal}ResponseDto;\nuse super::service;\nuse pakem::prelude::*;\n\n/// Menerima payload JSON dinamis `{snake}` secara aman lewat `PakemData`.\n///\n/// Accepts a dynamic `{snake}` JSON payload safely via `PakemData`.\npub async fn store(req: Request, payload: JsonValue) -> PakemResult<Response> {{\n    let data = PakemData::from(payload);\n    let total_item = service::process_dynamic(req.db(), &data).await?;\n    Ok(Json({pascal}ResponseDto {{ total_item, status: \"ok\" }}).into_response())\n}}\n"
                ),
            ),
            (
                "service.rs",
                format!(
                    "use pakem::prelude::*;\n\n/// Memproses batch payload dinamis `{snake}` secara zero-copy (`raw_chunks`).\n///\n/// Processes dynamic `{snake}` payload batches zero-copy (`raw_chunks`).\npub async fn process_dynamic(_db: &DatabasePool, data: &PakemData) -> PakemResult<usize> {{\n    let mut total = 0usize;\n    for batch in data.raw_chunks(\"items\", 50) {{\n        total += batch.len();\n    }}\n    Ok(total)\n}}\n"
                ),
            ),
        ]
    };

    for (name, _) in &files {
        let target = mod_dir.join(name);
        if target.exists() && !force {
            return Err(format!(
                "File '{}' sudah ada. Gunakan `--force` untuk menimpa.",
                target.display()
            ));
        }
    }

    for (name, content) in files {
        let target = mod_dir.join(name);
        fs::write(&target, content)
            .map_err(|e| format!("Gagal menulis '{}': {e}", target.display()))?;
    }

    Ok(mod_dir.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn make_module_generates_dto_and_dynamic_and_refuses_overwrite() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("canting_mod_gen_{nanos}"));
        fs::create_dir_all(&dir).unwrap();

        generate_module(&dir, "gudangFarmasi", "dto", false).unwrap();
        let dto = fs::read_to_string(dir.join("src/modules/gudang_farmasi/dto.rs")).unwrap();
        assert!(dto.contains("pub struct GudangFarmasiRequestDto"));
        assert!(dto.contains("JsonMap"));

        // Overwrite without --force rejected
        assert!(generate_module(&dir, "gudang_farmasi", "dto", false).is_err());

        // Dynamic mode
        generate_module(&dir, "webhook_bpjs", "dynamic", false).unwrap();
        let svc = fs::read_to_string(dir.join("src/modules/webhook_bpjs/service.rs")).unwrap();
        assert!(svc.contains("raw_chunks"));

        let _ = fs::remove_dir_all(&dir);
    }
}
