//! `kadir` komut satırı derleyicisi.

mod agac_ozeti;
mod arsiv;
#[cfg(test)]
mod asama10_tests;
#[cfg(test)]
mod asama9e_tests;
#[cfg(test)]
mod asama9f_tests;
#[cfg(test)]
mod asama9g_tests;
mod cozucu;
mod depo;
mod imza;
mod islem;
mod kilit;
mod manifest;
mod onbellek;
mod paket_cli;
mod paket_yukleyici;
mod proje;
mod repl;

use kadir_codegen::Backend;
use kadir_codegen::cranelift::CraneliftBackend;
use kadir_diagnostics::{Diagnostic, Severity, SourceMap};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use target_lexicon::Triple;

pub const SURUM: &str = env!("CARGO_PKG_VERSION");

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return repl::run_repl();
    }
    match args[0].as_str() {
        "derle" => cmd_derle(&args[1..]),
        "çalıştır" | "calistir" => cmd_calistir(&args[1..]),
        "denetle" => cmd_denetle(&args[1..]),
        "ir" => cmd_ir(&args[1..]),
        "asm" => cmd_asm(&args[1..]),
        "yeni" => proje::cmd_yeni(&args[1..]),
        "paket" => paket_cli::cmd_paket(&args[1..]),
        "paketle" => proje::cmd_paketle(&args[1..]),
        "test" => proje::cmd_test(&args[1..]),
        "biçimle" | "bicimle" => proje::cmd_bicimle(&args[1..]),
        "bilgi" => {
            cmd_bilgi();
            ExitCode::SUCCESS
        }
        "--sürüm" | "--surum" | "-V" | "--version" => {
            println!("kadir {SURUM}");
            ExitCode::SUCCESS
        }
        "-h" | "--help" | "--yardım" | "yardım" => {
            yardim();
            ExitCode::SUCCESS
        }
        diger => {
            eprintln!("Bilinmeyen komut: `{diger}`.");
            yardim();
            ExitCode::from(2)
        }
    }
}

fn yardim() {
    println!(
        "KADİR Programlama Dili Derleyicisi ({SURUM})

Kullanım:
  kadir                                 Etkileşimli modu (REPL) başlatır
  kadir derle <dosya.ak> [-o <çıktı>]   Yerel çalıştırılabilir dosya üretir
  kadir çalıştır [dosya.ak]             Programı (veya kadir.toml girişini) çalıştırır
  kadir denetle <dosya.ak>              Çalıştırmadan hataları denetler
  kadir ir <dosya.ak>                   KADİR IR ara temsilini gösterir
  kadir asm <dosya.ak>                  Üretilen makine kodunu (assembly) gösterir
  kadir yeni [tür] <proje>              Yeni proje (konsol/masaustu/android/ios)
  kadir paket <alt-komut>               Paket yöneticisi (ekle/kur/kaldır/güncelle/listele/bilgi/denetle/temizle)
  kadir paketle                         kadir.toml hedefine göre paketler
  kadir test [yol]                      Proje testlerini çalıştırır
  kadir biçimle <yol>                   `.ak` dosyalarını biçimler
  kadir bilgi                           Derleyici ve sistem bilgilerini gösterir
  kadir --sürüm                         Sürümü gösterir"
    );
}

fn cmd_bilgi() {
    println!("KADİR {SURUM}");
    println!("Hedef mimari : {}", Triple::host());
    println!("Arka uç      : Cranelift");
    println!("Runtime ABI  : v{}", kadir_runtime::kadir_abi_surumu());
    match find_runtime_lib() {
        Ok(p) => println!("Runtime lib  : {}", p.display()),
        Err(e) => println!("Runtime lib  : bulunamadı ({e})"),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DerleHedef {
    Yerel,
    Wasm,
    Windows,
    Macos,
    Android,
    Ios,
}

fn parse_compile_args(
    args: &[String],
    need_out: bool,
) -> Result<(PathBuf, Option<PathBuf>, DerleHedef), String> {
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut hedef = DerleHedef::Yerel;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" => {
                i += 1;
                if i >= args.len() {
                    return Err("`-o` seçeneğinden sonra çıktı dosya adını vermelisin.".into());
                }
                output = Some(PathBuf::from(&args[i]));
            }
            "--hedef" => {
                i += 1;
                if i >= args.len() {
                    return Err(
                        "`--hedef` seçeneğinden sonra `yerel`, `windows`, `macos`, `android`, `ios` veya `wasm` yazmalısın.".into(),
                    );
                }
                hedef = match args[i].as_str() {
                    "wasm" => DerleHedef::Wasm,
                    "yerel" | "native" | "linux" => DerleHedef::Yerel,
                    "windows" => DerleHedef::Windows,
                    "macos" => DerleHedef::Macos,
                    "android" => DerleHedef::Android,
                    "ios" => DerleHedef::Ios,
                    d => return Err(format!("Bilinmeyen hedef `{d}`.")),
                };
            }
            s if s.starts_with('-') => {
                return Err(format!("Bilinmeyen seçenek: `{s}`."));
            }
            s => {
                if input.is_some() {
                    return Err(format!("Birden fazla giriş dosyası verdin (`{s}`)."));
                }
                input = Some(PathBuf::from(s));
            }
        }
        i += 1;
    }
    let inp = input.ok_or_else(|| "Bir `.ak` kaynak dosyası belirtmelisin.".to_string())?;
    let out = if need_out {
        Some(output.unwrap_or_else(|| {
            let stem = inp
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("program");
            match hedef {
                DerleHedef::Wasm => PathBuf::from(format!("{stem}.wasm")),
                DerleHedef::Windows => PathBuf::from(format!("{stem}.obj")),
                DerleHedef::Macos | DerleHedef::Android | DerleHedef::Ios => {
                    PathBuf::from(format!("{stem}.o"))
                }
                DerleHedef::Yerel => PathBuf::from(stem),
            }
        }))
    } else {
        output
    };
    Ok((inp, out, hedef))
}

fn read_source(path: &Path) -> Result<SourceMap, String> {
    let bytes = std::fs::read(path)
        .map_err(|e| format!("`{}` dosyasını okuyamadım: {e}", path.display()))?;
    let raw = String::from_utf8(bytes)
        .map_err(|_| format!("`{}` dosyası geçerli UTF-8 metni değil.", path.display()))?;
    let normalized = kadir_morphology::normalize(&raw);
    Ok(SourceMap::new(path.display().to_string(), normalized))
}

fn print_diags(sm: &SourceMap, diags: &[Diagnostic]) -> bool {
    let mut has_err = false;
    for d in diags {
        if d.severity == Severity::Hata {
            has_err = true;
        }
        eprint!("{}", sm.render(d));
    }
    has_err
}

fn compile_to_ir(path: &Path) -> Result<(SourceMap, kadir_ir::Module), ExitCode> {
    compile_to_ir_with_trust(path, &imza::GuvenKoku::uretim_varsayilani())
}

pub(crate) fn compile_to_ir_with_trust(
    path: &Path,
    guven_koku: &imza::GuvenKoku,
) -> Result<(SourceMap, kadir_ir::Module), ExitCode> {
    let sm = match read_source(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Hata: {e}");
            return Err(ExitCode::from(1));
        }
    };
    let parsed = kadir_syntax::parse(&sm.text);
    let parse_err = print_diags(&sm, &parsed.diagnostics);
    if parse_err {
        return Err(ExitCode::from(1));
    }
    let (modules, root_visible) =
        match paket_yukleyici::yukle_proje_modulleri(path, &parsed.program, guven_koku) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("Hata: {e}");
                return Err(ExitCode::from(1));
            }
        };
    let checked =
        kadir_sema::check_with_module_graph(&parsed.program, &modules, &root_visible, &sm);
    let sema_err = print_diags(&sm, &checked.diagnostics);
    if sema_err {
        return Err(ExitCode::from(1));
    }
    let ir = kadir_ir::lower(&checked.program, &sm);
    if let Err(e) = kadir_ir::verify(&ir) {
        eprintln!("İç derleyici hatası (IR doğrulama): {e}");
        return Err(ExitCode::from(2));
    }
    Ok((sm, ir))
}

fn find_runtime_lib() -> Result<PathBuf, String> {
    if let Ok(p) = std::env::var("KADIR_RUNTIME_LIB") {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Ok(pb);
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for anc in dir.ancestors().take(6) {
            for cand in [
                anc.join("libkadir_runtime.a"),
                anc.join("release/libkadir_runtime.a"),
                anc.join("debug/libkadir_runtime.a"),
            ] {
                if cand.is_file() {
                    return Ok(cand);
                }
            }
        }
    }
    for cand in [
        Path::new("target/release/libkadir_runtime.a"),
        Path::new("target/debug/libkadir_runtime.a"),
    ] {
        if cand.is_file() {
            return Ok(cand.to_path_buf());
        }
    }
    Err("`libkadir_runtime.a` bulunamadı. Önce `cargo build -p kadir-runtime` çalıştırın veya `KADIR_RUNTIME_LIB` ayarlayın.".into())
}

static LINK_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

struct GeciciDosyaGuard(Option<PathBuf>);

impl GeciciDosyaGuard {
    fn disarms(&mut self) {
        self.0 = None;
    }
}

impl Drop for GeciciDosyaGuard {
    fn drop(&mut self) {
        if let Some(ref p) = self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

fn benzersiz_dosya_olustur_ve_yaz(
    dir: &Path,
    onek: &str,
    uzanti: &str,
    icerik: &[u8],
) -> Result<(PathBuf, GeciciDosyaGuard), String> {
    use std::io::Write;
    let pid = std::process::id();
    for _ in 0..64 {
        let seq = LINK_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let yol = dir.join(format!("{onek}_{pid}_{nanos}_{seq}.{uzanti}"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&yol)
        {
            Ok(mut f) => {
                let guard = GeciciDosyaGuard(Some(yol.clone()));
                if !icerik.is_empty() {
                    f.write_all(icerik).and_then(|()| f.flush()).map_err(|e| {
                        format!("Geçici dosya yazılamadı (`{}`): {e}", yol.display())
                    })?;
                }
                return Ok((yol, guard));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(format!(
                    "Geçici dosya oluşturulamadı (`{}`): {e}",
                    yol.display()
                ));
            }
        }
    }
    Err("Benzersiz geçici dosya adı oluşturulamadı.".into())
}

pub fn link_executable(obj_bytes: &[u8], out_path: &Path) -> Result<(), String> {
    let rt_lib = find_runtime_lib()?;
    let tmp_dir = std::env::temp_dir();
    let (obj_path, _obj_guard) =
        benzersiz_dosya_olustur_ve_yaz(&tmp_dir, "kadir_obj", "o", obj_bytes)?;

    let out_dir = out_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let (tmp_out_path, mut tmp_out_guard) =
        benzersiz_dosya_olustur_ve_yaz(out_dir, ".kadir_elf_tmp", "out", &[])?;

    let status = Command::new("cc")
        .arg(&obj_path)
        .arg(&rt_lib)
        .arg("-o")
        .arg(&tmp_out_path)
        .arg("-lm")
        .arg("-lpthread")
        .arg("-ldl")
        .status()
        .map_err(|e| format!("Bağlayıcı (`cc`) çalıştırılamadı: {e}"))?;

    if !status.success() {
        return Err(format!("Bağlayıcı (`cc`) hata koduyla çıktı: {status}"));
    }

    std::fs::rename(&tmp_out_path, out_path).map_err(|e| {
        format!(
            "Üretilen çalıştırılabilir dosya taşınamadı (`{}`): {e}",
            out_path.display()
        )
    })?;
    tmp_out_guard.disarms();
    Ok(())
}

fn cmd_denetle(args: &[String]) -> ExitCode {
    let (inp, _, _) = match parse_compile_args(args, false) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("Hata: {e}");
            return ExitCode::from(2);
        }
    };
    match compile_to_ir(&inp) {
        Ok(_) => {
            println!("Sorun yok.");
            ExitCode::SUCCESS
        }
        Err(c) => c,
    }
}

fn cmd_ir(args: &[String]) -> ExitCode {
    let (inp, _, _) = match parse_compile_args(args, false) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("Hata: {e}");
            return ExitCode::from(2);
        }
    };
    match compile_to_ir(&inp) {
        Ok((_, ir)) => {
            print!("{}", kadir_ir::print(&ir));
            ExitCode::SUCCESS
        }
        Err(c) => c,
    }
}

fn cmd_asm(args: &[String]) -> ExitCode {
    let (inp, _, _) = match parse_compile_args(args, false) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("Hata: {e}");
            return ExitCode::from(2);
        }
    };
    let (_, ir) = match compile_to_ir(&inp) {
        Ok(x) => x,
        Err(c) => return c,
    };
    let obj = match CraneliftBackend.emit_object(&ir, &Triple::host()) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Kod üretim hatası: {e}");
            return ExitCode::from(2);
        }
    };
    let (tmp, _guard) =
        match benzersiz_dosya_olustur_ve_yaz(&std::env::temp_dir(), "kadir_asm", "o", &obj) {
            Ok(x) => x,
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::from(2);
            }
        };
    let out = Command::new("objdump").arg("-d").arg(&tmp).status();
    match out {
        Ok(s) if s.success() => ExitCode::SUCCESS,
        _ => {
            eprintln!("`objdump` çalıştırılamadı.");
            ExitCode::from(1)
        }
    }
}

pub fn cmd_derle(args: &[String]) -> ExitCode {
    let (inp, out, hedef) = match parse_compile_args(args, true) {
        Ok((i, Some(o), h)) => (i, o, h),
        Ok(_) => unreachable!(),
        Err(e) => {
            eprintln!("Hata: {e}");
            return ExitCode::from(2);
        }
    };
    let (_, ir) = match compile_to_ir(&inp) {
        Ok(x) => x,
        Err(c) => return c,
    };
    if hedef == DerleHedef::Wasm {
        let fname = out
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("program.wasm");
        let emitted = match kadir_codegen::wasm::emit_wasm(&ir, fname) {
            Ok(e) => e,
            Err(e) => {
                eprintln!("Wasm üretim hatası: {e}");
                return ExitCode::from(2);
            }
        };
        if let Err(e) = std::fs::write(&out, &emitted.wasm_bytes) {
            eprintln!("Wasm dosyası yazılamadı: {e}");
            return ExitCode::from(2);
        }
        let js_path = out.with_extension("js");
        let html_path = out.with_extension("html");
        let _ = std::fs::write(&js_path, &emitted.js_bridge);
        let _ = std::fs::write(&html_path, &emitted.html_template);
        return ExitCode::SUCCESS;
    }
    let triple: Triple = match hedef {
        DerleHedef::Yerel => Triple::host(),
        DerleHedef::Windows => "x86_64-pc-windows-gnu".parse().unwrap(),
        DerleHedef::Macos => "aarch64-apple-darwin".parse().unwrap(),
        DerleHedef::Android => "aarch64-linux-android".parse().unwrap(),
        DerleHedef::Ios => "aarch64-apple-ios".parse().unwrap(),
        DerleHedef::Wasm => unreachable!(),
    };
    let obj = match CraneliftBackend.emit_object(&ir, &triple) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Kod üretim hatası: {e}");
            return ExitCode::from(2);
        }
    };
    if hedef != DerleHedef::Yerel {
        if let Some(p) = out.parent()
            && !p.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(p);
        }
        if let Err(e) = std::fs::write(&out, &obj) {
            eprintln!("Çapraz derleme nesne dosyası yazılamadı: {e}");
            return ExitCode::from(2);
        }
        println!(
            "Çapraz hedef ({triple}) için nesne dosyası üretildi: {} ({} bayt). Bağlama için hedef platform SDK/bağlayıcısı gereklidir.",
            out.display(),
            obj.len()
        );
        return ExitCode::SUCCESS;
    }
    if let Err(e) = link_executable(&obj, &out) {
        eprintln!("Bağlama hatası: {e}");
        return ExitCode::from(2);
    }
    ExitCode::SUCCESS
}

fn cmd_calistir(args: &[String]) -> ExitCode {
    let inp = if args.is_empty() {
        match proje::read_entry_from_manifest() {
            Some(p) => p,
            None => {
                eprintln!(
                    "Hata: Bir `.ak` kaynak dosyası belirtmelisin (veya `kadir.toml` içinde `giris` tanımla)."
                );
                return ExitCode::from(2);
            }
        }
    } else {
        match parse_compile_args(args, false) {
            Ok((i, _, _)) => i,
            Err(e) => {
                eprintln!("Hata: {e}");
                return ExitCode::from(2);
            }
        }
    };
    let (_, ir) = match compile_to_ir(&inp) {
        Ok(x) => x,
        Err(c) => return c,
    };
    let obj = match CraneliftBackend.emit_object(&ir, &Triple::host()) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Kod üretim hatası: {e}");
            return ExitCode::from(2);
        }
    };
    let exe = std::env::temp_dir().join(format!("kadir_run_{}", std::process::id()));
    if let Err(e) = link_executable(&obj, &exe) {
        eprintln!("Bağlama hatası: {e}");
        return ExitCode::from(2);
    }
    let status = Command::new(&exe).status();
    let _ = std::fs::remove_file(&exe);
    match status {
        Ok(s) => ExitCode::from(s.code().unwrap_or(1) as u8),
        Err(e) => {
            eprintln!("Program çalıştırılamadı: {e}");
            ExitCode::from(1)
        }
    }
}

pub fn compile_and_run_file(path: &Path, leak_check: bool) -> Result<(), String> {
    let (_, ir) = compile_to_ir(path).map_err(|_| format!("`{}` derlenemedi.", path.display()))?;
    let obj = CraneliftBackend
        .emit_object(&ir, &Triple::host())
        .map_err(|e| format!("Kod üretim hatası: {e}"))?;
    let exe = std::env::temp_dir().join(format!("kadir_test_{}", std::process::id()));
    link_executable(&obj, &exe)?;
    let mut cmd = Command::new(&exe);
    if leak_check {
        cmd.env("KADIR_LEAK_CHECK", "1");
    }
    let out = cmd
        .output()
        .map_err(|e| format!("Çalıştırma hatası: {e}"))?;
    let _ = std::fs::remove_file(&exe);
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).to_string());
    }
    Ok(())
}

#[cfg(test)]
mod asama9b_tests {
    use crate::kilit::{KILIT_SURUMU, KilitDosyasi, KilitPaketi};
    use crate::manifest::{Manifest, ProjeTuru, sha256_hex};

    fn dummy_hash(ch: char) -> String {
        std::iter::repeat_n(ch, 64).collect()
    }

    #[test]
    fn manifest_gecerli_ve_hatali_durumlar() {
        // 1. Mevcut eski uygulama manifesti
        let eski = "[paket]\nad = \"deneme\"\nsurum = \"0.1.0\"\ntur = \"konsol\"\ngiris = \"src/ana.ak\"\n\n[platform]\nkimlik = \"org.kadir.deneme\"\n";
        let m_eski = Manifest::parse_and_validate(eski, None).unwrap();
        assert_eq!(m_eski.tur, ProjeTuru::Konsol);
        assert_eq!(m_eski.platform_kimlik.as_deref(), Some("org.kadir.deneme"));
        assert!(m_eski.kimlik.is_none());

        // 2. Geçerli yeni kütüphane manifesti + 3. Geçerli bağımlılık tablosu
        let kutup = r#"
[paket]
ad = "ornek-matematik"
kimlik = "org.kadir.matematik"
surum = "1.2.0"
tur = "kutuphane"
aciklama = "Matematik"
yayimci = "Kadir"
lisans = "MIT"
kadir_surumu = ">=0.8.0, <1.0.0"
giris = "src/ana.ak"

[moduller]
vektor = "src/vektor.ak"
matris = "src/matris.ak"

[bagimliliklar]
temel-sayi = "^1.0.0"
metin-araclari = { kimlik = "org.kadir.metin", surum = "=2.0.1" }
"#;
        let m_kut = Manifest::parse_and_validate(kutup, None).unwrap();
        assert_eq!(m_kut.tur, ProjeTuru::Kutuphane);
        assert_eq!(m_kut.kimlik.as_deref(), Some("org.kadir.matematik"));
        assert_eq!(m_kut.moduller.len(), 2);
        assert_eq!(m_kut.bagimliliklar.len(), 2);

        // 4. Hatalı TOML
        assert_eq!(
            Manifest::parse_and_validate("[paket\nad = \"a\"", None)
                .unwrap_err()
                .kod,
            "K0401"
        );
        // 5. Eksik zorunlu alan (kütüphanede kimlik/lisans eksik)
        assert_eq!(
            Manifest::parse_and_validate(
                "[paket]\nad = \"a\"\nsurum = \"1.0.0\"\ntur = \"kutuphane\"\ngiris = \"src/ana.ak\"",
                None
            )
            .unwrap_err()
            .kod,
            "K0405"
        );
        // 6. Yanlış alan türü
        assert_eq!(
            Manifest::parse_and_validate(
                "[paket]\nad = 123\nsurum = \"1.0.0\"\ngiris = \"src/ana.ak\"",
                None
            )
            .unwrap_err()
            .kod,
            "K0402"
        );
        // 7. Geçersiz paket adı
        assert_eq!(
            Manifest::parse_and_validate(
                "[paket]\nad = \"BüyükAd\"\nsurum = \"1.0.0\"\ngiris = \"src/ana.ak\"",
                None
            )
            .unwrap_err()
            .kod,
            "K0403"
        );
        // 8. Geçersiz paket kimliği
        assert_eq!(
            Manifest::parse_and_validate(
                "[paket]\nad = \"a\"\nkimlik = \"tekkelime\"\nsurum = \"1.0.0\"\ntur = \"kutuphane\"\nlisans = \"MIT\"\ngiris = \"src/ana.ak\"",
                None
            )
            .unwrap_err()
            .kod,
            "K0404"
        );
        // 9. Hatalı sürüm
        assert_eq!(
            Manifest::parse_and_validate(
                "[paket]\nad = \"a\"\nsurum = \"1.2\"\ngiris = \"src/ana.ak\"",
                None
            )
            .unwrap_err()
            .kod,
            "K0406"
        );
        // 10. Hatalı derleyici sürüm aralığı
        assert_eq!(
            Manifest::parse_and_validate(
                "[paket]\nad = \"a\"\nsurum = \"1.0.0\"\nkadir_surumu = \"1.0.0\"\ngiris = \"src/ana.ak\"",
                None
            )
            .unwrap_err()
            .kod,
            "K0407"
        );
        // 11. Geçersiz giriş dosyası (yok)
        let tmp = std::env::temp_dir().join("kadir_9b_man_test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        assert_eq!(
            Manifest::parse_and_validate(
                "[paket]\nad = \"a\"\nsurum = \"1.0.0\"\ngiris = \"src/yok.ak\"",
                Some(&tmp)
            )
            .unwrap_err()
            .kod,
            "K0409"
        );
        let _ = std::fs::remove_dir_all(&tmp);

        // 12. Proje klasörü dışına çıkan modül yolu
        assert_eq!(
            Manifest::parse_and_validate(
                "[paket]\nad = \"a\"\nsurum = \"1.0.0\"\ngiris = \"src/ana.ak\"\n[moduller]\nm = \"../gizli.ak\"",
                None
            )
            .unwrap_err()
            .kod,
            "K0408"
        );
        // 13. Yinelenen modül adı
        assert_eq!(
            Manifest::parse_and_validate(
                "[paket]\nad = \"a\"\nsurum = \"1.0.0\"\ngiris = \"src/ana.ak\"\n[moduller]\nm = \"a.ak\"\nm = \"b.ak\"",
                None
            )
            .unwrap_err()
            .kod,
            "K0401"
        );
        // 14. Geçersiz bağımlılık bildirimi
        assert_eq!(
            Manifest::parse_and_validate(
                "[paket]\nad = \"a\"\nsurum = \"1.0.0\"\ngiris = \"src/ana.ak\"\n[bagimliliklar]\ndep = { bilinmeyen = \"x\" }",
                None
            )
            .unwrap_err()
            .kod,
            "K0412"
        );
        // 15. Yayımlanmış pakette (kutuphane) yol bağımlılığı
        assert_eq!(
            Manifest::parse_and_validate(
                "[paket]\nad = \"a\"\nkimlik = \"org.kadir.a\"\nsurum = \"1.0.0\"\ntur = \"kutuphane\"\nlisans = \"MIT\"\ngiris = \"src/ana.ak\"\n[bagimliliklar]\nyerel = { yol = \"../yerel\" }",
                None
            )
            .unwrap_err()
            .kod,
            "K0413"
        );
    }

    #[test]
    fn kilit_dosyasi_dogrulama_ve_deterministik_yazim() {
        let m_hash = dummy_hash('a');
        // 1. Boş kilit dosyası (yalnızca başlık)
        let bos_lock = format!("kilit_surumu = 1\nmanifest_sha256 = \"{m_hash}\"\n");
        let k_bos = KilitDosyasi::parse_and_validate(&bos_lock, Some(&m_hash)).unwrap();
        assert!(k_bos.paketler.is_empty());

        // 2. Geçerli kilit dosyası & 11. Deterministik yazım (sıra bağımsız aynı SHA-256)
        let k = KilitDosyasi {
            kilit_surumu: KILIT_SURUMU,
            manifest_sha256: m_hash.clone(),
            paketler: vec![
                KilitPaketi {
                    ad: "zeta".into(),
                    kimlik: "org.kadir.zeta".into(),
                    surum: crate::manifest::parse_semver("2.0.0", None).unwrap(),
                    kaynak: "merkezi".into(),
                    arsiv_sha256: dummy_hash('1'),
                    agac_sha256: dummy_hash('2'),
                    bagimliliklar: vec!["org.kadir.alfa=1.0.0".into()],
                },
                KilitPaketi {
                    ad: "alfa".into(),
                    kimlik: "org.kadir.alfa".into(),
                    surum: crate::manifest::parse_semver("1.0.0", None).unwrap(),
                    kaynak: "merkezi".into(),
                    arsiv_sha256: dummy_hash('3'),
                    agac_sha256: dummy_hash('4'),
                    bagimliliklar: vec![],
                },
            ],
        };
        let s1 = k.to_deterministic_string();
        let s2 = KilitDosyasi::parse_and_validate(&s1, Some(&m_hash))
            .unwrap()
            .to_deterministic_string();
        assert_eq!(s1, s2);
        assert_eq!(sha256_hex(s1.as_bytes()), sha256_hex(s2.as_bytes()));

        // 3. Bozuk TOML
        assert_eq!(
            KilitDosyasi::parse_and_validate("kilit_surumu = \"bozuk", None)
                .unwrap_err()
                .kod,
            "K0420"
        );
        // 4. Bilinmeyen kilit sürümü
        assert_eq!(
            KilitDosyasi::parse_and_validate(
                &format!("kilit_surumu = 99\nmanifest_sha256 = \"{m_hash}\""),
                None
            )
            .unwrap_err()
            .kod,
            "K0421"
        );
        // 5. Hatalı SHA-256
        assert_eq!(
            KilitDosyasi::parse_and_validate("kilit_surumu = 1\nmanifest_sha256 = \"kisa\"", None)
                .unwrap_err()
                .kod,
            "K0422"
        );
        // 6. Yinelenen paket kimliği
        let dup = format!(
            "kilit_surumu = 1\nmanifest_sha256 = \"{m_hash}\"\n\n[[paketler]]\nad = \"a\"\nkimlik = \"org.kadir.a\"\nsurum = \"1.0.0\"\nkaynak = \"merkezi\"\narsiv_sha256 = \"{0}\"\nagac_sha256 = \"{0}\"\nbagimliliklar = []\n\n[[paketler]]\nad = \"a\"\nkimlik = \"org.kadir.a\"\nsurum = \"1.0.0\"\nkaynak = \"merkezi\"\narsiv_sha256 = \"{0}\"\nagac_sha256 = \"{0}\"\nbagimliliklar = []\n",
            dummy_hash('5')
        );
        assert_eq!(
            KilitDosyasi::parse_and_validate(&dup, None)
                .unwrap_err()
                .kod,
            "K0423"
        );
        // 7. Aynı kimliğin birden fazla sürümü
        let multi_ver = dup.replacen("surum = \"1.0.0\"", "surum = \"2.0.0\"", 1);
        assert_eq!(
            KilitDosyasi::parse_and_validate(&multi_ver, None)
                .unwrap_err()
                .kod,
            "K0423"
        );
        // 8. Eksik bağımlılık düğümü
        let missing_dep = format!(
            "kilit_surumu = 1\nmanifest_sha256 = \"{m_hash}\"\n\n[[paketler]]\nad = \"a\"\nkimlik = \"org.kadir.a\"\nsurum = \"1.0.0\"\nkaynak = \"merkezi\"\narsiv_sha256 = \"{0}\"\nagac_sha256 = \"{0}\"\nbagimliliklar = [\"org.kadir.yok=1.0.0\"]\n",
            dummy_hash('6')
        );
        assert_eq!(
            KilitDosyasi::parse_and_validate(&missing_dep, None)
                .unwrap_err()
                .kod,
            "K0424"
        );
        // 9. Döngüsel bağımlılık (a -> b -> a)
        let cyc = format!(
            "kilit_surumu = 1\nmanifest_sha256 = \"{m_hash}\"\n\n[[paketler]]\nad = \"a\"\nkimlik = \"org.kadir.a\"\nsurum = \"1.0.0\"\nkaynak = \"merkezi\"\narsiv_sha256 = \"{0}\"\nagac_sha256 = \"{0}\"\nbagimliliklar = [\"org.kadir.b=1.0.0\"]\n\n[[paketler]]\nad = \"b\"\nkimlik = \"org.kadir.b\"\nsurum = \"1.0.0\"\nkaynak = \"merkezi\"\narsiv_sha256 = \"{0}\"\nagac_sha256 = \"{0}\"\nbagimliliklar = [\"org.kadir.a=1.0.0\"]\n",
            dummy_hash('7')
        );
        assert_eq!(
            KilitDosyasi::parse_and_validate(&cyc, None)
                .unwrap_err()
                .kod,
            "K0426"
        );
        // 10. Manifest-kilit uyuşmazlığı
        assert_eq!(
            KilitDosyasi::parse_and_validate(&bos_lock, Some(&dummy_hash('f')))
                .unwrap_err()
                .kod,
            "K0427"
        );

        // 12. Atomik yazım ve yazma hatasında mevcut kilit dosyasını koruma
        let tmp = std::env::temp_dir().join("kadir_9b_lock_test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let lock_path = tmp.join("kadir.lock");
        k.atomic_write(&lock_path).unwrap();
        let on_disk = std::fs::read_to_string(&lock_path).unwrap();
        assert_eq!(on_disk, s1);
        // Var olmayan alt klasöre yazma hatası mevcut dosyayı bozmamalı:
        let bad_path = tmp.join("olmayan_klasor/kadir.lock");
        assert!(k.atomic_write(&bad_path).is_err());
        assert_eq!(std::fs::read_to_string(&lock_path).unwrap(), s1);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

#[cfg(test)]
mod asama9c_tests {
    use crate::cozucu::{
        BellekKatalogu, CozumSinirlari, KatalogBagimliligi, KatalogPaketi, bagimliliklari_coz,
    };
    use crate::manifest::{Manifest, parse_semver, parse_surum_araligi, sha256_hex};

    fn h(ch: char) -> String {
        std::iter::repeat_n(ch, 64).collect()
    }

    fn kp(
        ad: &str,
        kimlik: &str,
        surum: &str,
        kadir_surumu: Option<&str>,
        kaldirildi: bool,
        deps: Vec<(&str, &str, &str)>,
    ) -> KatalogPaketi {
        KatalogPaketi {
            ad: ad.into(),
            kimlik: kimlik.into(),
            surum: parse_semver(surum, None).unwrap(),
            kaynak: "merkezi".into(),
            kadir_surumu: kadir_surumu.map(|s| parse_surum_araligi(s, None).unwrap()),
            kaldirildi,
            arsiv_sha256: h('a'),
            agac_sha256: h('b'),
            bagimliliklar: deps
                .into_iter()
                .map(|(da, dk, dr)| KatalogBagimliligi {
                    ad: da.into(),
                    kimlik: dk.into(),
                    aralik: parse_surum_araligi(dr, None).unwrap(),
                })
                .collect(),
        }
    }

    fn man(deps_toml: &str) -> Manifest {
        let src = format!(
            "[paket]\nad = \"uygulama\"\nsurum = \"0.1.0\"\ngiris = \"src/ana.ak\"\n\n[bagimliliklar]\n{deps_toml}\n"
        );
        Manifest::parse_and_validate(&src, None).unwrap()
    }

    #[test]
    fn sha256_fips_180_4_vektorleri() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn semver_2_0_ayristirma_karsilastirma_ve_araliklar() {
        assert!(parse_semver("1.2.3", None).is_ok());
        assert!(parse_semver("0.2.3", None).is_ok());
        assert!(parse_semver("1.2", None).is_err());
        assert!(parse_semver("01.2.3", None).is_err());
        assert!(parse_semver("1.02.3", None).is_err());
        assert!(parse_semver("1.2.03", None).is_err());
        assert!(parse_semver("1.2.3-alfa.1", None).is_ok());
        assert!(parse_semver("1.2.3+build.4", None).is_ok());
        assert!(parse_semver("1.2.3-alfa.01", None).is_err());
        assert!(parse_semver("1.2.3-", None).is_err());

        let zincir = [
            "1.0.0-alfa",
            "1.0.0-alfa.1",
            "1.0.0-alfa.beta",
            "1.0.0-beta",
            "1.0.0",
            "1.0.1",
        ];
        for w in zincir.windows(2) {
            let a = parse_semver(w[0], None).unwrap();
            let b = parse_semver(w[1], None).unwrap();
            assert!(a < b, "{} < {} olmalıydı", w[0], w[1]);
        }

        // Derleme metaverisi önceliği değiştirmez
        let b1 = parse_semver("1.2.3+abc", None).unwrap();
        let b2 = parse_semver("1.2.3+xyz", None).unwrap();
        assert_eq!(b1, b2);

        // Aralıklar ve 0.x sınırları
        let r_caret1 = parse_surum_araligi("^1.2.3", None).unwrap();
        assert!(r_caret1.eslesir(&parse_semver("1.9.9", None).unwrap()));
        assert!(!r_caret1.eslesir(&parse_semver("2.0.0", None).unwrap()));
        assert!(!r_caret1.eslesir(&parse_semver("1.3.0-alfa.1", None).unwrap()));

        let r_caret0 = parse_surum_araligi("^0.2.3", None).unwrap();
        assert!(r_caret0.eslesir(&parse_semver("0.2.9", None).unwrap()));
        assert!(!r_caret0.eslesir(&parse_semver("0.3.0", None).unwrap()));

        let r_caret00 = parse_surum_araligi("^0.0.3", None).unwrap();
        assert!(r_caret00.eslesir(&parse_semver("0.0.3", None).unwrap()));
        assert!(!r_caret00.eslesir(&parse_semver("0.0.4", None).unwrap()));

        let r_caret000 = parse_surum_araligi("^0.0.0", None).unwrap();
        assert!(r_caret000.eslesir(&parse_semver("0.0.0", None).unwrap()));
        assert!(!r_caret000.eslesir(&parse_semver("0.0.1", None).unwrap()));

        let r_tilde = parse_surum_araligi("~1.2.3", None).unwrap();
        assert!(r_tilde.eslesir(&parse_semver("1.2.9", None).unwrap()));
        assert!(!r_tilde.eslesir(&parse_semver("1.3.0", None).unwrap()));

        let r_tilde0 = parse_surum_araligi("~0.2.3", None).unwrap();
        assert!(r_tilde0.eslesir(&parse_semver("0.2.8", None).unwrap()));
        assert!(!r_tilde0.eslesir(&parse_semver("0.3.0", None).unwrap()));

        let r_pre = parse_surum_araligi("=1.2.3-alfa.1", None).unwrap();
        assert!(r_pre.eslesir(&parse_semver("1.2.3-alfa.1", None).unwrap()));
        assert!(!r_pre.eslesir(&parse_semver("1.2.3", None).unwrap()));
    }

    #[test]
    fn geri_izleme_gecisli_elmas_ve_determinizm() {
        // Geri izleme testi: grafik 1.3.0 -> mat ^2.0.0, grafik 1.2.0 -> mat ^1.0.0, uygulama -> mat ^1.0.0
        let mut kat = BellekKatalogu::default();
        kat.ekle(kp(
            "grafik",
            "org.kadir.grafik",
            "1.3.0",
            None,
            false,
            vec![("matematik", "org.kadir.matematik", "^2.0.0")],
        ))
        .unwrap();
        kat.ekle(kp(
            "grafik",
            "org.kadir.grafik",
            "1.2.0",
            None,
            false,
            vec![("matematik", "org.kadir.matematik", "^1.0.0")],
        ))
        .unwrap();
        kat.ekle(kp(
            "matematik",
            "org.kadir.matematik",
            "1.4.0",
            None,
            false,
            vec![],
        ))
        .unwrap();
        kat.ekle(kp(
            "matematik",
            "org.kadir.matematik",
            "2.1.0",
            None,
            false,
            vec![],
        ))
        .unwrap();

        let m = man("grafik = \"^1.0.0\"\nmatematik = \"^1.0.0\"");
        let lock = bagimliliklari_coz(&m, "0.9.0", &kat, CozumSinirlari::default()).unwrap();
        assert_eq!(lock.paketler.len(), 2);
        assert_eq!(lock.paketler[0].kimlik, "org.kadir.grafik");
        assert_eq!(lock.paketler[0].surum.to_string(), "1.2.0");
        assert_eq!(lock.paketler[1].kimlik, "org.kadir.matematik");
        assert_eq!(lock.paketler[1].surum.to_string(), "1.4.0");

        // Katalog ekleme sırası tersine çevrilse de aynı çözüm üretilmeli
        let mut kat_ters = BellekKatalogu::default();
        kat_ters
            .ekle(kp(
                "matematik",
                "org.kadir.matematik",
                "2.1.0",
                None,
                false,
                vec![],
            ))
            .unwrap();
        kat_ters
            .ekle(kp(
                "matematik",
                "org.kadir.matematik",
                "1.4.0",
                None,
                false,
                vec![],
            ))
            .unwrap();
        kat_ters
            .ekle(kp(
                "grafik",
                "org.kadir.grafik",
                "1.2.0",
                None,
                false,
                vec![("matematik", "org.kadir.matematik", "^1.0.0")],
            ))
            .unwrap();
        kat_ters
            .ekle(kp(
                "grafik",
                "org.kadir.grafik",
                "1.3.0",
                None,
                false,
                vec![("matematik", "org.kadir.matematik", "^2.0.0")],
            ))
            .unwrap();
        let lock_ters =
            bagimliliklari_coz(&m, "0.9.0", &kat_ters, CozumSinirlari::default()).unwrap();
        assert_eq!(
            lock.to_deterministic_string(),
            lock_ters.to_deterministic_string()
        );
    }

    #[test]
    fn dort_seviye_gecisli_elmas_ve_yanked_derleyici_uyumu() {
        let mut kat = BellekKatalogu::default();
        // 4 seviye + elmas: uygulama -> {grafik, ses}; grafik -> mat -> temel; ses -> temel
        kat.ekle(kp(
            "grafik",
            "org.kadir.grafik",
            "1.0.0",
            Some(">=0.8.0"),
            false,
            vec![("mat", "org.kadir.mat", "^1.0.0")],
        ))
        .unwrap();
        kat.ekle(kp(
            "ses",
            "org.kadir.ses",
            "2.0.0",
            None,
            false,
            vec![("temel", "org.kadir.temel", "^1.0.0")],
        ))
        .unwrap();
        kat.ekle(kp(
            "mat",
            "org.kadir.mat",
            "1.1.0",
            None,
            false,
            vec![("temel", "org.kadir.temel", "^1.2.0")],
        ))
        .unwrap();
        // temel 1.5.0 yanked, 1.4.0 gelecek KADİR 2.0 istiyor, 1.3.0 uyumlu!
        kat.ekle(kp("temel", "org.kadir.temel", "1.5.0", None, true, vec![]))
            .unwrap();
        kat.ekle(kp(
            "temel",
            "org.kadir.temel",
            "1.4.0",
            Some(">=2.0.0"),
            false,
            vec![],
        ))
        .unwrap();
        kat.ekle(kp("temel", "org.kadir.temel", "1.3.0", None, false, vec![]))
            .unwrap();

        let m = man("grafik = \"^1.0.0\"\nses = \"^2.0.0\"");
        let lock = bagimliliklari_coz(&m, "0.9.0", &kat, CozumSinirlari::default()).unwrap();
        // Elmas düğümü org.kadir.temel grafikte tek kez yer almalı ve 1.3.0 seçilmeli
        let temel_hits: Vec<_> = lock
            .paketler
            .iter()
            .filter(|p| p.kimlik == "org.kadir.temel")
            .collect();
        assert_eq!(temel_hits.len(), 1);
        assert_eq!(temel_hits[0].surum.to_string(), "1.3.0");
    }

    #[test]
    fn cakisma_dongu_eksik_indeks_ve_sinir_hatalari() {
        // 1. Sürüm çakışması
        let mut kat = BellekKatalogu::default();
        kat.ekle(kp(
            "oyun-fizik",
            "org.kadir.fizik",
            "1.0.0",
            None,
            false,
            vec![("matematik", "org.kadir.matematik", "^1.0.0")],
        ))
        .unwrap();
        kat.ekle(kp(
            "grafik",
            "org.kadir.grafik",
            "0.5.0",
            None,
            false,
            vec![("matematik", "org.kadir.matematik", "^2.0.0")],
        ))
        .unwrap();
        kat.ekle(kp(
            "matematik",
            "org.kadir.matematik",
            "1.2.0",
            None,
            false,
            vec![],
        ))
        .unwrap();
        kat.ekle(kp(
            "matematik",
            "org.kadir.matematik",
            "2.0.0",
            None,
            false,
            vec![],
        ))
        .unwrap();

        let m = man("oyun-fizik = \"^1.0.0\"\ngrafik = \"^0.5.0\"");
        let err = bagimliliklari_coz(&m, "0.9.0", &kat, CozumSinirlari::default()).unwrap_err();
        assert_eq!(err.kod, "K0431");
        assert!(err.mesaj.contains("Sürüm çakışması"), "{}", err.mesaj);

        // 2. Döngüsel bağımlılık (a -> b -> c -> a)
        let mut kat_cyc = BellekKatalogu::default();
        kat_cyc
            .ekle(kp(
                "paket-a",
                "org.kadir.a",
                "1.0.0",
                None,
                false,
                vec![("paket-b", "org.kadir.b", "^1.0.0")],
            ))
            .unwrap();
        kat_cyc
            .ekle(kp(
                "paket-b",
                "org.kadir.b",
                "1.0.0",
                None,
                false,
                vec![("paket-c", "org.kadir.c", "^1.0.0")],
            ))
            .unwrap();
        kat_cyc
            .ekle(kp(
                "paket-c",
                "org.kadir.c",
                "1.0.0",
                None,
                false,
                vec![("paket-a", "org.kadir.a", "^1.0.0")],
            ))
            .unwrap();
        let m_cyc = man("paket-a = \"^1.0.0\"");
        let e_cyc =
            bagimliliklari_coz(&m_cyc, "0.9.0", &kat_cyc, CozumSinirlari::default()).unwrap_err();
        assert_eq!(e_cyc.kod, "K0433");
        assert!(
            e_cyc.mesaj.contains("Döngüsel paket bağımlılığı"),
            "{}",
            e_cyc.mesaj
        );

        // 3. Eksik paket
        let m_yok = man("olmayan = \"^1.0.0\"");
        assert_eq!(
            bagimliliklari_coz(&m_yok, "0.9.0", &kat, CozumSinirlari::default())
                .unwrap_err()
                .kod,
            "K0430"
        );

        // 4. İndeks kimlik uyuşmazlığı
        let m_uyusmaz = man("matematik = { kimlik = \"org.kadir.baska\", surum = \"^1.0.0\" }");
        assert_eq!(
            bagimliliklari_coz(&m_uyusmaz, "0.9.0", &kat, CozumSinirlari::default())
                .unwrap_err()
                .kod,
            "K0436"
        );

        // 5. Aynı SemVer önceliğinde çift aday (+build1 ve +build2)
        let mut kat_dup = BellekKatalogu::default();
        kat_dup
            .ekle(kp("a", "org.kadir.a", "1.0.0+b1", None, false, vec![]))
            .unwrap();
        kat_dup
            .ekle(kp("a", "org.kadir.a", "1.0.0+b2", None, false, vec![]))
            .unwrap();
        let m_dup = man("a = \"^1.0.0\"");
        assert_eq!(
            bagimliliklari_coz(&m_dup, "0.9.0", &kat_dup, CozumSinirlari::default())
                .unwrap_err()
                .kod,
            "K0435"
        );

        // 6. Sınır aşımı (derinlik / düğüm)
        let sinir = CozumSinirlari {
            max_dugum: 1,
            ..Default::default()
        };
        assert_eq!(
            bagimliliklari_coz(&m, "0.9.0", &kat, sinir)
                .unwrap_err()
                .kod,
            "K0437"
        );
    }
}

#[cfg(test)]
mod asama9d_tests {
    use crate::agac_ozeti::agac_sha256_hesapla;
    use crate::arsiv::{
        MAX_ACILMIS_BAYT, MAX_GIRIS_SAYISI, MAX_SIKISTIRILMIS_BAYT, MAX_TEK_DOSYA_BAYT,
        guvenli_targz_ac,
    };
    use crate::manifest::{Sha256, parse_semver, sha256_hex};
    use crate::onbellek::{onbellek_dogrula, paketi_onbellege_kur};
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use std::io::Write;
    use std::path::Path;

    fn tar_ustar_girdi(
        yol_bayt: &[u8],
        typeflag: u8,
        icerik: &[u8],
        size_override: Option<u64>,
    ) -> Vec<u8> {
        let mut hdr = [0u8; 512];
        let copy_len = yol_bayt.len().min(100);
        hdr[..copy_len].copy_from_slice(&yol_bayt[..copy_len]);
        hdr[100..108].copy_from_slice(b"0000755\0");
        hdr[108..116].copy_from_slice(b"0001000\0");
        hdr[116..124].copy_from_slice(b"0001000\0");
        let sz = size_override.unwrap_or(icerik.len() as u64);
        let sz_str = format!("{sz:011o}\0");
        hdr[124..136].copy_from_slice(sz_str.as_bytes());
        hdr[136..148].copy_from_slice(b"00000000000\0");
        hdr[148..156].fill(b' ');
        hdr[156] = typeflag;
        hdr[257..263].copy_from_slice(b"ustar\0");
        hdr[263..265].copy_from_slice(b"00");
        let sum: u64 = hdr.iter().map(|&b| b as u64).sum();
        let chk = format!("{sum:06o}\0 ");
        hdr[148..156].copy_from_slice(chk.as_bytes());

        let mut out = hdr.to_vec();
        if !icerik.is_empty() {
            out.extend_from_slice(icerik);
            let rem = icerik.len() % 512;
            if rem != 0 {
                out.resize(out.len() + (512 - rem), 0);
            }
        }
        out
    }

    fn targz_olustur(tar_bytes: &[u8]) -> Vec<u8> {
        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(tar_bytes).unwrap();
        enc.finish().unwrap()
    }

    fn tar_sonu_ekle(mut tar: Vec<u8>) -> Vec<u8> {
        tar.extend_from_slice(&[0u8; 1024]);
        tar
    }

    #[test]
    fn normal_arsivler_agac_ozeti_determinizmi_ve_izin_normalizasyonu() {
        let tmp = std::env::temp_dir().join("kadir_9d_normal");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let ref_dir1 = tmp.join("ref1");
        std::fs::create_dir_all(ref_dir1.join("src/alt")).unwrap();
        std::fs::create_dir_all(ref_dir1.join("bos_dizin")).unwrap();
        std::fs::write(ref_dir1.join("kadir.toml"), b"[paket]\nad = \"x\"\n").unwrap();
        std::fs::write(
            ref_dir1.join("src/ana.ak"),
            "\"Türkçe merhaba\" de.\n".as_bytes(),
        )
        .unwrap();
        std::fs::write(ref_dir1.join("src/alt/ses.wav"), b"RIFFDATA").unwrap();
        let h1 = agac_sha256_hesapla(&ref_dir1).unwrap();

        let ref_dir2 = tmp.join("ref2");
        std::fs::create_dir_all(ref_dir2.join("bos_dizin")).unwrap();
        std::fs::create_dir_all(ref_dir2.join("src/alt")).unwrap();
        std::fs::write(ref_dir2.join("src/alt/ses.wav"), b"RIFFDATA").unwrap();
        std::fs::write(
            ref_dir2.join("src/ana.ak"),
            "\"Türkçe merhaba\" de.\n".as_bytes(),
        )
        .unwrap();
        std::fs::write(ref_dir2.join("kadir.toml"), b"[paket]\nad = \"x\"\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(
                ref_dir2.join("src/ana.ak"),
                std::fs::Permissions::from_mode(0o755),
            );
        }
        let h2 = agac_sha256_hesapla(&ref_dir2).unwrap();
        assert_eq!(h1, h2);

        std::fs::write(ref_dir2.join("src/alt/ses.wav"), b"RIFFDATB").unwrap();
        assert_ne!(h1, agac_sha256_hesapla(&ref_dir2).unwrap());

        let mut tar = Vec::new();
        tar.extend_from_slice(&tar_ustar_girdi(b"src/", b'5', b"", None));
        tar.extend_from_slice(&tar_ustar_girdi(b"src/alt/", b'5', b"", None));
        tar.extend_from_slice(&tar_ustar_girdi(b"bos_dizin/", b'5', b"", None));
        tar.extend_from_slice(&tar_ustar_girdi(
            b"kadir.toml",
            b'0',
            b"[paket]\nad = \"x\"\n",
            None,
        ));
        tar.extend_from_slice(&tar_ustar_girdi(
            b"src/ana.ak",
            b'0',
            "\"Türkçe merhaba\" de.\n".as_bytes(),
            None,
        ));
        tar.extend_from_slice(&tar_ustar_girdi(
            b"src/alt/ses.wav",
            b'0',
            b"RIFFDATA",
            None,
        ));
        let gz_bytes = targz_olustur(&tar_sonu_ekle(tar));
        let arsiv_sha = sha256_hex(&gz_bytes);
        let arsiv_path = tmp.join("paket.tar.gz");
        std::fs::write(&arsiv_path, &gz_bytes).unwrap();

        let onbellek = tmp.join("cache");
        let surum = parse_semver("1.0.0", None).unwrap();
        let kurulan = paketi_onbellege_kur(
            &onbellek,
            &arsiv_path,
            "org.kadir.ornek",
            &surum,
            &arsiv_sha,
            &h1,
        )
        .unwrap();
        assert!(kurulan.join("src/ana.ak").is_file());
        assert!(kurulan.join("bos_dizin").is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(kurulan.join("src/ana.ak"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o644);
        }
        let kurulan2 = paketi_onbellege_kur(
            &onbellek,
            &arsiv_path,
            "org.kadir.ornek",
            &surum,
            &arsiv_sha,
            &h1,
        )
        .unwrap();
        assert_eq!(kurulan, kurulan2);
        assert!(onbellek_dogrula(&onbellek, "org.kadir.ornek", &surum, &h1).is_ok());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn arsiv_butunluk_ve_gzip_hatalari() {
        let tmp = std::env::temp_dir().join("kadir_9d_butunluk");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let tar = tar_sonu_ekle(tar_ustar_girdi(b"a.ak", b'0', b"x 1 olsun.\n", None));
        let gz = targz_olustur(&tar);
        let p = tmp.join("p.tar.gz");
        std::fs::write(&p, &gz).unwrap();

        let out_dir = tmp.join("out1");
        std::fs::create_dir_all(&out_dir).unwrap();
        assert_eq!(
            guvenli_targz_ac(&p, &"0".repeat(64), &out_dir)
                .unwrap_err()
                .kod,
            "K0441"
        );

        let mut bad_gz = gz.clone();
        bad_gz[0] = 0x00;
        let p_bad = tmp.join("bad_hdr.tar.gz");
        std::fs::write(&p_bad, &bad_gz).unwrap();
        assert_eq!(
            guvenli_targz_ac(&p_bad, &sha256_hex(&bad_gz), &out_dir)
                .unwrap_err()
                .kod,
            "K0442"
        );

        let trunc = &gz[..gz.len() / 2];
        let p_trunc = tmp.join("trunc.tar.gz");
        std::fs::write(&p_trunc, trunc).unwrap();
        assert_eq!(
            guvenli_targz_ac(&p_trunc, &sha256_hex(trunc), &out_dir)
                .unwrap_err()
                .kod,
            "K0442"
        );

        // Yalnızca GZIP CRC32 baytlarını boz (son 8 bayt = 4 bayt CRC32 + 4 bayt ISIZE)
        let mut bad_crc = gz.clone();
        let crc_pos = bad_crc.len() - 8;
        bad_crc[crc_pos] ^= 0xFF;
        let p_crc = tmp.join("bad_crc.tar.gz");
        std::fs::write(&p_crc, &bad_crc).unwrap();
        let out_crc = tmp.join("out_crc");
        std::fs::create_dir_all(&out_crc).unwrap();
        assert_eq!(
            guvenli_targz_ac(&p_crc, &sha256_hex(&bad_crc), &out_crc)
                .unwrap_err()
                .kod,
            "K0442"
        );

        let mut two_members = gz.clone();
        two_members.extend_from_slice(&gz);
        let p_two = tmp.join("two.tar.gz");
        std::fs::write(&p_two, &two_members).unwrap();
        assert_eq!(
            guvenli_targz_ac(&p_two, &sha256_hex(&two_members), &out_dir)
                .unwrap_err()
                .kod,
            "K0442"
        );

        let mut bad_chk = tar.clone();
        bad_chk[148] = b'9';
        let gz_chk = targz_olustur(&bad_chk);
        let p_chk = tmp.join("bad_chk.tar.gz");
        std::fs::write(&p_chk, &gz_chk).unwrap();
        assert_eq!(
            guvenli_targz_ac(&p_chk, &sha256_hex(&gz_chk), &out_dir)
                .unwrap_err()
                .kod,
            "K0443"
        );

        let bad_sz = tar_sonu_ekle(tar_ustar_girdi(b"a.ak", b'0', b"kisa", Some(100)));
        let gz_sz = targz_olustur(&bad_sz);
        let p_sz = tmp.join("bad_sz.tar.gz");
        std::fs::write(&p_sz, &gz_sz).unwrap();
        assert!(guvenli_targz_ac(&p_sz, &sha256_hex(&gz_sz), &out_dir).is_err());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn saldiri_path_traversal_symlink_tur_ve_sinir_testleri() {
        let tmp = std::env::temp_dir().join("kadir_9d_saldiri");
        let _ = std::fs::remove_dir_all(&tmp);
        let dis_hedef = tmp.join("dis_hedef");
        let acma_kok = tmp.join("acma_kok");
        std::fs::create_dir_all(&dis_hedef).unwrap();
        std::fs::create_dir_all(&acma_kok).unwrap();

        let saldirilar: Vec<(&[u8], u8)> = vec![
            (b"../dis_hedef/sizinti.ak", b'0'),
            (b"a/../../dis_hedef/sizinti.ak", b'0'),
            (b"/etc/passwd", b'0'),
            (b"C:\\Windows\\x.ak", b'0'),
            (b"C:/Windows/x.ak", b'0'),
            (b"//sunucu/paylasim/x.ak", b'0'),
            (b"a\\b.ak", b'0'),
            (b"a\0b.ak", b'0'),
            (&[0xff, 0xfe, b'.', b'a', b'k'], b'0'),
            (b"CON.ak", b'0'),
            (b"CON.txt", b'0'),
            (b"foo.ak.", b'0'),
            (b"foo.ak ", b'0'),
            (b"link.ak", b'2'),
            (b"hard.ak", b'1'),
            (b"fifo_x", b'6'),
            (b"dev_x", b'3'),
            (b"PaxHeader", b'x'),
            (b"LongName", b'L'),
        ];

        for (idx, (yol, tflag)) in saldirilar.into_iter().enumerate() {
            let tar = tar_sonu_ekle(tar_ustar_girdi(yol, tflag, b"kotu", None));
            let gz = targz_olustur(&tar);
            let p = tmp.join(format!("atk_{idx}.tar.gz"));
            std::fs::write(&p, &gz).unwrap();
            let sub = acma_kok.join(format!("d_{idx}"));
            std::fs::create_dir_all(&sub).unwrap();
            assert!(
                guvenli_targz_ac(&p, &sha256_hex(&gz), &sub).is_err(),
                "Saldırı #{idx} reddedilmeliydi!"
            );
            assert!(
                !dis_hedef.join("sizinti.ak").exists(),
                "Paket klasörü dışına dosya yazıldı!"
            );
        }

        let mut tar_dup = Vec::new();
        tar_dup.extend_from_slice(&tar_ustar_girdi(b"A.ak", b'0', b"1", None));
        tar_dup.extend_from_slice(&tar_ustar_girdi(b"a.ak", b'0', b"2", None));
        let gz_dup = targz_olustur(&tar_sonu_ekle(tar_dup));
        let p_dup = tmp.join("dup.tar.gz");
        std::fs::write(&p_dup, &gz_dup).unwrap();
        let sub_dup = acma_kok.join("dup");
        std::fs::create_dir_all(&sub_dup).unwrap();
        assert_eq!(
            guvenli_targz_ac(&p_dup, &sha256_hex(&gz_dup), &sub_dup)
                .unwrap_err()
                .kod,
            "K0444"
        );

        let deep_path = "a/".repeat(17) + "x.ak";
        let tar_deep = tar_sonu_ekle(tar_ustar_girdi(deep_path.as_bytes(), b'0', b"1", None));
        let gz_deep = targz_olustur(&tar_deep);
        let p_deep = tmp.join("deep.tar.gz");
        std::fs::write(&p_deep, &gz_deep).unwrap();
        assert_eq!(
            guvenli_targz_ac(&p_deep, &sha256_hex(&gz_deep), &sub_dup)
                .unwrap_err()
                .kod,
            "K0446"
        );

        let big_hdr = tar_sonu_ekle(tar_ustar_girdi(
            b"buyuk.bin",
            b'0',
            b"",
            Some(MAX_TEK_DOSYA_BAYT + 1),
        ));
        let gz_big = targz_olustur(&big_hdr);
        let p_big = tmp.join("big.tar.gz");
        std::fs::write(&p_big, &gz_big).unwrap();
        assert_eq!(
            guvenli_targz_ac(&p_big, &sha256_hex(&gz_big), &sub_dup)
                .unwrap_err()
                .kod,
            "K0446"
        );

        let mut tar_many = Vec::new();
        for i in 0..=MAX_GIRIS_SAYISI {
            let n = format!("f_{i}.ak");
            tar_many.extend_from_slice(&tar_ustar_girdi(n.as_bytes(), b'0', b"", None));
        }
        let gz_many = targz_olustur(&tar_sonu_ekle(tar_many));
        let p_many = tmp.join("many.tar.gz");
        std::fs::write(&p_many, &gz_many).unwrap();
        let sub_many = acma_kok.join("many");
        std::fs::create_dir_all(&sub_many).unwrap();
        assert_eq!(
            guvenli_targz_ac(&p_many, &sha256_hex(&gz_many), &sub_many)
                .unwrap_err()
                .kod,
            "K0446"
        );

        assert_eq!(MAX_SIKISTIRILMIS_BAYT, 32 * 1024 * 1024);
        assert_eq!(MAX_ACILMIS_BAYT, 128 * 1024 * 1024);
        let _ = Sha256::new();
        let _ = Path::new(".");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn onbellek_kurcalama_temizlik_ve_koruma_testleri() {
        let tmp = std::env::temp_dir().join("kadir_9d_onbellek");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let ref_dir = tmp.join("ref");
        std::fs::create_dir_all(&ref_dir).unwrap();
        std::fs::write(ref_dir.join("ana.ak"), b"x 1 olsun.\n").unwrap();
        let tree_sha = agac_sha256_hesapla(&ref_dir).unwrap();

        let tar = tar_sonu_ekle(tar_ustar_girdi(b"ana.ak", b'0', b"x 1 olsun.\n", None));
        let gz = targz_olustur(&tar);
        let arsiv_sha = sha256_hex(&gz);
        let arsiv_path = tmp.join("p.tar.gz");
        std::fs::write(&arsiv_path, &gz).unwrap();

        let onbellek = tmp.join("cache");
        let surum = parse_semver("1.0.0", None).unwrap();

        assert_eq!(
            paketi_onbellege_kur(
                &onbellek,
                &arsiv_path,
                "org.kadir.test",
                &surum,
                &arsiv_sha,
                &"f".repeat(64)
            )
            .unwrap_err()
            .kod,
            "K0449"
        );
        let ust = onbellek.join("org.kadir.test");
        let leftovers: Vec<_> = std::fs::read_dir(&ust)
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert!(
            leftovers.is_empty(),
            "Geçici dizin temizlenmedi: {leftovers:?}"
        );

        let kurulan = paketi_onbellege_kur(
            &onbellek,
            &arsiv_path,
            "org.kadir.test",
            &surum,
            &arsiv_sha,
            &tree_sha,
        )
        .unwrap();

        std::fs::write(kurulan.join("ana.ak"), b"x 2 olsun.\n").unwrap();
        assert_eq!(
            onbellek_dogrula(&onbellek, "org.kadir.test", &surum, &tree_sha)
                .unwrap_err()
                .kod,
            "K0452"
        );
        std::fs::write(kurulan.join("ana.ak"), b"x 1 olsun.\n").unwrap();
        assert!(onbellek_dogrula(&onbellek, "org.kadir.test", &surum, &tree_sha).is_ok());

        std::fs::write(kurulan.join("ekstra.ak"), b"y 3 olsun.\n").unwrap();
        assert_eq!(
            onbellek_dogrula(&onbellek, "org.kadir.test", &surum, &tree_sha)
                .unwrap_err()
                .kod,
            "K0452"
        );
        let _ = std::fs::remove_file(kurulan.join("ekstra.ak"));

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc/passwd", kurulan.join("kotu_link")).unwrap();
            assert_eq!(
                onbellek_dogrula(&onbellek, "org.kadir.test", &surum, &tree_sha)
                    .unwrap_err()
                    .kod,
                "K0451"
            );
            let _ = std::fs::remove_file(kurulan.join("kotu_link"));
        }

        std::fs::remove_file(kurulan.join("ana.ak")).unwrap();
        assert_eq!(
            onbellek_dogrula(&onbellek, "org.kadir.test", &surum, &tree_sha)
                .unwrap_err()
                .kod,
            "K0452"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
