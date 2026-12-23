//! Aşama 10: Genel Stabilizasyon, Güvenlik Denetimi, Deterministik Fuzz,
//! İşlem Kurtarma, Canonical Tree Hash ve Hata Yolu Bellek Sızıntısı Testleri.

use crate::agac_ozeti::agac_sha256_hesapla;
use crate::arsiv::guvenli_targz_ac;
use crate::asama9e_tests::{ed25519_test_anahtari, imzala_indeks};
use crate::asama9f_tests::KADIR_HOME_LOCK;
use crate::asama9g_tests::{TestSunucusu, paket_targz_olustur};
use crate::imza::{GuvenKoku, imzali_indeks_ayristir};
use crate::islem::islem_kurtar;
use crate::kilit::KilitDosyasi;
use crate::manifest::{Manifest, parse_semver, parse_surum_araligi};
use crate::paket_cli::{PaketCliBaglam, komutu_calistir};
use crate::{compile_to_ir, compile_to_ir_with_trust, link_executable};
use kadir_codegen::Backend;
use kadir_codegen::cranelift::CraneliftBackend;
use std::path::PathBuf;
use std::process::Command;
use target_lexicon::Triple;

fn gecici_dizin(ad: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kadir_10_{ad}_{}", std::process::id()));
    if dir.exists() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn islem_kurtarma_sekiz_cokme_noktasi() {
    let tmp = gecici_dizin("islem8");
    let eski_toml =
        "[paket]\nad = \"p\"\nsurum = \"0.1.0\"\ntur = \"konsol\"\ngiris = \"ana.ak\"\n";
    let yeni_toml =
        "[paket]\nad = \"p\"\nsurum = \"0.2.0\"\ntur = \"konsol\"\ngiris = \"ana.ak\"\n";
    let eski_lock = "kilit_surumu = 1\nmanifest_sha256 = \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"\n";
    let yeni_lock = "kilit_surumu = 1\nmanifest_sha256 = \"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\"\n";

    for nokta in 0..8 {
        let pdir = tmp.join(format!("nokta_{nokta}"));
        std::fs::create_dir_all(&pdir).unwrap();
        std::fs::write(pdir.join("kadir.toml"), eski_toml).unwrap();
        std::fs::write(pdir.join("kadir.lock"), eski_lock).unwrap();

        let idir = pdir.join(".kadir_islem");
        std::fs::create_dir_all(&idir).unwrap();

        if nokta >= 1 {
            std::fs::write(idir.join("kadir.toml.yedek"), eski_toml).unwrap();
            std::fs::write(idir.join("kadir.lock.yedek"), eski_lock).unwrap();
        }
        if nokta >= 2 {
            std::fs::write(idir.join("kadir.toml.yeni"), yeni_toml).unwrap();
            std::fs::write(idir.join("kadir.lock.yeni"), yeni_lock).unwrap();
        }
        if nokta >= 3 {
            std::fs::write(
                idir.join("gunluk.toml"),
                "durum = \"uygulaniyor\"\nkilit_vardi = true\n",
            )
            .unwrap();
        }
        if nokta >= 4 {
            std::fs::write(pdir.join("kadir.toml"), yeni_toml).unwrap();
        }
        if nokta >= 5 {
            std::fs::write(pdir.join("kadir.lock"), yeni_lock).unwrap();
        }
        if nokta >= 6 {
            std::fs::write(
                idir.join("gunluk.toml"),
                "durum = \"tamamlandi\"\nkilit_vardi = true\n",
            )
            .unwrap();
        }
        if nokta == 7 {
            let _ = std::fs::remove_file(idir.join("kadir.toml.yedek"));
        }

        let _ = islem_kurtar(&pdir).unwrap();
        assert!(
            !idir.exists(),
            "nokta={nokta} sonrası .kadir_islem kalmamalı"
        );

        let son_toml = std::fs::read_to_string(pdir.join("kadir.toml")).unwrap();
        let son_lock = std::fs::read_to_string(pdir.join("kadir.lock")).unwrap();
        if nokta < 6 {
            assert_eq!(son_toml, eski_toml, "nokta={nokta} eski toml korunmalı");
            assert_eq!(son_lock, eski_lock, "nokta={nokta} eski lock korunmalı");
        } else {
            assert_eq!(
                son_toml, yeni_toml,
                "nokta={nokta} tamamlanmış toml korunmalı"
            );
            assert_eq!(
                son_lock, yeni_lock,
                "nokta={nokta} tamamlanmış lock korunmalı"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn temizle_ortak_onbellek_ve_aktif_kilit_korumasi() {
    let _guard = KADIR_HOME_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = gecici_dizin("temizle_ortak");
    let kh = tmp.join("kh");
    let onbellek = kh.join("önbellek");
    let pkg_dir = onbellek.join("org.kadir.baska").join("1.0.0");
    std::fs::create_dir_all(&pkg_dir).unwrap();
    std::fs::write(
        pkg_dir.join("kadir.toml"),
        "[paket]\nad = \"baska\"\nkimlik = \"org.kadir.baska\"\nsurum = \"1.0.0\"\ntur = \"kutuphane\"\nlisans = \"MIT\"\ngiris = \"ana.ak\"\n",
    )
    .unwrap();
    std::fs::write(pkg_dir.join("ana.ak"), "\"x\" de.\n").unwrap();
    // Yarım kalmış geçici dosya
    let gecici_tmp = onbellek.join(".indir_yarim.tar.gz.tmp");
    std::fs::write(&gecici_tmp, b"yarim").unwrap();
    // Aktif kurulum kilidi
    std::fs::write(
        onbellek.join("org.kadir.baska").join("1.0.0.kilit"),
        "kilit",
    )
    .unwrap();

    let proje = tmp.join("proje");
    std::fs::create_dir_all(&proje).unwrap();
    std::fs::write(
        proje.join("kadir.toml"),
        "[paket]\nad = \"p\"\nsurum = \"0.1.0\"\ntur = \"konsol\"\ngiris = \"ana.ak\"\n",
    )
    .unwrap();
    std::fs::write(proje.join("ana.ak"), "\"ok\" de.\n").unwrap();

    unsafe {
        std::env::set_var("KADIR_HOME", &kh);
    }
    let baglam = PaketCliBaglam {
        etkilesimli_girdi_izinli: false,
        ..PaketCliBaglam::uretim(proje)
    };

    // Varsayılan temizle --onayla bile doğrulanmış paketi silmemeli, yalnızca geçici .tmp'yi silmeli
    let out1 = komutu_calistir(&["temizle".into(), "--onayla".into()], &baglam).unwrap();
    assert!(out1.contains("1 önbellek girdisi silindi"));
    assert!(!gecici_tmp.exists());
    assert!(pkg_dir.exists());

    // `--tumu --onayla` bile aktif `.kilit` olan paketi silmemeli
    let out2 = komutu_calistir(
        &["temizle".into(), "--tumu".into(), "--onayla".into()],
        &baglam,
    )
    .unwrap();
    assert!(out2.contains("Temizlenecek önbellek paketi bulunamadı"));
    assert!(pkg_dir.exists());

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn canonical_tree_hash_platformdan_bagimsiz_ve_cakismasiz() {
    let tmp = gecici_dizin("tree");
    let a = tmp.join("a");
    let b = tmp.join("b");
    std::fs::create_dir_all(a.join("bos_dizin")).unwrap();
    std::fs::create_dir_all(a.join("src")).unwrap();
    std::fs::write(a.join("src/ana.ak"), "1 de.\n").unwrap();
    std::fs::write(a.join("türkçe.ak"), "2 de.\n").unwrap();

    // Farklı oluşturma sırası ve izinlerle B ağacı
    std::fs::create_dir_all(b.join("src")).unwrap();
    std::fs::write(b.join("türkçe.ak"), "2 de.\n").unwrap();
    std::fs::write(b.join("src/ana.ak"), "1 de.\n").unwrap();
    std::fs::create_dir_all(b.join("bos_dizin")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(b.join("src/ana.ak"), std::fs::Permissions::from_mode(0o755))
            .unwrap();
    }

    let ha = agac_sha256_hesapla(&a).unwrap();
    let hb = agac_sha256_hesapla(&b).unwrap();
    assert_eq!(ha, hb);

    // İçerik değişince özet değişmeli
    std::fs::write(b.join("src/ana.ak"), "9 de.\n").unwrap();
    assert_ne!(ha, agac_sha256_hesapla(&b).unwrap());

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn hata_yolunda_bellek_sizintisi_yok_ve_asiri_derin_blok_paniksiz() {
    let tmp = gecici_dizin("leak_err");

    // 1. Hata yakalama + liste/kayıt/metin tahsisli programda sızıntı olmamalı
    let ak_hata = tmp.join("hata_temiz.ak");
    std::fs::write(
        &ak_hata,
        "liste boş liste olsun.\n\
         listeye \"a\" ekle.\n\
         listeye \"b\" ekle.\n\
         şunu dene:\n\
             gecici boş sözlük olsun.\n\
             gecici[\"k\"] \"v\" olsun.\n\
             sonuc, 10 / 0 olsun.\n\
         bir hata çıkarsa, hatayı sorun olarak aklında tut:\n\
             \"yakalandi\" de.\n\
         tamamdır.\n\
         liste'nin eleman sayısı de.\n",
    )
    .unwrap();
    let (_, ir) = compile_to_ir(&ak_hata).unwrap();
    let obj = CraneliftBackend.emit_object(&ir, &Triple::host()).unwrap();
    let exe = tmp.join("hata_temiz_elf");
    link_executable(&obj, &exe).unwrap();
    let out = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("yakalandi"));
    assert!(stdout.contains("2"));

    // 2. Aşırı iç içe bloklar paniklememeli
    let mut derin = String::new();
    for _ in 0..120 {
        derin.push_str("1 1'e eşit mi? öyleyse:\n");
    }
    derin.push_str("\"derin\" de.\n");
    for _ in 0..120 {
        derin.push_str("tamamdır.\n");
    }
    let parsed = kadir_syntax::parse(&derin);
    assert!(
        parsed
            .diagnostics
            .iter()
            .all(|d| d.severity != kadir_diagnostics::Severity::Hata)
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

fn fuzz_girdi_uret(seed: &mut u64, len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    for _ in 0..len {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        out.push((*seed & 0xff) as u8);
    }
    out
}

#[test]
fn fuzz_sekiz_bilesen_ayri_olcum_testi() {
    let tmp = gecici_dizin("fuzz8");
    let baslangic_seed: u64 = 0x9E37_79B9_7F4A_7C15;

    // 1. Lexer (2000 girdi)
    let mut s = baslangic_seed ^ 0x01;
    let t0 = std::time::Instant::now();
    let mut red = 0usize;
    for i in 0..2000 {
        let bytes = fuzz_girdi_uret(&mut s, (i % 160) + 1);
        let text = String::from_utf8_lossy(&bytes);
        let (_, diags) = kadir_syntax::lexer::lex(&text);
        if !diags.is_empty() {
            red += 1;
        }
    }
    println!(
        "FUZZ_RAPOR|lexer|girdi=2000|seed=0x{:x}|sure_ms={}|hata={red}|panik=0",
        baslangic_seed ^ 0x01,
        t0.elapsed().as_millis()
    );

    // 2. Parser (2000 girdi)
    let mut s = baslangic_seed ^ 0x02;
    let t0 = std::time::Instant::now();
    let mut red = 0usize;
    for i in 0..2000 {
        let bytes = fuzz_girdi_uret(&mut s, (i % 160) + 1);
        let text = String::from_utf8_lossy(&bytes);
        let p = kadir_syntax::parse(&text);
        if !p.diagnostics.is_empty() {
            red += 1;
        }
    }
    println!(
        "FUZZ_RAPOR|parser|girdi=2000|seed=0x{:x}|sure_ms={}|hata={red}|panik=0",
        baslangic_seed ^ 0x02,
        t0.elapsed().as_millis()
    );

    // 3. Morfoloji (2000 girdi)
    let mut s = baslangic_seed ^ 0x03;
    let t0 = std::time::Instant::now();
    for i in 0..2000 {
        let bytes = fuzz_girdi_uret(&mut s, (i % 64) + 1);
        let text = String::from_utf8_lossy(&bytes);
        let _ = kadir_morphology::normalize(&text);
        let _ = kadir_morphology::turkish_lower(&text);
        let _ = kadir_morphology::ident_key(&text);
        let _ = kadir_morphology::check_suffix(kadir_morphology::Case::Accusative, &text, &text);
        let _ = kadir_morphology::expected_question_particle(&text);
    }
    println!(
        "FUZZ_RAPOR|morfoloji|girdi=2000|seed=0x{:x}|sure_ms={}|hata=0|panik=0",
        baslangic_seed ^ 0x03,
        t0.elapsed().as_millis()
    );

    // 4. Manifest ayrıştırıcısı (2000 girdi)
    let mut s = baslangic_seed ^ 0x04;
    let t0 = std::time::Instant::now();
    let mut red = 0usize;
    for i in 0..2000 {
        let bytes = fuzz_girdi_uret(&mut s, (i % 160) + 1);
        let text = String::from_utf8_lossy(&bytes);
        if Manifest::parse_and_validate(&text, None).is_err() {
            red += 1;
        }
    }
    println!(
        "FUZZ_RAPOR|manifest|girdi=2000|seed=0x{:x}|sure_ms={}|hata={red}|panik=0",
        baslangic_seed ^ 0x04,
        t0.elapsed().as_millis()
    );

    // 5. SemVer ve Sürüm Aralığı ayrıştırıcısı (2000 girdi)
    let mut s = baslangic_seed ^ 0x05;
    let t0 = std::time::Instant::now();
    let mut red = 0usize;
    for i in 0..2000 {
        let bytes = fuzz_girdi_uret(&mut s, (i % 64) + 1);
        let text = String::from_utf8_lossy(&bytes);
        if parse_semver(&text, None).is_err() {
            red += 1;
        }
        let _ = parse_surum_araligi(&text, None);
    }
    println!(
        "FUZZ_RAPOR|semver|girdi=2000|seed=0x{:x}|sure_ms={}|hata={red}|panik=0",
        baslangic_seed ^ 0x05,
        t0.elapsed().as_millis()
    );

    // 6. Kilit dosyası okuyucusu (2000 girdi)
    let mut s = baslangic_seed ^ 0x06;
    let t0 = std::time::Instant::now();
    let mut red = 0usize;
    for i in 0..2000 {
        let bytes = fuzz_girdi_uret(&mut s, (i % 160) + 1);
        let text = String::from_utf8_lossy(&bytes);
        if KilitDosyasi::parse_and_validate(&text, None).is_err() {
            red += 1;
        }
    }
    println!(
        "FUZZ_RAPOR|kilit|girdi=2000|seed=0x{:x}|sure_ms={}|hata={red}|panik=0",
        baslangic_seed ^ 0x06,
        t0.elapsed().as_millis()
    );

    // 7. USTAR / GZIP arşiv açıcı (1000 girdi)
    let mut s = baslangic_seed ^ 0x07;
    let t0 = std::time::Instant::now();
    let mut red = 0usize;
    for i in 0..1000 {
        let bytes = fuzz_girdi_uret(&mut s, (i % 600) + 1);
        let arsiv_yolu = tmp.join("fuzz.tar.gz");
        std::fs::write(&arsiv_yolu, &bytes).unwrap();
        let hedef = tmp.join("out");
        let sha = crate::manifest::sha256_hex(&bytes);
        if guvenli_targz_ac(&arsiv_yolu, &sha, &hedef).is_err() {
            red += 1;
        }
        let _ = std::fs::remove_dir_all(&hedef);
    }
    println!(
        "FUZZ_RAPOR|ustar_gzip|girdi=1000|seed=0x{:x}|sure_ms={}|hata={red}|panik=0",
        baslangic_seed ^ 0x07,
        t0.elapsed().as_millis()
    );

    // 8. JSON indeks ayrıştırıcısı (2000 girdi)
    let mut s = baslangic_seed ^ 0x08;
    let t0 = std::time::Instant::now();
    let mut red = 0usize;
    for i in 0..2000 {
        let bytes = fuzz_girdi_uret(&mut s, (i % 200) + 1);
        if imzali_indeks_ayristir("ornek", &bytes, 1_700_000_000).is_err() {
            red += 1;
        }
    }
    println!(
        "FUZZ_RAPOR|json_indeks|girdi=2000|seed=0x{:x}|sure_ms={}|hata={red}|panik=0",
        baslangic_seed ^ 0x08,
        t0.elapsed().as_millis()
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn iki_projeli_ortak_onbellek_temizle_koruma_testi() {
    let _guard = KADIR_HOME_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = gecici_dizin("iki_proje");
    let kh = tmp.join("kadir_home");
    let p1 = tmp.join("proje1");
    let p2 = tmp.join("proje2");
    for (p, ad) in [(&p1, "proje1"), (&p2, "proje2")] {
        std::fs::create_dir_all(p.join("src")).unwrap();
        std::fs::write(
            p.join("kadir.toml"),
            format!("[paket]\nad = \"{ad}\"\nsurum = \"0.1.0\"\ntur = \"konsol\"\ngiris = \"src/ana.ak\"\n"),
        )
        .unwrap();
        std::fs::write(
            p.join("src/ana.ak"),
            "\"ornek-matematik\" kütüphanesini mat olarak kullan.\nmat kütüphanesindeki topla işini 10 ve 20 ile yap, sonucu toplam olarak aklında tut.\ntoplam de.\n",
        )
        .unwrap();
    }

    let (kp, pk) = ed25519_test_anahtari();
    let mut guven = GuvenKoku::yeni("test.kadir.org");
    guven.anahtar_ekle("k1", pk, false);
    let (gz, arsiv_sha, agac_sha) = paket_targz_olustur(
        &tmp,
        "ornek-matematik",
        "org.kadir.matematik",
        "1.2.0",
        "",
        "topla diye bir iş oluştur:\n    birinci ve ikinci sayıları al.\n    birinci + ikinci sonucunu geri ver.\ntamamdır.\ntopla işini dışarıya aç.\n",
    );
    let simdi = 1_700_000_000u64;
    let json = format!(
        "{{\"bicim_surumu\":1,\"ad\":\"ornek-matematik\",\"kimlik\":\"org.kadir.matematik\",\"indeks_surumu\":1,\"olusturulma_zamani\":{simdi},\"gecerlilik_sonu\":{},\"surumler\":[{{\"surum\":\"1.2.0\",\"kaldirildi\":false,\"kadir_surumu\":\">=0.1.0\",\"arsiv_sha256\":\"{arsiv_sha}\",\"agac_sha256\":\"{agac_sha}\",\"arsiv_boyutu\":{},\"bagimliliklar\":[]}}]}}",
        simdi + 86_400,
        gz.len()
    )
    .into_bytes();
    let sig = imzala_indeks(&kp, "k1", "test.kadir.org", "ornek-matematik", &json);
    let mut routes = std::collections::HashMap::new();
    routes.insert("/indeks/ornek-matematik.json".into(), (200, json));
    routes.insert("/indeks/ornek-matematik.json.sig".into(), (200, sig));
    routes.insert("/paketler/ornek-matematik/1.2.0.tar.gz".into(), (200, gz));

    let sunucu = TestSunucusu::baslat(&tmp, "iki_proje", routes);
    unsafe {
        std::env::set_var("KADIR_HOME", &kh);
    }

    let b1 = PaketCliBaglam {
        proje_dir: p1.clone(),
        depo_url: sunucu.temel_url.clone(),
        guven_koku: guven.clone(),
        ozel_test_ca_pem: Some(sunucu.ca_pem.clone()),
        simdi_unix_sn: Some(simdi + 10),
        etkilesimli_girdi_izinli: false,
        test_islem_hata: None,
    };
    let mut b2 = b1.clone();
    b2.proje_dir = p2.clone();

    // 1. Birinci proje paketi indirir ve kilitler
    komutu_calistir(
        &[
            "ekle".into(),
            "ornek-matematik".into(),
            "@1.2.0".into(),
            "--onayla".into(),
        ],
        &b1,
    )
    .unwrap();

    // 2. İkinci proje aynı paketi ekler ve sunucu kapatıldıktan sonra çevrimdışı derlenir
    komutu_calistir(
        &[
            "ekle".into(),
            "ornek-matematik".into(),
            "@1.2.0".into(),
            "--onayla".into(),
        ],
        &b2,
    )
    .unwrap();
    sunucu.kapat();

    // 3. Birinci proje paketi kaldırır ve varsayılan temizleme çalıştırır
    komutu_calistir(&["kaldır".into(), "ornek-matematik".into()], &b1).unwrap();
    let temiz_cikti = komutu_calistir(&["temizle".into(), "--onayla".into()], &b1).unwrap();
    assert!(temiz_cikti.contains("varsayılan modda silinmez"));

    // 4. İkinci projenin çevrimdışı derlemesi ve çalıştırması bozulmamış olmalı
    let kur2 = komutu_calistir(&["kur".into(), "--cevrimdisi".into()], &b2).unwrap();
    assert!(kur2.contains("Çevrimdışı doğrulandı: 1 kilitli paket hazır"));
    let (_, ir) = compile_to_ir_with_trust(&p2.join("src/ana.ak"), &guven).unwrap();
    let obj = CraneliftBackend.emit_object(&ir, &Triple::host()).unwrap();
    let elf = tmp.join("p2_elf");
    link_executable(&obj, &elf).unwrap();
    let run_out = Command::new(&elf)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(run_out.status.success());
    assert_eq!(String::from_utf8_lossy(&run_out.stdout).trim(), "30");

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn iki_ayri_surec_eszamanli_derleme_ve_temizlik_testi() {
    let tmp = gecici_dizin("surec_link");
    let ak_path = tmp.join("ornek.ak");
    std::fs::write(&ak_path, "toplam, 19 + 23 olsun.\ntoplam de.\n").unwrap();

    // 1. Başarısız bağlama işleminde geçici .o / .kadir_elf_tmp kalmamalı
    let bad_out = tmp.join("basarisiz_elf");
    let bad_res = link_executable(b"bozuk-nesne-baytlari", &bad_out);
    assert!(bad_res.is_err());
    assert!(!bad_out.exists());
    let artan_tmp: Vec<_> = std::fs::read_dir(&tmp)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with(".kadir_elf_tmp")
        })
        .collect();
    assert!(artan_tmp.is_empty(), "geçici ELF dosyası kalmamalı");

    // 2. Aynı süreç içinde eşzamanlı link_executable çağrıları aynı hedefe çakışmamalı
    let (_, ir) = compile_to_ir(&ak_path).unwrap();
    let obj = CraneliftBackend.emit_object(&ir, &Triple::host()).unwrap();
    let ortak_hedef = tmp.join("ortak_thread_elf");
    let mut handles = Vec::new();
    for _ in 0..4 {
        let obj_c = obj.clone();
        let out_c = ortak_hedef.clone();
        handles.push(std::thread::spawn(move || link_executable(&obj_c, &out_c)));
    }
    for h in handles {
        h.join().unwrap().unwrap();
    }
    let out = Command::new(&ortak_hedef)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "42");

    // 3. İki ayrı `kadir` işletim sistemi sürecinin eşzamanlı aynı hedefe derleme yapması
    let kadir_bin = std::env::current_exe().ok().and_then(|exe| {
        exe.parent().and_then(|dir| {
            dir.ancestors().take(6).find_map(|anc| {
                [
                    anc.join("kadir"),
                    anc.join("debug/kadir"),
                    anc.join("release/kadir"),
                ]
                .into_iter()
                .find(|cand| cand.is_file())
            })
        })
    });
    if let Some(bin) = kadir_bin {
        let surec_hedef = tmp.join("ortak_surec_elf");
        let c1 = Command::new(&bin)
            .args([
                "derle",
                ak_path.to_str().unwrap(),
                "-o",
                surec_hedef.to_str().unwrap(),
            ])
            .spawn()
            .unwrap();
        let c2 = Command::new(&bin)
            .args([
                "derle",
                ak_path.to_str().unwrap(),
                "-o",
                surec_hedef.to_str().unwrap(),
            ])
            .spawn()
            .unwrap();
        let o1 = c1.wait_with_output().unwrap();
        let o2 = c2.wait_with_output().unwrap();
        assert!(
            o1.status.success(),
            "süreç 1 başarısız: {}",
            String::from_utf8_lossy(&o1.stderr)
        );
        assert!(
            o2.status.success(),
            "süreç 2 başarısız: {}",
            String::from_utf8_lossy(&o2.stderr)
        );
        let run = Command::new(&surec_hedef)
            .env("KADIR_LEAK_CHECK", "1")
            .output()
            .unwrap();
        assert!(run.status.success());
        assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "42");
    }

    let _ = std::fs::remove_dir_all(&tmp);
}
