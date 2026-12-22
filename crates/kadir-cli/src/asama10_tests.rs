//! Aşama 10: Genel Stabilizasyon, Güvenlik Denetimi, Deterministik Fuzz,
//! İşlem Kurtarma, Canonical Tree Hash ve Hata Yolu Bellek Sızıntısı Testleri.

use crate::agac_ozeti::agac_sha256_hesapla;
use crate::arsiv::guvenli_targz_ac;
use crate::asama9f_tests::KADIR_HOME_LOCK;
use crate::imza::imzali_indeks_ayristir;
use crate::islem::islem_kurtar;
use crate::kilit::KilitDosyasi;
use crate::manifest::{Manifest, parse_semver, parse_surum_araligi};
use crate::paket_cli::{PaketCliBaglam, komutu_calistir};
use crate::{compile_to_ir, link_executable};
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
    let eski_toml = "[paket]\nad = \"p\"\nsurum = \"0.1.0\"\ntur = \"konsol\"\ngiris = \"ana.ak\"\n";
    let yeni_toml = "[paket]\nad = \"p\"\nsurum = \"0.2.0\"\ntur = \"konsol\"\ngiris = \"ana.ak\"\n";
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
        assert!(!idir.exists(), "nokta={nokta} sonrası .kadir_islem kalmamalı");

        let son_toml = std::fs::read_to_string(pdir.join("kadir.toml")).unwrap();
        let son_lock = std::fs::read_to_string(pdir.join("kadir.lock")).unwrap();
        if nokta < 6 {
            assert_eq!(son_toml, eski_toml, "nokta={nokta} eski toml korunmalı");
            assert_eq!(son_lock, eski_lock, "nokta={nokta} eski lock korunmalı");
        } else {
            assert_eq!(son_toml, yeni_toml, "nokta={nokta} tamamlanmış toml korunmalı");
            assert_eq!(son_lock, yeni_lock, "nokta={nokta} tamamlanmış lock korunmalı");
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

#[test]
fn deterministik_fuzz_ayristiricilar_paniksiz() {
    let tmp = gecici_dizin("fuzz");
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next_u8 = || -> u8 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed & 0xff) as u8
    };

    for i in 0..120 {
        let len = (i % 96) + 1;
        let bytes: Vec<u8> = (0..len).map(|_| next_u8()).collect();
        let text = String::from_utf8_lossy(&bytes).into_owned();

        let _ = kadir_syntax::parse(&text);
        let _ = Manifest::parse_and_validate(&text, None);
        let _ = parse_semver(&text, None);
        let _ = parse_surum_araligi(&text, None);
        let _ = KilitDosyasi::parse_and_validate(&text, None);
        let _ = imzali_indeks_ayristir("ornek", &bytes, 1_700_000_000);

        let arsiv_yolu = tmp.join(format!("fuzz_{i}.tar.gz"));
        std::fs::write(&arsiv_yolu, &bytes).unwrap();
        let hedef = tmp.join(format!("out_{i}"));
        let sha = crate::manifest::sha256_hex(&bytes);
        let _ = guvenli_targz_ac(&arsiv_yolu, &sha, &hedef);
        let _ = std::fs::remove_dir_all(&hedef);
    }

    let _ = std::fs::remove_dir_all(&tmp);
}
