//! Aşama 9F: Harici paket modüllerinin Türkçe gramer, semantik analiz, önbellek güvenliği,
//! imzalı metadata ve native ELF üretimiyle uçtan uca testleri.

use crate::agac_ozeti::agac_sha256_hesapla;
use crate::imza::{GuvenKoku, imza_mesaji_olustur, imzali_indeks_kaydet};
use crate::kilit::{KILIT_SURUMU, KilitDosyasi, KilitPaketi};
use crate::manifest::{Manifest, parse_semver, sha256_hex};
use crate::onbellek::paketi_onbellege_kur;
use crate::paket_yukleyici::yukle_proje_modulleri;
use flate2::Compression;
use flate2::write::GzEncoder;
use kadir_codegen::Backend;
use kadir_codegen::cranelift::CraneliftBackend;
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use target_lexicon::Triple;

pub(crate) static KADIR_HOME_LOCK: Mutex<()> = Mutex::new(());

fn tar_ustar(yol: &[u8], typeflag: u8, icerik: &[u8]) -> Vec<u8> {
    let mut hdr = [0u8; 512];
    hdr[..yol.len().min(100)].copy_from_slice(&yol[..yol.len().min(100)]);
    hdr[100..108].copy_from_slice(b"0000644\0");
    hdr[108..116].copy_from_slice(b"0001000\0");
    hdr[116..124].copy_from_slice(b"0001000\0");
    let sz_str = format!("{:011o}\0", icerik.len());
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

#[allow(clippy::too_many_arguments)]
fn paketi_hazirla_ve_kur(
    tmp: &Path,
    kadir_home: &Path,
    kp: &Ed25519KeyPair,
    kid: &str,
    ad: &str,
    kimlik: &str,
    surum: &str,
    toml: &str,
    dosyalar: &[(&str, &str)],
    deps_json: &str,
) -> (String, String) {
    let src_dir = tmp.join(format!("build_{ad}_{surum}"));
    let _ = std::fs::remove_dir_all(&src_dir);
    std::fs::create_dir_all(src_dir.join("src")).unwrap();
    std::fs::write(src_dir.join("kadir.toml"), toml.as_bytes()).unwrap();
    for (rel, icerik) in dosyalar {
        let p = src_dir.join(rel);
        if let Some(u) = p.parent() {
            std::fs::create_dir_all(u).unwrap();
        }
        std::fs::write(p, icerik.as_bytes()).unwrap();
    }
    let tree_sha = agac_sha256_hesapla(&src_dir).unwrap();

    let mut tar = Vec::new();
    tar.extend_from_slice(&tar_ustar(b"src/", b'5', b""));
    tar.extend_from_slice(&tar_ustar(b"kadir.toml", b'0', toml.as_bytes()));
    for (rel, icerik) in dosyalar {
        tar.extend_from_slice(&tar_ustar(rel.as_bytes(), b'0', icerik.as_bytes()));
    }
    tar.extend_from_slice(&[0u8; 1024]);
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&tar).unwrap();
    let gz = enc.finish().unwrap();
    let arsiv_sha = sha256_hex(&gz);
    let arsiv_path = tmp.join(format!("{ad}_{surum}.tar.gz"));
    std::fs::write(&arsiv_path, &gz).unwrap();

    let onbellek = kadir_home.join("önbellek");
    let sv = parse_semver(surum, None).unwrap();
    paketi_onbellege_kur(&onbellek, &arsiv_path, kimlik, &sv, &arsiv_sha, &tree_sha).unwrap();

    // İmzalı indeks kaydını yaz
    let idx_json = format!(
        r#"{{"bicim_surumu":1,"ad":"{ad}","kimlik":"{kimlik}","indeks_surumu":1,"olusturulma_zamani":1000,"gecerlilik_sonu":2000,"surumler":[{{"surum":"{surum}","kaldirildi":false,"kadir_surumu":">=0.1.0","arsiv_sha256":"{arsiv_sha}","agac_sha256":"{tree_sha}","arsiv_boyutu":{},"bagimliliklar":{deps_json}}}]}}"#,
        gz.len()
    );
    let msg = imza_mesaji_olustur("merkezi", ad, idx_json.as_bytes());
    let sig = kp.sign(&msg);
    let mut sig_hex = String::with_capacity(128);
    for b in sig.as_ref() {
        sig_hex.push_str(&format!("{b:02x}"));
    }
    let idx_sig = format!("{{\"kid\":\"{kid}\",\"imza_hex\":\"{sig_hex}\"}}");
    imzali_indeks_kaydet(
        &kadir_home.join("indeks_onbellek"),
        "merkezi",
        ad,
        idx_json.as_bytes(),
        idx_sig.as_bytes(),
    )
    .unwrap();

    let _ = std::fs::remove_dir_all(&src_dir);
    (arsiv_sha, tree_sha)
}

fn test_guven_koku() -> (Ed25519KeyPair, GuvenKoku) {
    let rng = SystemRandom::new();
    let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
    let kp = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
    let mut pk = [0u8; 32];
    pk.copy_from_slice(kp.public_key().as_ref());
    let mut gk = GuvenKoku::yeni("merkezi");
    gk.anahtar_ekle("k1", pk, false);
    (kp, gk)
}

#[test]
fn harici_paket_alt_modul_kayit_ve_native_elf_dogrulamasi() {
    let _guard = KADIR_HOME_LOCK.lock().unwrap();
    let tmp = std::env::temp_dir().join("kadir_9f_elf_e2e");
    let _ = std::fs::remove_dir_all(&tmp);
    let kadir_home = tmp.join("kadir_home");
    let proje = tmp.join("uyg");
    std::fs::create_dir_all(proje.join("src")).unwrap();
    unsafe {
        std::env::set_var("KADIR_HOME", &kadir_home);
    }

    let (kp, gk) = test_guven_koku();
    let mat_toml = r#"[paket]
ad = "ornek-matematik"
kimlik = "org.kadir.matematik"
surum = "1.2.0"
tur = "kutuphane"
lisans = "MIT"
kadir_surumu = ">=0.1.0"
giris = "src/ana.ak"

[moduller]
vektor = "src/vektor.ak"
"#;
    let mat_ana = r#"nokta diye bir tür tanımla:
    x tam sayı türünde olsun.
    y tam sayı türünde olsun.
tamamdır.
nokta türünü dışarıya aç.

ic_tur diye bir tür tanımla:
    gizli_alan tam sayı türünde olsun.
tamamdır.

topla diye bir iş oluştur:
    birinci ve ikinci sayıları al.
    birinci + ikinci sonucunu geri ver.
tamamdır.
topla işini dışarıya aç.

gizli_is diye bir iş oluştur:
    99 sonucunu geri ver.
tamamdır.
"#;
    let mat_vektor = r#"uzunluk_kare diye bir iş oluştur:
    a ve b sayıları al.
    a * a + b * b sonucunu geri ver.
tamamdır.
uzunluk_kare işini dışarıya aç.
"#;

    let (a_sha, t_sha) = paketi_hazirla_ve_kur(
        &tmp,
        &kadir_home,
        &kp,
        "k1",
        "ornek-matematik",
        "org.kadir.matematik",
        "1.2.0",
        mat_toml,
        &[("src/ana.ak", mat_ana), ("src/vektor.ak", mat_vektor)],
        "[]",
    );

    let uyg_toml = r#"[paket]
ad = "benim-uyg"
surum = "0.1.0"
tur = "konsol"
giris = "src/ana.ak"

[bagimliliklar]
ornek-matematik = "^1.0.0"
"#;
    let uyg_ana = r#""ornek-matematik" kütüphanesini mat olarak kullan.
"ornek-matematik/vektor" kütüphanesini vektor olarak kullan.

mat kütüphanesindeki topla işini 10 ve 20 ile yap, sonucu toplam olarak aklında tut.
toplam de.

vektor kütüphanesindeki uzunluk_kare işini 3 ve 4 ile yap, sonucu uk olarak aklında tut.
uk de.

p diye mat kütüphanesindeki nokta oluştur:
    x 5 olsun.
    y 7 olsun.
tamamdır.
p'nin x'ini de.
p'nin y'si artık 9 olsun.
p'nin y'sini de.
"#;
    std::fs::write(proje.join("kadir.toml"), uyg_toml).unwrap();
    let ana_ak = proje.join("src/ana.ak");
    std::fs::write(&ana_ak, uyg_ana).unwrap();

    let man = Manifest::parse_and_validate(uyg_toml, Some(&proje)).unwrap();
    let lock = KilitDosyasi {
        kilit_surumu: KILIT_SURUMU,
        manifest_sha256: man.manifest_sha256,
        paketler: vec![KilitPaketi {
            ad: "ornek-matematik".into(),
            kimlik: "org.kadir.matematik".into(),
            surum: parse_semver("1.2.0", None).unwrap(),
            kaynak: "merkezi".into(),
            arsiv_sha256: a_sha,
            agac_sha256: t_sha.clone(),
            bagimliliklar: vec![],
        }],
    };
    lock.atomic_write(&proje.join("kadir.lock")).unwrap();

    // Ağsız offline derleme -> gerçek Linux x86-64 ELF + KADIR_LEAK_CHECK=1
    let (_, ir) = crate::compile_to_ir_with_trust(&ana_ak, &gk).unwrap();
    let obj = CraneliftBackend.emit_object(&ir, &Triple::host()).unwrap();
    let exe = tmp.join("uyg_elf");
    crate::link_executable(&obj, &exe).unwrap();

    let f_out = std::process::Command::new("file")
        .arg(&exe)
        .output()
        .unwrap();
    let f_str = String::from_utf8_lossy(&f_out.stdout);
    assert!(f_str.contains("ELF 64-bit"), "{f_str}");

    let run = std::process::Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        vec!["30", "25", "5", "9"]
    );

    // Önbellekte dosya değiştirilirse agac_sha256 derlemeyi reddetmeli!
    let cached_ana = kadir_home.join("önbellek/org.kadir.matematik/1.2.0/src/ana.ak");
    let orig_bytes = std::fs::read(&cached_ana).unwrap();
    std::fs::write(&cached_ana, b"bozuldu").unwrap();
    let parsed_uyg = kadir_syntax::parse(uyg_ana);
    let err_tamper = yukle_proje_modulleri(&ana_ak, &parsed_uyg.program, &gk)
        .err()
        .unwrap();
    assert!(err_tamper.contains("K0452"), "{err_tamper}");
    std::fs::write(&cached_ana, orig_bytes).unwrap();

    // Dışa açılmamış iş erişimi reddedilmeli
    let priv_ak = proje.join("src/priv.ak");
    std::fs::write(
        &priv_ak,
        "\"ornek-matematik\" kütüphanesini mat olarak kullan.\nmat kütüphanesindeki gizli_is işini yap.\n",
    )
    .unwrap();
    assert!(crate::compile_to_ir_with_trust(&priv_ak, &gk).is_err());

    // Dışa açılmamış kayıt erişimi reddedilmeli
    let priv_rec = proje.join("src/priv_rec.ak");
    std::fs::write(
        &priv_rec,
        "\"ornek-matematik\" kütüphanesini mat olarak kullan.\nx diye mat kütüphanesindeki ic_tur oluştur:\n  gizli_alan 1 olsun.\ntamamdır.\n",
    )
    .unwrap();
    assert!(crate::compile_to_ir_with_trust(&priv_rec, &gk).is_err());

    // Olmayan alt modül reddedilmeli
    let bad_sub = proje.join("src/bad_sub.ak");
    std::fs::write(
        &bad_sub,
        "\"ornek-matematik/yok\" kütüphanesini v olarak kullan.\n",
    )
    .unwrap();
    let p_bad_sub = kadir_syntax::parse(&std::fs::read_to_string(&bad_sub).unwrap());
    assert!(yukle_proje_modulleri(&bad_sub, &p_bad_sub.program, &gk).is_err());

    // Standart kütüphane adıyla alias reddedilmeli
    let std_alias = proje.join("src/std_alias.ak");
    std::fs::write(
        &std_alias,
        "\"ornek-matematik\" kütüphanesini dosya olarak kullan.\n",
    )
    .unwrap();
    let p_std = kadir_syntax::parse(&std::fs::read_to_string(&std_alias).unwrap());
    assert!(yukle_proje_modulleri(&std_alias, &p_std.program, &gk).is_err());

    // Tireli paket adı tırnaksız reddedilmeli
    let p_unquoted = kadir_syntax::parse("ornek-matematik kütüphanesini kullan.\n");
    assert!(!p_unquoted.diagnostics.is_empty());

    unsafe {
        std::env::remove_var("KADIR_HOME");
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn gecisli_elmas_bagimlilik_ve_negatif_paket_guvenlik_testleri() {
    let _guard = KADIR_HOME_LOCK.lock().unwrap();
    let tmp = std::env::temp_dir().join("kadir_9f_elmas");
    let _ = std::fs::remove_dir_all(&tmp);
    let kadir_home = tmp.join("kadir_home");
    let proje = tmp.join("uyg");
    std::fs::create_dir_all(proje.join("src")).unwrap();
    unsafe {
        std::env::set_var("KADIR_HOME", &kadir_home);
    }

    let (kp, gk) = test_guven_koku();

    // C (temel)
    let toml_c = "[paket]\nad = \"paket-c\"\nkimlik = \"org.kadir.c\"\nsurum = \"1.0.0\"\ntur = \"kutuphane\"\nlisans = \"MIT\"\nkadir_surumu = \">=0.1.0\"\ngiris = \"src/ana.ak\"\n";
    let ak_c = "sabit_c diye bir iş oluştur:\n    7 sonucunu geri ver.\ntamamdır.\nsabit_c işini dışarıya aç.\n";
    let (ac, tc) = paketi_hazirla_ve_kur(
        &tmp,
        &kadir_home,
        &kp,
        "k1",
        "paket-c",
        "org.kadir.c",
        "1.0.0",
        toml_c,
        &[("src/ana.ak", ak_c)],
        "[]",
    );

    // A -> C
    let toml_a = "[paket]\nad = \"paket-a\"\nkimlik = \"org.kadir.a\"\nsurum = \"1.0.0\"\ntur = \"kutuphane\"\nlisans = \"MIT\"\nkadir_surumu = \">=0.1.0\"\ngiris = \"src/ana.ak\"\n[bagimliliklar]\npaket-c = \"^1.0.0\"\n";
    let ak_a = "\"paket-c\" kütüphanesini c olarak kullan.\nal_a diye bir iş oluştur:\n    c kütüphanesindeki sabit_c işini yap, sonucu s olarak aklında tut.\n    s + 1 sonucunu geri ver.\ntamamdır.\nal_a işini dışarıya aç.\n";
    let (aa, ta) = paketi_hazirla_ve_kur(
        &tmp,
        &kadir_home,
        &kp,
        "k1",
        "paket-a",
        "org.kadir.a",
        "1.0.0",
        toml_a,
        &[("src/ana.ak", ak_a)],
        r#"[{"ad":"paket-c","kimlik":"org.kadir.c","aralik":"^1.0.0"}]"#,
    );

    // B -> C
    let toml_b = "[paket]\nad = \"paket-b\"\nkimlik = \"org.kadir.b\"\nsurum = \"1.0.0\"\ntur = \"kutuphane\"\nlisans = \"MIT\"\nkadir_surumu = \">=0.1.0\"\ngiris = \"src/ana.ak\"\n[bagimliliklar]\npaket-c = \"^1.0.0\"\n";
    let ak_b = "\"paket-c\" kütüphanesini c olarak kullan.\nal_b diye bir iş oluştur:\n    c kütüphanesindeki sabit_c işini yap, sonucu s olarak aklında tut.\n    s + 2 sonucunu geri ver.\ntamamdır.\nal_b işini dışarıya aç.\n";
    let (ab, tb) = paketi_hazirla_ve_kur(
        &tmp,
        &kadir_home,
        &kp,
        "k1",
        "paket-b",
        "org.kadir.b",
        "1.0.0",
        toml_b,
        &[("src/ana.ak", ak_b)],
        r#"[{"ad":"paket-c","kimlik":"org.kadir.c","aralik":"^1.0.0"}]"#,
    );

    let uyg_toml = "[paket]\nad = \"elmas-uyg\"\nsurum = \"0.1.0\"\ntur = \"konsol\"\ngiris = \"src/ana.ak\"\n[bagimliliklar]\npaket-a = \"^1.0.0\"\npaket-b = \"^1.0.0\"\n";
    let uyg_ana = "\"paket-a\" kütüphanesini a olarak kullan.\n\"paket-b\" kütüphanesini b olarak kullan.\na kütüphanesindeki al_a işini yap, sonucu x olarak aklında tut.\nb kütüphanesindeki al_b işini yap, sonucu y olarak aklında tut.\nx + y de.\n";
    std::fs::write(proje.join("kadir.toml"), uyg_toml).unwrap();
    let ana_ak = proje.join("src/ana.ak");
    std::fs::write(&ana_ak, uyg_ana).unwrap();

    let man = Manifest::parse_and_validate(uyg_toml, Some(&proje)).unwrap();
    let lock = KilitDosyasi {
        kilit_surumu: KILIT_SURUMU,
        manifest_sha256: man.manifest_sha256,
        paketler: vec![
            KilitPaketi {
                ad: "paket-a".into(),
                kimlik: "org.kadir.a".into(),
                surum: parse_semver("1.0.0", None).unwrap(),
                kaynak: "merkezi".into(),
                arsiv_sha256: aa,
                agac_sha256: ta,
                bagimliliklar: vec!["org.kadir.c=1.0.0".into()],
            },
            KilitPaketi {
                ad: "paket-b".into(),
                kimlik: "org.kadir.b".into(),
                surum: parse_semver("1.0.0", None).unwrap(),
                kaynak: "merkezi".into(),
                arsiv_sha256: ab,
                agac_sha256: tb,
                bagimliliklar: vec!["org.kadir.c=1.0.0".into()],
            },
            KilitPaketi {
                ad: "paket-c".into(),
                kimlik: "org.kadir.c".into(),
                surum: parse_semver("1.0.0", None).unwrap(),
                kaynak: "merkezi".into(),
                arsiv_sha256: ac,
                agac_sha256: tc,
                bagimliliklar: vec![],
            },
        ],
    };
    lock.atomic_write(&proje.join("kadir.lock")).unwrap();

    // Elmas bağımlılıkta paket-c yalnızca 1 kez yüklenmeli ve toplam 8+9=17 yazdırmalı!
    let parsed_uyg = kadir_syntax::parse(uyg_ana);
    let (mods, _) = yukle_proje_modulleri(&ana_ak, &parsed_uyg.program, &gk).unwrap();
    assert_eq!(
        mods.iter()
            .filter(|m| m.unit_id.contains("org.kadir.c"))
            .count(),
        1
    );

    let (_, ir) = crate::compile_to_ir_with_trust(&ana_ak, &gk).unwrap();
    let obj = CraneliftBackend.emit_object(&ir, &Triple::host()).unwrap();
    let exe = tmp.join("elmas_elf");
    crate::link_executable(&obj, &exe).unwrap();
    let run = std::process::Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "17");

    // Ana proje doğrudan bağımlı olmadığı paket-c'yi doğrudan kullanamaz!
    let direkt_c = proje.join("src/direkt_c.ak");
    std::fs::write(&direkt_c, "\"paket-c\" kütüphanesini c olarak kullan.\n").unwrap();
    let p_dc = kadir_syntax::parse(&std::fs::read_to_string(&direkt_c).unwrap());
    assert!(yukle_proje_modulleri(&direkt_c, &p_dc.program, &gk).is_err());

    // Çakışan alias reddedilmeli
    let dup_alias = proje.join("src/dup_alias.ak");
    std::fs::write(
        &dup_alias,
        "\"paket-a\" kütüphanesini ortak olarak kullan.\n\"paket-b\" kütüphanesini ortak olarak kullan.\n",
    )
    .unwrap();
    let p_da = kadir_syntax::parse(&std::fs::read_to_string(&dup_alias).unwrap());
    assert!(yukle_proje_modulleri(&dup_alias, &p_da.program, &gk).is_err());

    unsafe {
        std::env::remove_var("KADIR_HOME");
    }
    let _ = std::fs::remove_dir_all(&tmp);
}
