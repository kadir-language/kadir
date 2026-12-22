//! KADİR proje yönetimi araçları: `kadir.toml`, `kadir yeni`, `kadir test`, `kadir biçimle`.

use crate::compile_and_run_file;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub fn cmd_yeni(args: &[String]) -> ExitCode {
    let (tur, ad) = match args {
        [ad] => ("konsol", ad.as_str()),
        [tur, ad]
            if matches!(
                tur.as_str(),
                "konsol" | "masaustu" | "masaüstü" | "android" | "ios"
            ) =>
        {
            let norm = if tur == "masaüstü" {
                "masaustu"
            } else {
                tur.as_str()
            };
            (norm, ad.as_str())
        }
        _ => {
            eprintln!("Hata: `kadir yeni [masaustu|android|ios] <proje_adı>` biçiminde kullan.");
            return ExitCode::from(2);
        }
    };
    let root = Path::new(ad);
    if root.exists() {
        eprintln!("Hata: `{ad}` klasörü zaten var.");
        return ExitCode::from(1);
    }
    if let Err(e) = std::fs::create_dir_all(root.join("src"))
        .and_then(|_| std::fs::create_dir_all(root.join("tests")))
        .and_then(|_| std::fs::create_dir_all(root.join("varliklar")))
    {
        eprintln!("Hata: Proje klasörleri oluşturulamadı: {e}");
        return ExitCode::from(1);
    }
    let toml = format!(
        "[paket]\nad = \"{ad}\"\nsurum = \"0.1.0\"\ntur = \"{tur}\"\ngiris = \"src/ana.ak\"\n\n[platform]\nkimlik = \"org.kadir.{ad}\"\n"
    );
    let ana = match tur {
        "masaustu" => format!(
            "bir masaüstü uygulaması oluştur:\n    başlığı \"{ad}\" olsun.\n    genişliği 800 olsun.\n    yüksekliği 600 olsun.\n    \"Merhaba KADİR!\" yazısı ekle.\n    \"Tıkla\" düğmesi ekle.\n    \"Tıkla\" düğmesine tıklandığında:\n        \"Butona bastın!\" mesajını göster.\n    tamamdır.\n    pencereyi göster.\ntamamdır.\n"
        ),
        "android" | "ios" => format!(
            "bir mobil uygulama oluştur:\n    uygulamanın adını \"{ad}\" yap.\n    başlığı \"{ad}\" olsun.\n    \"not\" metin alanı oluştur, ipucu \"Notunu buraya yaz...\" olsun.\n    \"Kaydet\" düğmesi ekle.\n    \"Kaydet\" düğmesine tıklandığında:\n        \"Notun kaydedildi!\" mesajını göster.\n    tamamdır.\n    uygulamayı başlat.\ntamamdır.\n"
        ),
        _ => format!("\"{ad} çalışıyor!\" de.\n"),
    };
    let test_ak = "x 2 + 3 olsun.\nx 5'e eşit mi? öyleyse:\n    \"test:ok\" de.\ndeğilse:\n    hata 1 // 0 olsun.\ntamamdır.\n";
    if let Err(e) = std::fs::write(root.join("kadir.toml"), toml)
        .and_then(|_| std::fs::write(root.join("src/ana.ak"), ana))
        .and_then(|_| std::fs::write(root.join("tests/temel_test.ak"), test_ak))
    {
        eprintln!("Hata: Proje dosyaları yazılamadı: {e}");
        return ExitCode::from(1);
    }
    if tur == "android"
        && let Err(e) = write_android_shell(root, ad)
    {
        eprintln!("Hata: Android kabuğu oluşturulamadı: {e}");
        return ExitCode::from(1);
    }
    if tur == "ios"
        && let Err(e) = write_ios_shell(root, ad)
    {
        eprintln!("Hata: iOS kabuğu oluşturulamadı: {e}");
        return ExitCode::from(1);
    }
    println!("`{ad}` ({tur}) KADİR projesi oluşturuldu.");
    ExitCode::SUCCESS
}

fn write_android_shell(root: &Path, ad: &str) -> std::io::Result<()> {
    let kt_dir = root.join("android/app/src/main/kotlin/org/kadir");
    let jni_dir = root.join("android/app/src/main/jniLibs/arm64-v8a");
    std::fs::create_dir_all(&kt_dir)?;
    std::fs::create_dir_all(&jni_dir)?;
    std::fs::write(
        root.join("android/settings.gradle.kts"),
        format!("rootProject.name = \"{ad}\"\ninclude(\":app\")\n"),
    )?;
    std::fs::write(
        root.join("android/app/build.gradle.kts"),
        r#"plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}
android {
    namespace = "org.kadir"
    compileSdk = 35
    defaultConfig {
        applicationId = "org.kadir"
        minSdk = 26
        targetSdk = 35
        ndk { abiFilters += listOf("arm64-v8a") }
    }
}
"#,
    )?;
    std::fs::write(
        root.join("android/app/src/main/AndroidManifest.xml"),
        format!(
            r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android">
    <uses-permission android:name="android.permission.INTERNET" />
    <application android:label="{ad}">
        <activity android:name="org.kadir.MainActivity" android:exported="true">
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
"#
        ),
    )?;
    std::fs::write(
        kt_dir.join("MainActivity.kt"),
        r#"package org.kadir

import android.app.Activity
import android.os.Bundle

class MainActivity : Activity() {
    companion object {
        init { System.loadLibrary("kadir_app") }
    }
    external fun kadirAna()
    external fun kadirArkaPlan()
    external fun kadirGeriGeldi()
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        kadirAna()
    }
    override fun onPause() { super.onPause(); kadirArkaPlan() }
    override fun onResume() { super.onResume(); kadirGeriGeldi() }
}
"#,
    )?;
    Ok(())
}

fn write_ios_shell(root: &Path, ad: &str) -> std::io::Result<()> {
    let ios_dir = root.join("ios");
    let scripts_dir = root.join("scripts");
    std::fs::create_dir_all(&ios_dir)?;
    std::fs::create_dir_all(&scripts_dir)?;
    std::fs::write(
        ios_dir.join("Info.plist"),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>{ad}</string>
    <key>CFBundleIdentifier</key><string>org.kadir.{ad}</string>
    <key>CFBundleVersion</key><string>1.0</string>
</dict>
</plist>
"#
        ),
    )?;
    std::fs::write(
        ios_dir.join("KadirBridge.h"),
        "#ifndef KADIR_BRIDGE_H\n#define KADIR_BRIDGE_H\nvoid kadir_ana(void);\n#endif\n",
    )?;
    std::fs::write(
        ios_dir.join("KadirApp.swift"),
        r#"import SwiftUI

@main
struct KadirApp: App {
    init() { kadir_ana() }
    var body: some Scene {
        WindowGroup { Text("KADİR iOS") }
    }
}
"#,
    )?;
    std::fs::write(
        scripts_dir.join("ios_dogrula.sh"),
        "#!/usr/bin/env bash\nset -euo pipefail\necho 'macOS + Xcode gereklidir: xcodebuild -scheme KadirApp -sdk iphonesimulator build'\n",
    )?;
    Ok(())
}

pub fn read_tur_from_manifest() -> Option<String> {
    let s = std::fs::read_to_string("kadir.toml").ok()?;
    for line in s.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("tur")
            && let Some(eq) = rest.trim().strip_prefix('=')
        {
            let v = eq.trim().trim_matches('"');
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

pub fn cmd_paketle(args: &[String]) -> ExitCode {
    let _ = args;
    let Some(giris) = read_entry_from_manifest() else {
        eprintln!("Hata: Geçerli klasörde `kadir.toml` ve `giris` bulunamadı.");
        return ExitCode::from(2);
    };
    let tur = read_tur_from_manifest().unwrap_or_else(|| "konsol".to_string());
    let hedef = match tur.as_str() {
        "android" => "android",
        "ios" => "ios",
        _ => "yerel",
    };
    let out_dir = PathBuf::from("paket");
    let _ = std::fs::create_dir_all(&out_dir);
    let out_file = match hedef {
        "android" => PathBuf::from("android/app/src/main/jniLibs/arm64-v8a/libkadir_app.o"),
        "ios" => PathBuf::from("ios/libkadir_app.o"),
        _ => out_dir.join("uygulama"),
    };
    let code = crate::cmd_derle(&[
        giris.to_string_lossy().to_string(),
        "--hedef".to_string(),
        hedef.to_string(),
        "-o".to_string(),
        out_file.to_string_lossy().to_string(),
    ]);
    if code == ExitCode::SUCCESS {
        println!("Paketleme çıktısı hazırlandı: {}", out_file.display());
    }
    code
}

pub fn read_entry_from_manifest() -> Option<PathBuf> {
    let s = std::fs::read_to_string("kadir.toml").ok()?;
    for line in s.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("giris") {
            let val = rest.trim().strip_prefix('=')?.trim();
            let unquoted = val.trim_matches('"');
            if !unquoted.is_empty() {
                return Some(PathBuf::from(unquoted));
            }
        }
    }
    None
}

fn collect_test_files(root: &Path, out: &mut Vec<PathBuf>) {
    if root.is_file() {
        if root.extension().and_then(|s| s.to_str()) == Some("ak") {
            out.push(root.to_path_buf());
        }
        return;
    }
    let Ok(rd) = std::fs::read_dir(root) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|x| x.path())).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect_test_files(&p, out);
        } else if let Some(name) = p.file_name().and_then(|s| s.to_str())
            && (name.ends_with("_test.ak")
                || (root.file_name().and_then(|s| s.to_str()) == Some("tests")
                    && name.ends_with(".ak")))
        {
            out.push(p);
        }
    }
}

pub fn cmd_test(args: &[String]) -> ExitCode {
    let root = args
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let mut files = Vec::new();
    collect_test_files(&root, &mut files);
    if files.is_empty() {
        println!("Çalıştırılacak `*_test.ak` veya `tests/*.ak` dosyası bulunamadı.");
        return ExitCode::SUCCESS;
    }
    let mut passed = 0usize;
    let mut failed = 0usize;
    for f in &files {
        print!("Test: {} ... ", f.display());
        match compile_and_run_file(f, true) {
            Ok(()) => {
                println!("GEÇTİ");
                passed += 1;
            }
            Err(e) => {
                println!("KALDI");
                eprintln!("{e}");
                failed += 1;
            }
        }
    }
    println!("Sonuç: {passed} geçti, {failed} kaldı.");
    if failed > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

pub fn format_source(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut indent: usize = 0;
    for raw in src.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            if !out.ends_with("\n\n") && !out.is_empty() {
                out.push('\n');
            }
            continue;
        }
        if trimmed == "tamamdır."
            || trimmed == "tamamdır"
            || trimmed.starts_with("değilse:")
            || trimmed.starts_with("yoksa ")
            || trimmed.starts_with("bir hata çıkarsa")
        {
            indent = indent.saturating_sub(1);
        }
        for _ in 0..indent {
            out.push_str("    ");
        }
        out.push_str(trimmed);
        out.push('\n');
        if !trimmed.starts_with('#') && trimmed.ends_with(':') {
            indent += 1;
        }
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

pub fn cmd_bicimle(args: &[String]) -> ExitCode {
    if args.is_empty() {
        eprintln!("Hata: Biçimlenecek `.ak` dosyası veya klasör belirtmelisin.");
        return ExitCode::from(2);
    }
    let mut files = Vec::new();
    for a in args {
        let p = Path::new(a);
        if p.is_file() {
            files.push(p.to_path_buf());
        } else if p.is_dir() {
            collect_ak_files(p, &mut files);
        } else {
            eprintln!("Hata: `{a}` bulunamadı.");
            return ExitCode::from(1);
        }
    }
    for f in &files {
        let Ok(raw) = std::fs::read_to_string(f) else {
            eprintln!("Hata: `{}` okunamadı.", f.display());
            return ExitCode::from(1);
        };
        let formatted = format_source(&raw);
        if formatted != raw
            && let Err(e) = std::fs::write(f, formatted)
        {
            eprintln!("Hata: `{}` yazılamadı: {e}", f.display());
            return ExitCode::from(1);
        }
    }
    println!("{} dosya biçimlendi.", files.len());
    ExitCode::SUCCESS
}

fn collect_ak_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|x| x.path())).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect_ak_files(&p, out);
        } else if p.extension().and_then(|s| s.to_str()) == Some("ak") {
            out.push(p);
        }
    }
}
