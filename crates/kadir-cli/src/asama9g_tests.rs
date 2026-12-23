//! Aşama 9G: `kadir paket` CLI iş akışları, yerel HTTPS deposu uçtan uca testleri,
//! işlem günlüğü çökme kurtarma ve negatif güvenlik testleri.

use crate::agac_ozeti::agac_sha256_hesapla;
use crate::asama9e_tests::{ed25519_test_anahtari, imzala_indeks, self_signed_cert_uret};
use crate::asama9f_tests::KADIR_HOME_LOCK;
use crate::imza::GuvenKoku;
use crate::islem::{IslemHataNoktasi, islem_kurtar};
use crate::manifest::sha256_hex;
use crate::paket_cli::{PaketCliBaglam, komutu_calistir};
use crate::{compile_to_ir_with_trust, link_executable};
use flate2::Compression;
use flate2::write::GzEncoder;
use kadir_codegen::Backend;
use kadir_codegen::cranelift::CraneliftBackend;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use target_lexicon::Triple;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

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

pub(crate) fn paket_targz_olustur(
    tmp: &Path,
    ad: &str,
    kimlik: &str,
    surum: &str,
    deps_toml: &str,
    ak_src: &str,
) -> (Vec<u8>, String, String) {
    let src_dir = tmp.join(format!("9g_pkg_{ad}_{surum}"));
    if src_dir.exists() {
        let _ = std::fs::remove_dir_all(&src_dir);
    }
    std::fs::create_dir_all(src_dir.join("src")).unwrap();
    let toml = format!(
        "[paket]\nad = \"{ad}\"\nkimlik = \"{kimlik}\"\nsurum = \"{surum}\"\ntur = \"kutuphane\"\naciklama = \"{ad} paketi\"\nyayimci = \"Kadir Test\"\nlisans = \"MIT\"\nkadir_surumu = \">=0.1.0\"\ngiris = \"src/ana.ak\"\n{deps_toml}"
    );
    std::fs::write(src_dir.join("kadir.toml"), toml.as_bytes()).unwrap();
    std::fs::write(src_dir.join("src/ana.ak"), ak_src.as_bytes()).unwrap();
    let tree_sha = agac_sha256_hesapla(&src_dir).unwrap();

    let mut tar = Vec::new();
    tar.extend_from_slice(&tar_ustar(b"src/", b'5', b""));
    tar.extend_from_slice(&tar_ustar(b"kadir.toml", b'0', toml.as_bytes()));
    tar.extend_from_slice(&tar_ustar(b"src/ana.ak", b'0', ak_src.as_bytes()));
    tar.extend_from_slice(&[0u8; 1024]);
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&tar).unwrap();
    let gz = enc.finish().unwrap();
    let arsiv_sha = sha256_hex(&gz);
    let _ = std::fs::remove_dir_all(&src_dir);
    (gz, arsiv_sha, tree_sha)
}

pub(crate) struct TestSunucusu {
    pub(crate) temel_url: String,
    pub(crate) ca_pem: Vec<u8>,
    durdur: tokio::sync::oneshot::Sender<()>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl TestSunucusu {
    #[allow(deprecated)]
    pub(crate) fn baslat(tmp: &Path, tag: &str, yanitlar: HashMap<String, (u16, Vec<u8>)>) -> Self {
        let cert_dir = tmp.join(format!("tls_{tag}"));
        std::fs::create_dir_all(&cert_dir).unwrap();
        let (ca_pem, certs, key) = self_signed_cert_uret(&cert_dir, "DNS:localhost", tag);
        let tls_cfg = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(certs, key)
            .unwrap();
        let acceptor = TlsAcceptor::from(Arc::new(tls_cfg));
        let routes = Arc::new(yanitlar);
        let (addr_tx, addr_rx) = std::sync::mpsc::channel();
        let (durdur_tx, mut durdur_rx) = tokio::sync::oneshot::channel();

        let handle = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(async move {
                let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                addr_tx.send(listener.local_addr().unwrap()).unwrap();
                loop {
                    tokio::select! {
                        _ = &mut durdur_rx => break,
                        res = listener.accept() => {
                            let Ok((stream, _)) = res else { continue; };
                            let acc = acceptor.clone();
                            let routes = routes.clone();
                            tokio::spawn(async move {
                                let Ok(mut tls) = acc.accept(stream).await else { return; };
                                let mut buf = [0u8; 4096];
                                let Ok(n) = tls.read(&mut buf).await else { return; };
                                let req = String::from_utf8_lossy(&buf[..n]);
                                let path = req
                                    .lines()
                                    .next()
                                    .and_then(|l| l.split_whitespace().nth(1))
                                    .unwrap_or("/");
                                let (code, body) = routes
                                    .get(path)
                                    .cloned()
                                    .unwrap_or((404, b"yok".to_vec()));
                                let reason = if code == 200 { "OK" } else { "Not Found" };
                                let hdr = format!(
                                    "HTTP/1.1 {code} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    body.len()
                                );
                                let _ = tls.write_all(hdr.as_bytes()).await;
                                let _ = tls.write_all(&body).await;
                                let _ = tls.shutdown().await;
                            });
                        }
                    }
                }
            });
        });

        let addr = addr_rx.recv().unwrap();
        Self {
            temel_url: format!("https://localhost:{}", addr.port()),
            ca_pem,
            durdur: durdur_tx,
            handle: Some(handle),
        }
    }

    pub(crate) fn kapat(mut self) {
        let _ = self.durdur.send(());
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn s(vals: &[&str]) -> Vec<String> {
    vals.iter().map(|v| (*v).to_string()).collect()
}

fn gecici_dizin(ad: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kadir_9g_{ad}_{}", std::process::id()));
    if dir.exists() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn uctan_uca_cli_ekle_denetle_listele_bilgi_elf_ve_cevrimdisi() {
    let _guard = KADIR_HOME_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = gecici_dizin("e2e");
    let kadir_home = tmp.join("kadir_home");
    let proje_dir = tmp.join("uygulamam");
    std::fs::create_dir_all(proje_dir.join("src")).unwrap();
    std::fs::write(
        proje_dir.join("kadir.toml"),
        "[paket]\nad = \"uygulamam\"\nsurum = \"0.1.0\"\ntur = \"konsol\"\ngiris = \"src/ana.ak\"\n",
    )
    .unwrap();
    std::fs::write(
        proje_dir.join("src/ana.ak"),
        "\"ornek-matematik\" kütüphanesini mat olarak kullan.\n\nmat kütüphanesindeki topla işini 10 ve 20 ile yap, sonucu toplam olarak aklında tut.\ntoplam de.\n",
    )
    .unwrap();

    let (kp, pk) = ed25519_test_anahtari();
    let mut guven = GuvenKoku::yeni("test.kadir.org");
    guven.anahtar_ekle("k1", pk, false);

    let (ts_gz, ts_arsiv, ts_agac) = paket_targz_olustur(
        &tmp,
        "temel-sayi",
        "org.kadir.temel-sayi",
        "1.0.0",
        "",
        "birim diye bir iş oluştur:\n    1 sonucunu geri ver.\ntamamdır.\nbirim işini dışarıya aç.\n",
    );
    let (mat12_gz, mat12_arsiv, mat12_agac) = paket_targz_olustur(
        &tmp,
        "ornek-matematik",
        "org.kadir.matematik",
        "1.2.0",
        "\n[bagimliliklar]\ntemel-sayi = \"^1.0.0\"\n",
        "topla diye bir iş oluştur:\n    birinci ve ikinci sayıları al.\n    birinci + ikinci sonucunu geri ver.\ntamamdır.\ntopla işini dışarıya aç.\n",
    );
    let (mat13_gz, mat13_arsiv, mat13_agac) = paket_targz_olustur(
        &tmp,
        "ornek-matematik",
        "org.kadir.matematik",
        "1.3.0",
        "\n[bagimliliklar]\ntemel-sayi = \"^1.0.0\"\n",
        "topla diye bir iş oluştur:\n    birinci ve ikinci sayıları al.\n    birinci + ikinci sonucunu geri ver.\ntamamdır.\ntopla işini dışarıya aç.\n",
    );

    let simdi = 1_700_000_000u64;
    let ts_json = format!(
        "{{\"bicim_surumu\":1,\"ad\":\"temel-sayi\",\"kimlik\":\"org.kadir.temel-sayi\",\"indeks_surumu\":1,\"olusturulma_zamani\":{simdi},\"gecerlilik_sonu\":{},\"surumler\":[{{\"surum\":\"1.0.0\",\"kaldirildi\":false,\"kadir_surumu\":\">=0.1.0\",\"arsiv_sha256\":\"{ts_arsiv}\",\"agac_sha256\":\"{ts_agac}\",\"arsiv_boyutu\":{},\"bagimliliklar\":[]}}]}}",
        simdi + 86_400,
        ts_gz.len()
    )
    .into_bytes();
    let ts_sig = imzala_indeks(&kp, "k1", "test.kadir.org", "temel-sayi", &ts_json);

    let mat_json = format!(
        "{{\"bicim_surumu\":1,\"ad\":\"ornek-matematik\",\"kimlik\":\"org.kadir.matematik\",\"indeks_surumu\":1,\"olusturulma_zamani\":{simdi},\"gecerlilik_sonu\":{},\"surumler\":[{{\"surum\":\"1.2.0\",\"kaldirildi\":false,\"kadir_surumu\":\">=0.1.0\",\"arsiv_sha256\":\"{mat12_arsiv}\",\"agac_sha256\":\"{mat12_agac}\",\"arsiv_boyutu\":{},\"bagimliliklar\":[{{\"ad\":\"temel-sayi\",\"kimlik\":\"org.kadir.temel-sayi\",\"aralik\":\"^1.0.0\"}}]}},{{\"surum\":\"1.3.0\",\"kaldirildi\":false,\"kadir_surumu\":\">=0.1.0\",\"arsiv_sha256\":\"{mat13_arsiv}\",\"agac_sha256\":\"{mat13_agac}\",\"arsiv_boyutu\":{},\"bagimliliklar\":[{{\"ad\":\"temel-sayi\",\"kimlik\":\"org.kadir.temel-sayi\",\"aralik\":\"^1.0.0\"}}]}}]}}",
        simdi + 86_400,
        mat12_gz.len(),
        mat13_gz.len()
    )
    .into_bytes();
    let mat_sig = imzala_indeks(&kp, "k1", "test.kadir.org", "ornek-matematik", &mat_json);

    let mut routes = HashMap::new();
    routes.insert("/indeks/temel-sayi.json".into(), (200, ts_json));
    routes.insert("/indeks/temel-sayi.json.sig".into(), (200, ts_sig));
    routes.insert("/indeks/ornek-matematik.json".into(), (200, mat_json));
    routes.insert("/indeks/ornek-matematik.json.sig".into(), (200, mat_sig));
    routes.insert("/paketler/temel-sayi/1.0.0.tar.gz".into(), (200, ts_gz));
    routes.insert(
        "/paketler/ornek-matematik/1.2.0.tar.gz".into(),
        (200, mat12_gz),
    );
    routes.insert(
        "/paketler/ornek-matematik/1.3.0.tar.gz".into(),
        (200, mat13_gz),
    );

    let sunucu = TestSunucusu::baslat(&tmp, "e2e", routes);
    unsafe {
        std::env::set_var("KADIR_HOME", &kadir_home);
    }

    let baglam = PaketCliBaglam {
        proje_dir: proje_dir.clone(),
        depo_url: sunucu.temel_url.clone(),
        guven_koku: guven.clone(),
        ozel_test_ca_pem: Some(sunucu.ca_pem.clone()),
        simdi_unix_sn: Some(simdi + 10),
        etkilesimli_girdi_izinli: false,
        test_islem_hata: None,
    };

    // 1. Onaysız `ekle` reddedilmeli ve güvenlik uyarısını göstermeli
    let onaysiz = komutu_calistir(&s(&["ekle", "ornek-matematik", "@1.2.0"]), &baglam).unwrap_err();
    assert!(
        onaysiz.1.contains("betik veya komut çalıştırılmaz"),
        "actual err: {}",
        onaysiz.1
    );
    assert!(!proje_dir.join("kadir.lock").exists());

    // 2. `--onayla` ile `ekle` başarılı olmalı
    let ekle_out = komutu_calistir(
        &s(&["ekle", "ornek-matematik", "@1.2.0", "--onayla"]),
        &baglam,
    )
    .unwrap();
    assert!(ekle_out.contains("ornek-matematik 1.2.0"));
    assert!(proje_dir.join("kadir.lock").is_file());

    // 3. `denetle`, `listele` ve `bilgi`
    let denetle_out = komutu_calistir(&s(&["denetle"]), &baglam).unwrap();
    assert!(denetle_out.contains("2 paket doğrulandı."));
    assert!(denetle_out.contains("Sorun bulunamadı."));

    let listele_out = komutu_calistir(&s(&["listele"]), &baglam).unwrap();
    assert!(listele_out.contains("ornek-matematik 1.2.0"));
    assert!(listele_out.contains("temel-sayi 1.0.0"));
    assert!(listele_out.contains("1 doğrudan bağımlılık"));
    assert!(listele_out.contains("2 farklı paket"));

    let bilgi_out = komutu_calistir(&s(&["bilgi", "ornek-matematik"]), &baglam).unwrap();
    assert!(bilgi_out.contains("org.kadir.matematik"));
    assert!(bilgi_out.contains("Doğrulandı"));

    // 4. Native ELF derleme, `file` çıktısı ve KADIR_LEAK_CHECK=1 ile çalıştırma (çıktı: 30)
    let (_, ir) = compile_to_ir_with_trust(&proje_dir.join("src/ana.ak"), &guven).unwrap();
    let obj = CraneliftBackend.emit_object(&ir, &Triple::host()).unwrap();
    let elf_path = tmp.join("paket_test");
    link_executable(&obj, &elf_path).unwrap();
    let file_out = Command::new("file").arg(&elf_path).output().unwrap();
    let file_str = String::from_utf8_lossy(&file_out.stdout);
    assert!(
        file_str.contains("ELF 64-bit"),
        "beklenmeyen file çıktısı: {file_str}"
    );
    let run_out = Command::new(&elf_path)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(run_out.status.success());
    assert_eq!(String::from_utf8_lossy(&run_out.stdout).trim(), "30");

    // 5. İnterneti kes (sunucuyu kapat) ve çevrimdışı doğrulama + yeniden derleme yap
    sunucu.kapat();
    let kur_offline = komutu_calistir(&s(&["kur", "--cevrimdisi"]), &baglam).unwrap();
    assert!(kur_offline.contains("Çevrimdışı doğrulandı: 2 kilitli paket hazır"));
    let (_, ir2) = compile_to_ir_with_trust(&proje_dir.join("src/ana.ak"), &guven).unwrap();
    let obj2 = CraneliftBackend.emit_object(&ir2, &Triple::host()).unwrap();
    let elf2 = tmp.join("paket_test_offline");
    link_executable(&obj2, &elf2).unwrap();
    let run_out2 = Command::new(&elf2)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(run_out2.status.success());
    assert_eq!(String::from_utf8_lossy(&run_out2.stdout).trim(), "30");

    // 6. Kaldır ve temizle önizleme + onaylı temizle
    let kaldir_out = komutu_calistir(&s(&["kaldır", "ornek-matematik"]), &baglam).unwrap();
    assert!(kaldir_out.contains("Doğrudan bağımlılık kaldırıldı"));

    // Varsayılan temizle doğrulanmış paketleri korumalı
    let temizle_varsayilan = komutu_calistir(&s(&["temizle"]), &baglam).unwrap();
    assert!(temizle_varsayilan.contains("varsayılan modda silinmez"));

    // `--tumu` önizleme ve `--onayla` ile temizleme
    let temizle_onizleme = komutu_calistir(&s(&["temizle", "--tumu"]), &baglam).unwrap();
    assert!(temizle_onizleme.contains("Önizleme modu"));
    assert!(temizle_onizleme.contains("çevrimdışı derlemelerini etkileyebilir"));
    let temizle_onayli = komutu_calistir(&s(&["temizle", "--tumu", "--onayla"]), &baglam).unwrap();
    assert!(temizle_onayli.contains("2 önbellek girdisi silindi."));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn islem_kurtarma_uretim_guven_koku_ve_negatif_cli_testleri() {
    let _guard = KADIR_HOME_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = gecici_dizin("neg");
    let kadir_home = tmp.join("kadir_home");
    let proje_dir = tmp.join("proje");
    std::fs::create_dir_all(proje_dir.join("src")).unwrap();
    let ilk_toml =
        "[paket]\nad = \"proje\"\nsurum = \"0.1.0\"\ntur = \"konsol\"\ngiris = \"src/ana.ak\"\n";
    std::fs::write(proje_dir.join("kadir.toml"), ilk_toml).unwrap();
    std::fs::write(proje_dir.join("src/ana.ak"), "\"selam\" de.\n").unwrap();

    unsafe {
        std::env::set_var("KADIR_HOME", &kadir_home);
    }

    // 1. Üretim güven kökü boşken ekle komutu kapalı (fail-closed) reddetmeli
    let uretim_baglam = PaketCliBaglam::uretim(proje_dir.clone());
    let uretim_err =
        komutu_calistir(&s(&["ekle", "ornek-matematik", "--onayla"]), &uretim_baglam).unwrap_err();
    assert!(
        uretim_err.1.contains("açık anahtarı yapılandırılmamış"),
        "actual err: {}",
        uretim_err.1
    );

    // 2. İşlem günlüğü çökme kurtarma testi (ManifestSonrasi)
    let (kp, pk) = ed25519_test_anahtari();
    let mut guven = GuvenKoku::yeni("test.kadir.org");
    guven.anahtar_ekle("k1", pk, false);
    let (p_gz, p_arsiv, p_agac) = paket_targz_olustur(
        &tmp,
        "ornek-matematik",
        "org.kadir.matematik",
        "1.2.0",
        "",
        "\"ok\" de.\n",
    );
    let simdi = 1_700_000_000u64;
    let p_json = format!(
        "{{\"bicim_surumu\":1,\"ad\":\"ornek-matematik\",\"kimlik\":\"org.kadir.matematik\",\"indeks_surumu\":1,\"olusturulma_zamani\":{simdi},\"gecerlilik_sonu\":{},\"surumler\":[{{\"surum\":\"1.2.0\",\"kaldirildi\":false,\"kadir_surumu\":\">=0.1.0\",\"arsiv_sha256\":\"{p_arsiv}\",\"agac_sha256\":\"{p_agac}\",\"arsiv_boyutu\":{},\"bagimliliklar\":[]}}]}}",
        simdi + 86_400,
        p_gz.len()
    )
    .into_bytes();
    let p_sig = imzala_indeks(&kp, "k1", "test.kadir.org", "ornek-matematik", &p_json);
    let mut routes = HashMap::new();
    routes.insert("/indeks/ornek-matematik.json".into(), (200, p_json));
    routes.insert("/indeks/ornek-matematik.json.sig".into(), (200, p_sig));
    routes.insert("/paketler/ornek-matematik/1.2.0.tar.gz".into(), (200, p_gz));
    let sunucu = TestSunucusu::baslat(&tmp, "neg", routes);

    let mut cokme_baglam = PaketCliBaglam {
        proje_dir: proje_dir.clone(),
        depo_url: sunucu.temel_url.clone(),
        guven_koku: guven,
        ozel_test_ca_pem: Some(sunucu.ca_pem.clone()),
        simdi_unix_sn: Some(simdi + 10),
        etkilesimli_girdi_izinli: false,
        test_islem_hata: Some(IslemHataNoktasi::ManifestSonrasi),
    };
    let cokme_err = komutu_calistir(
        &s(&["ekle", "ornek-matematik", "@1.2.0", "--onayla"]),
        &cokme_baglam,
    )
    .unwrap_err();
    assert!(cokme_err.1.contains("Simüle edilmiş işlem kesintisi"));
    let kurtarma = islem_kurtar(&proje_dir).unwrap();
    assert!(kurtarma.is_some());
    assert_eq!(
        std::fs::read_to_string(proje_dir.join("kadir.toml")).unwrap(),
        ilk_toml
    );
    assert!(!proje_dir.join("kadir.lock").exists());

    // 3. Normal ekle sonrası önbellek kurcalama ve sessiz onarım yapılmaması testi
    cokme_baglam.test_islem_hata = None;
    komutu_calistir(
        &s(&["ekle", "ornek-matematik", "@1.2.0", "--onayla"]),
        &cokme_baglam,
    )
    .unwrap();
    let kurcalanan_ak = kadir_home
        .join("önbellek")
        .join("org.kadir.matematik")
        .join("1.2.0")
        .join("src")
        .join("ana.ak");
    std::fs::write(&kurcalanan_ak, "// kurcalandi\n").unwrap();
    let denetle_err = komutu_calistir(&s(&["denetle"]), &cokme_baglam).unwrap_err();
    assert!(denetle_err.1.contains("Paket önbelleği değiştirilmiş"));
    assert!(denetle_err.1.contains("kadir paket kur"));
    assert_eq!(
        std::fs::read_to_string(&kurcalanan_ak).unwrap(),
        "// kurcalandi\n"
    );

    sunucu.kapat();
    let _ = std::fs::remove_dir_all(&tmp);
}
