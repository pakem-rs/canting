use colored::*;
use pakem::database::connection::DatabasePool;
use pakem::database::facade::DB;
use pakem::helpers::digits_to_int;
use pakem::helpers::Number;
use std::io::{self, Write};

/// Pecah argumen `--from=tabel.kolom` (atau `skema.tabel.kolom`) menjadi `(tabel, kolom)` yang valid.
pub fn parse_table_col(raw: &str) -> Result<(String, String), String> {
    let trimmed = raw.trim();
    let (table, col) = trimmed
        .rsplit_once('.')
        .ok_or_else(|| "Format `--from` harus `tabel.kolom` (mis. `ap_spj_header.nomor_urut`)".to_string())?;

    let is_safe_ident = |s: &str| {
        !s.is_empty()
            && s.split('.').all(|part| {
                !part.is_empty()
                    && part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_')
            })
    };

    if !is_safe_ident(table) || col.is_empty() || !col.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("Identifier SQL tidak valid pada `--from`: `{}`", raw));
    }

    Ok((table.to_string(), col.to_string()))
}

/// Hitung nilai numerik terbesar dari daftar nilai kolom memakai `digits_to_int`.
pub fn compute_max_from_strings<S: AsRef<str>>(values: &[S]) -> i64 {
    values
        .iter()
        .filter_map(|v| digits_to_int(v.as_ref()))
        .max()
        .unwrap_or(0)
}

/// Jalankan perintah `canting number:seed <name> --from=<table.col> --scope=<scope>`.
pub async fn run_number_seed(name: &str, from: &str, scope: &str, yes: bool) -> Result<(), String> {
    let (table, col) = parse_table_col(from)?;
    let (url, _driver) = crate::migrator::resolve_database_url()?;
    let pool = DatabasePool::connect(&url)
        .await
        .map_err(|e| format!("Gagal terhubung ke database: {}", e))?;

    Number::ensure_table_on(&pool)
        .await
        .map_err(|e| format!("Gagal menyiapkan tabel pakem_sequences: {}", e))?;

    let sql = format!("SELECT {} AS val FROM {}", col, table);
    let rows = DB::raw(&pool, &sql, ())
        .get()
        .await
        .map_err(|e| format!("Gagal membaca `{}.{}`: {}", table, col, e))?;

    let values: Vec<String> = rows
        .iter()
        .filter_map(|r| {
            r.opt_str("val")
                .map(str::to_string)
                .or_else(|| r.opt_int("val").map(|n| n.to_string()))
        })
        .collect();
    let max_val = compute_max_from_strings(&values);

    println!(
        "{}",
        "🔢 Ringkasan Seed Sequence Pakem"
            .bright_purple()
            .bold()
    );
    println!("   • Sequence : {}", name.bright_cyan());
    println!("   • Scope    : {}", if scope.is_empty() { "(kosong / selamanya)" } else { scope }.bright_cyan());
    println!("   • Sumber   : {}.{}", table, col);
    println!("   • Nilai max: {}", max_val.to_string().bright_green());

    if !yes {
        print!("   Simpan nilai awal `last_value = {}` ke `pakem_sequences`? (Y/N): ", max_val);
        let _ = io::stdout().flush();
        let mut ans = String::new();
        io::stdin()
            .read_line(&mut ans)
            .map_err(|e| format!("Gagal membaca input konfirmasi: {}", e))?;
        let trimmed = ans.trim().to_ascii_lowercase();
        if !matches!(trimmed.as_str(), "y" | "yes") {
            println!("   {} Dibatalkan.", "ℹ️".blue());
            return Ok(());
        }
    }

    Number::seed_on(&pool, name, scope, max_val)
        .await
        .map_err(|e| format!("Gagal menyimpan seed ke pakem_sequences: {}", e))?;
    println!(
        "   {} Sequence `{}` (scope `{}`) berhasil di-seed ke {}.",
        "✅".green(),
        name,
        scope,
        max_val
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_table_col_and_compute_max() {
        assert_eq!(
            parse_table_col("ap_spj_header.nomor_urut").unwrap(),
            ("ap_spj_header".to_string(), "nomor_urut".to_string())
        );
        assert_eq!(
            parse_table_col("dbo.ap_spj_header.nomor_urut").unwrap(),
            ("dbo.ap_spj_header".to_string(), "nomor_urut".to_string())
        );
        assert!(parse_table_col("tanpa_titik").is_err());
        assert!(parse_table_col("users; DROP TABLE x.id").is_err());

        assert_eq!(compute_max_from_strings(&["SPJ-0005", "0019", "abc"]), 19);
        assert_eq!(compute_max_from_strings::<&str>(&[]), 0);
    }
}
