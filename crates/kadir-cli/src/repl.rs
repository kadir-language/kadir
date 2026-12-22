//! KADİR etkileşimli modu (REPL).
//!
//! Biriken oturum derlemesi kullanır: her satır/blok önceki tüm değişkenleri,
//! türleri ve tanımlanmış işleri koruyarak `kadir-sema` + `CraneliftBackend`
//! üzerinden gerçek makine koduna derlenir ve çalıştırılır.

use crate::{SURUM, link_executable};
use kadir_codegen::Backend;
use kadir_codegen::cranelift::CraneliftBackend;
use kadir_diagnostics::{Severity, SourceMap};
use std::io::{self, BufRead, Write};
use std::process::{Command, ExitCode};
use target_lexicon::Triple;

const TUR_ISARETI: &str = "__KADIR_REPL_TUR_9F2A__";

fn blok_derinligi_degisimi(satir: &str) -> i32 {
    let trimmed = satir.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return 0;
    }
    let mut delta = 0;
    if trimmed.ends_with(':') {
        delta += 1;
    }
    if trimmed == "tamamdır." || trimmed == "tamamdır" {
        delta -= 1;
    }
    delta
}

fn compile_session(src: &str) -> Result<Vec<u8>, String> {
    let normalized = kadir_morphology::normalize(src);
    let sm = SourceMap::new("<oturum>".to_string(), normalized);
    let parsed = kadir_syntax::parse(&sm.text);
    let mut err_buf = String::new();
    let mut has_err = false;
    for d in &parsed.diagnostics {
        if d.severity == Severity::Hata {
            has_err = true;
        }
        err_buf.push_str(&sm.render(d));
    }
    if has_err {
        return Err(err_buf);
    }
    let checked = kadir_sema::check(&parsed.program, &sm);
    for d in &checked.diagnostics {
        if d.severity == Severity::Hata {
            has_err = true;
        }
        err_buf.push_str(&sm.render(d));
    }
    if has_err {
        return Err(err_buf);
    }
    let ir = kadir_ir::lower(&checked.program, &sm);
    if let Err(e) = kadir_ir::verify(&ir) {
        return Err(format!("İç derleyici hatası (IR doğrulama): {e}\n"));
    }
    CraneliftBackend
        .emit_object(&ir, &Triple::host())
        .map_err(|e| format!("Kod üretim hatası: {e}\n"))
}

pub fn eval_turn(history: &[String], input: &str) -> Result<String, String> {
    let mut full = String::new();
    for h in history {
        full.push_str(h);
        full.push('\n');
    }
    full.push_str(&format!("\"{TUR_ISARETI}\" de.\n"));
    full.push_str(input);
    full.push('\n');

    let obj = compile_session(&full)?;
    let exe_path = std::env::temp_dir().join(format!("kadir_repl_{}", std::process::id()));
    link_executable(&obj, &exe_path).map_err(|e| format!("Bağlama hatası: {e}\n"))?;
    let out = Command::new(&exe_path)
        .output()
        .map_err(|e| format!("Çalıştırma hatası: {e}\n"))?;
    let _ = std::fs::remove_file(&exe_path);

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        return Err(if stderr.is_empty() {
            "Program çalışma zamanı hatasıyla sonlandı.\n".to_string()
        } else {
            stderr.to_string()
        });
    }
    let marker_line = format!("{TUR_ISARETI}\n");
    let after = if let Some(pos) = stdout.find(&marker_line) {
        &stdout[pos + marker_line.len()..]
    } else {
        &stdout
    };
    Ok(after.to_string())
}

pub fn run_repl() -> ExitCode {
    println!("KADİR {SURUM} — Etkileşimli Mod");
    println!("Çıkmak için `çık.`, oturumu sıfırlamak için `:temizle` yaz.");

    let stdin = io::stdin();
    let mut lines = stdin.lock().lines();
    let mut history: Vec<String> = Vec::new();
    let mut buf = String::new();
    let mut depth: i32 = 0;

    loop {
        if depth > 0 {
            print!(".. ");
        } else {
            print!("> ");
        }
        let _ = io::stdout().flush();

        let Some(Ok(line)) = lines.next() else {
            println!();
            break;
        };
        let trimmed = line.trim();
        if depth == 0 {
            if matches!(trimmed, "çık" | "çık." | ":çık" | "exit" | "quit") {
                break;
            }
            if trimmed == ":temizle" {
                history.clear();
                println!("Oturum temizlendi.");
                continue;
            }
            if trimmed == ":yardım" {
                println!("Komutlar: `çık.` (çıkış), `:temizle` (oturumu sıfırla).");
                continue;
            }
            if trimmed.is_empty() {
                continue;
            }
        }

        if !buf.is_empty() {
            buf.push('\n');
        }
        buf.push_str(&line);
        depth = (depth + blok_derinligi_degisimi(&line)).max(0);

        if depth > 0 {
            continue;
        }

        let input = std::mem::take(&mut buf);
        match eval_turn(&history, &input) {
            Ok(out) => {
                if !out.is_empty() {
                    print!("{out}");
                    let _ = io::stdout().flush();
                }
                // Yalnızca `de.` çıktısı üretmeyen veya tanım/güncelleme/iş içerenleri geçmişte tutabiliriz,
                // ancak `TUR_ISARETI` sayesinde geçmişteki tüm ifadeler güvenle korunur.
                history.push(input);
            }
            Err(e) => {
                eprint!("{e}");
            }
        }
    }

    ExitCode::SUCCESS
}
