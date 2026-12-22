//! Aşama 9E: Yerel TLS 1.3 test sunucusu ile Ed25519 imza, replay, HTTPS, indirme ve katalog testleri.

use crate::agac_ozeti::agac_sha256_hesapla;
use crate::cozucu::{CozumSinirlari, bagimliliklari_coz};
use crate::depo::{DepoIstemcisi, DepoYapilandirma, ImzaliDepoKatalogu};
use crate::imza::{
    GuvenKoku, imza_mesaji_olustur, imzali_indeks_ayristir, indeks_imzasini_dogrula,
    replay_durumunu_denetle_ve_guncelle,
};
use crate::manifest::{Manifest, sha256_hex};
use crate::onbellek::onbellek_dogrula;
use flate2::Compression;
use flate2::write::GzEncoder;
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};
use rustls_pki_types::{CertificateDer, PrivateKeyDer};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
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

fn ornek_paket_targz(tmp: &Path, ad: &str, kimlik: &str, surum: &str) -> (Vec<u8>, String, String) {
    let mut src_dir = tmp.join(format!("pkg_src_{ad}_{surum}"));
    if src_dir.exists() {
        let _ = std::fs::remove_dir_all(&src_dir);
    }
    std::fs::create_dir_all(src_dir.join("src")).unwrap();
    let toml = format!(
        "[paket]\nad = \"{ad}\"\nkimlik = \"{kimlik}\"\nsurum = \"{surum}\"\ntur = \"kutuphane\"\nlisans = \"MIT\"\nkadir_surumu = \">=0.8.0\"\ngiris = \"src/ana.ak\"\n"
    );
    let ak = b"topla diye bir is olustur:\n    a ve b sayilari al.\n    a + b sonucunu geri ver.\ntamamdir.\ntopla isini disariya ac.\n";
    std::fs::write(src_dir.join("kadir.toml"), toml.as_bytes()).unwrap();
    std::fs::write(src_dir.join("src/ana.ak"), ak).unwrap();
    let tree_sha = agac_sha256_hesapla(&src_dir).unwrap();

    let mut tar = Vec::new();
    tar.extend_from_slice(&tar_ustar(b"src/", b'5', b""));
    tar.extend_from_slice(&tar_ustar(b"kadir.toml", b'0', toml.as_bytes()));
    tar.extend_from_slice(&tar_ustar(b"src/ana.ak", b'0', ak));
    tar.extend_from_slice(&[0u8; 1024]);
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&tar).unwrap();
    let gz = enc.finish().unwrap();
    let arsiv_sha = sha256_hex(&gz);
    let _ = std::fs::remove_dir_all(&mut src_dir);
    (gz, arsiv_sha, tree_sha)
}

pub(crate) fn ed25519_test_anahtari() -> (Ed25519KeyPair, [u8; 32]) {
    let rng = SystemRandom::new();
    let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
    let kp = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
    let mut pk = [0u8; 32];
    pk.copy_from_slice(kp.public_key().as_ref());
    (kp, pk)
}

pub(crate) fn imzala_indeks(
    kp: &Ed25519KeyPair,
    kid: &str,
    depo_kimligi: &str,
    paket_adi: &str,
    json_bytes: &[u8],
) -> Vec<u8> {
    let msg = imza_mesaji_olustur(depo_kimligi, paket_adi, json_bytes);
    let sig = kp.sign(&msg);
    let mut hex = String::with_capacity(128);
    for b in sig.as_ref() {
        hex.push_str(&format!("{b:02x}"));
    }
    format!("{{\"kid\":\"{kid}\",\"imza_hex\":\"{hex}\"}}").into_bytes()
}

pub(crate) fn self_signed_cert_uret(
    dir: &Path,
    san: &str,
    tag: &str,
) -> (
    Vec<u8>,
    Vec<CertificateDer<'static>>,
    PrivateKeyDer<'static>,
) {
    let ca_key = dir.join(format!("ca_key_{tag}.pem"));
    let ca_cert = dir.join(format!("ca_cert_{tag}.pem"));
    let leaf_key = dir.join(format!("leaf_key_{tag}.pem"));
    let leaf_csr = dir.join(format!("leaf_{tag}.csr"));
    let leaf_cert = dir.join(format!("leaf_cert_{tag}.pem"));
    let ext_cfg = dir.join(format!("ext_{tag}.cnf"));

    let out1 = std::process::Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:prime256v1",
            "-nodes",
            "-days",
            "1",
            "-subj",
            "/CN=Kadir Test CA",
            "-addext",
            "basicConstraints=critical,CA:TRUE",
            "-addext",
            "keyUsage=critical,keyCertSign,cRLSign",
            "-keyout",
            ca_key.to_str().unwrap(),
            "-out",
            ca_cert.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out1.status.success(),
        "{}",
        String::from_utf8_lossy(&out1.stderr)
    );

    std::fs::write(
        &ext_cfg,
        format!("basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=serverAuth\nsubjectAltName={san}\n"),
    )
    .unwrap();
    let out2 = std::process::Command::new("openssl")
        .args([
            "req",
            "-new",
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:prime256v1",
            "-nodes",
            "-subj",
            "/CN=localhost",
            "-keyout",
            leaf_key.to_str().unwrap(),
            "-out",
            leaf_csr.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out2.status.success(),
        "{}",
        String::from_utf8_lossy(&out2.stderr)
    );

    let out3 = std::process::Command::new("openssl")
        .args([
            "x509",
            "-req",
            "-in",
            leaf_csr.to_str().unwrap(),
            "-CA",
            ca_cert.to_str().unwrap(),
            "-CAkey",
            ca_key.to_str().unwrap(),
            "-CAcreateserial",
            "-days",
            "1",
            "-extfile",
            ext_cfg.to_str().unwrap(),
            "-out",
            leaf_cert.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out3.status.success(),
        "{}",
        String::from_utf8_lossy(&out3.stderr)
    );

    let ca_pem_bytes = std::fs::read(&ca_cert).unwrap();
    let leaf_pem_bytes = std::fs::read(&leaf_cert).unwrap();
    let key_bytes = std::fs::read(&leaf_key).unwrap();
    let mut cert_reader = std::io::BufReader::new(leaf_pem_bytes.as_slice());
    let certs: Vec<CertificateDer<'static>> = rustls_pemfile_minimal_certs(&mut cert_reader);
    let key = rustls_pemfile_minimal_key(&key_bytes);
    (ca_pem_bytes, certs, key)
}

fn pem_der_bloklari(pem: &[u8], etiket: &str) -> Vec<Vec<u8>> {
    let s = std::str::from_utf8(pem).unwrap();
    let begin = format!("-----BEGIN {etiket}-----");
    let end = format!("-----END {etiket}-----");
    let mut res = Vec::new();
    let mut rest = s;
    while let Some(bpos) = rest.find(&begin) {
        let after_b = &rest[bpos + begin.len()..];
        let Some(epos) = after_b.find(&end) else {
            break;
        };
        let b64: String = after_b[..epos]
            .chars()
            .filter(|c| !c.is_ascii_whitespace())
            .collect();
        res.push(base64_decode(&b64));
        rest = &after_b[epos + end.len()..];
    }
    res
}

fn base64_decode(s: &str) -> Vec<u8> {
    let val = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    for chunk in bytes.chunks(4) {
        if chunk.len() < 4 {
            break;
        }
        let a = val(chunk[0]).unwrap_or(0);
        let b = val(chunk[1]).unwrap_or(0);
        let c = if chunk[2] == b'=' {
            0
        } else {
            val(chunk[2]).unwrap_or(0)
        };
        let d = if chunk[3] == b'=' {
            0
        } else {
            val(chunk[3]).unwrap_or(0)
        };
        let n = (a << 18) | (b << 12) | (c << 6) | d;
        out.push(((n >> 16) & 0xff) as u8);
        if chunk[2] != b'=' {
            out.push(((n >> 8) & 0xff) as u8);
        }
        if chunk[3] != b'=' {
            out.push((n & 0xff) as u8);
        }
    }
    out
}

fn rustls_pemfile_minimal_certs(r: &mut std::io::BufReader<&[u8]>) -> Vec<CertificateDer<'static>> {
    use std::io::Read;
    let mut raw = Vec::new();
    r.read_to_end(&mut raw).unwrap();
    pem_der_bloklari(&raw, "CERTIFICATE")
        .into_iter()
        .map(CertificateDer::from)
        .collect()
}

fn rustls_pemfile_minimal_key(pem: &[u8]) -> PrivateKeyDer<'static> {
    if let Some(der) = pem_der_bloklari(pem, "PRIVATE KEY").into_iter().next() {
        return PrivateKeyDer::Pkcs8(der.into());
    }
    let der = pem_der_bloklari(pem, "EC PRIVATE KEY")
        .into_iter()
        .next()
        .unwrap();
    PrivateKeyDer::Sec1(der.into())
}

#[derive(Clone)]
enum YanitModu {
    Tam {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    },
    YarimKes,
    ZamanAsimi,
}

#[allow(deprecated)]
async fn yerel_tls_sunucu_baslat(
    certs: Vec<CertificateDer<'static>>,
    key: PrivateKeyDer<'static>,
    rotalar: Arc<HashMap<String, YanitModu>>,
) -> u16 {
    let config = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();

    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let acc = acceptor.clone();
            let routes = rotalar.clone();
            tokio::spawn(async move {
                let Ok(mut tls) = acc.accept(stream).await else {
                    return;
                };
                let mut req_buf = [0u8; 4096];
                let Ok(n) = tls.read(&mut req_buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req_str = String::from_utf8_lossy(&req_buf[..n]);
                let path = req_str
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                match routes.get(path).cloned() {
                    Some(YanitModu::Tam {
                        status,
                        headers,
                        body,
                    }) => {
                        let mut hdr = format!(
                            "HTTP/1.1 {status} OK\r\nContent-Length: {}\r\nConnection: close\r\n",
                            body.len()
                        );
                        for (k, v) in headers {
                            hdr.push_str(&format!("{k}: {v}\r\n"));
                        }
                        hdr.push_str("\r\n");
                        let _ = tls.write_all(hdr.as_bytes()).await;
                        let _ = tls.write_all(&body).await;
                        let _ = tls.shutdown().await;
                    }
                    Some(YanitModu::YarimKes) => {
                        let _ = tls
                            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5000\r\n\r\nyarim")
                            .await;
                        let _ = tls.shutdown().await;
                    }
                    Some(YanitModu::ZamanAsimi) => {
                        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    }
                    None => {
                        let _ = tls
                            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                            .await;
                        let _ = tls.shutdown().await;
                    }
                }
            });
        }
    });
    port
}

#[test]
fn ed25519_imza_replay_ve_kati_json_testleri() {
    let tmp = std::env::temp_dir().join("kadir_9e_imza");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let (kp1, pk1) = ed25519_test_anahtari();
    let (_, pk2) = ed25519_test_anahtari();

    let mut gk = GuvenKoku::yeni("merkezi");
    gk.anahtar_ekle("k1", pk1, false);
    gk.anahtar_ekle("k_iptal", pk2, true);

    // Üretim güven kökü boş olmalı ve bağlantıyı reddetmeli
    let uretim_gk = GuvenKoku::uretim_varsayilani();
    assert!(
        indeks_imzasini_dogrula(&uretim_gk, "mat", b"{}", b"{}")
            .unwrap_err()
            .kod
            == "K0460"
    );

    let sha_a = "a".repeat(64);
    let sha_b = "b".repeat(64);
    let valid_json = format!(
        r#"{{"bicim_surumu":1,"ad":"mat","kimlik":"org.kadir.mat","indeks_surumu":5,"olusturulma_zamani":1000,"gecerlilik_sonu":2000,"surumler":[{{"surum":"1.0.0","kaldirildi":false,"kadir_surumu":">=0.8.0","arsiv_sha256":"{sha_a}","agac_sha256":"{sha_b}","arsiv_boyutu":512,"bagimliliklar":[]}}]}}"#
    );
    let valid_sig = imzala_indeks(&kp1, "k1", "merkezi", "mat", valid_json.as_bytes());

    // Doğru imza
    assert!(indeks_imzasini_dogrula(&gk, "mat", valid_json.as_bytes(), &valid_sig).is_ok());
    let idx = imzali_indeks_ayristir("mat", valid_json.as_bytes(), 1500).unwrap();

    // Tek karakter değiştirilmiş JSON -> K0463
    let tampered = valid_json.replacen("1.0.0", "1.0.1", 1);
    assert_eq!(
        indeks_imzasini_dogrula(&gk, "mat", tampered.as_bytes(), &valid_sig)
            .unwrap_err()
            .kod,
        "K0463"
    );
    // Başka paket için imzalanmış indeks -> K0463
    assert_eq!(
        indeks_imzasini_dogrula(&gk, "baska", valid_json.as_bytes(), &valid_sig)
            .unwrap_err()
            .kod,
        "K0463"
    );
    // Başka depo kimliği -> K0463
    let mut gk_baska_depo = GuvenKoku::yeni("baska-depo");
    gk_baska_depo.anahtar_ekle("k1", pk1, false);
    assert_eq!(
        indeks_imzasini_dogrula(&gk_baska_depo, "mat", valid_json.as_bytes(), &valid_sig)
            .unwrap_err()
            .kod,
        "K0463"
    );
    // Bilinmeyen kid / iptal edilmiş kid / bozuk imza
    let sig_unk = imzala_indeks(&kp1, "bilinmeyen", "merkezi", "mat", valid_json.as_bytes());
    assert_eq!(
        indeks_imzasini_dogrula(&gk, "mat", valid_json.as_bytes(), &sig_unk)
            .unwrap_err()
            .kod,
        "K0461"
    );
    let sig_rev = imzala_indeks(&kp1, "k_iptal", "merkezi", "mat", valid_json.as_bytes());
    assert_eq!(
        indeks_imzasini_dogrula(&gk, "mat", valid_json.as_bytes(), &sig_rev)
            .unwrap_err()
            .kod,
        "K0461"
    );
    assert_eq!(
        indeks_imzasini_dogrula(
            &gk,
            "mat",
            valid_json.as_bytes(),
            b"{\"kid\":\"k1\",\"imza_hex\":\"aa\"}"
        )
        .unwrap_err()
        .kod,
        "K0462"
    );

    // Replay koruması
    let replay_dir = tmp.join("replay");
    assert!(replay_durumunu_denetle_ve_guncelle(&replay_dir, "merkezi", &idx).is_ok());
    // Aynı sürüm aynı içerik -> OK
    assert!(replay_durumunu_denetle_ve_guncelle(&replay_dir, "merkezi", &idx).is_ok());
    // Aynı sürüm farklı içerik -> K0464
    let mut idx_diff = idx.clone();
    idx_diff.indeks_sha256 = "f".repeat(64);
    assert_eq!(
        replay_durumunu_denetle_ve_guncelle(&replay_dir, "merkezi", &idx_diff)
            .unwrap_err()
            .kod,
        "K0464"
    );
    // Eski sürüm -> K0464
    let mut idx_old = idx.clone();
    idx_old.indeks_surumu = 4;
    assert_eq!(
        replay_durumunu_denetle_ve_guncelle(&replay_dir, "merkezi", &idx_old)
            .unwrap_err()
            .kod,
        "K0464"
    );
    // Süresi dolmuş & gelecek tarihli indeks -> K0465
    assert_eq!(
        imzali_indeks_ayristir("mat", valid_json.as_bytes(), 2500)
            .unwrap_err()
            .kod,
        "K0465"
    );
    assert_eq!(
        imzali_indeks_ayristir("mat", valid_json.as_bytes(), 100)
            .unwrap_err()
            .kod,
        "K0465"
    );

    // Yinelenen JSON anahtarı & aynı SemVer önceliği & negatif/aşırı boyut
    let dup_key = valid_json.replacen("\"ad\":\"mat\",", "\"ad\":\"mat\",\"ad\":\"mat\",", 1);
    assert_eq!(
        imzali_indeks_ayristir("mat", dup_key.as_bytes(), 1500)
            .unwrap_err()
            .kod,
        "K0465"
    );
    let same_prec = format!(
        r#"{{"bicim_surumu":1,"ad":"mat","kimlik":"org.kadir.mat","indeks_surumu":1,"olusturulma_zamani":1000,"gecerlilik_sonu":2000,"surumler":[{{"surum":"1.0.0+b1","kaldirildi":false,"kadir_surumu":null,"arsiv_sha256":"{sha_a}","agac_sha256":"{sha_b}","arsiv_boyutu":10,"bagimliliklar":[]}},{{"surum":"1.0.0+b2","kaldirildi":false,"kadir_surumu":null,"arsiv_sha256":"{sha_a}","agac_sha256":"{sha_b}","arsiv_boyutu":10,"bagimliliklar":[]}}]}}"#
    );
    assert_eq!(
        imzali_indeks_ayristir("mat", same_prec.as_bytes(), 1500)
            .unwrap_err()
            .kod,
        "K0465"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn yerel_tls_sunucusu_ile_uc_tan_uca_depo_guvenlik_ve_katalog_testleri() {
    let tmp = std::env::temp_dir().join("kadir_9e_tls_e2e");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let (ca_pem, certs, key) = self_signed_cert_uret(&tmp, "DNS:localhost,IP:127.0.0.1", "ok");
    let (bad_host_pem, bad_certs, bad_key) =
        self_signed_cert_uret(&tmp, "DNS:yanlis.example", "bad");
    let (kp, pk) = ed25519_test_anahtari();

    let (gz, arsiv_sha, tree_sha) = ornek_paket_targz(&tmp, "mat", "org.kadir.mat", "1.2.0");
    let idx_json = format!(
        r#"{{"bicim_surumu":1,"ad":"mat","kimlik":"org.kadir.mat","indeks_surumu":1,"olusturulma_zamani":1000,"gecerlilik_sonu":2000,"surumler":[{{"surum":"1.2.0","kaldirildi":false,"kadir_surumu":">=0.8.0","arsiv_sha256":"{arsiv_sha}","agac_sha256":"{tree_sha}","arsiv_boyutu":{},"bagimliliklar":[]}}]}}"#,
        gz.len()
    );
    let idx_sig = imzala_indeks(&kp, "test-k1", "merkezi", "mat", idx_json.as_bytes());

    // Uyumsuz manifestli arşiv (indeks 1.2.0 diyor ama arşiv içi kadir.toml 9.9.9!)
    let (gz_uyumsuz, sha_uyumsuz, tree_uyumsuz) =
        ornek_paket_targz(&tmp, "sahte", "org.kadir.sahte", "9.9.9");
    let idx_sahte = format!(
        r#"{{"bicim_surumu":1,"ad":"sahte","kimlik":"org.kadir.sahte","indeks_surumu":1,"olusturulma_zamani":1000,"gecerlilik_sonu":2000,"surumler":[{{"surum":"1.0.0","kaldirildi":false,"kadir_surumu":">=0.8.0","arsiv_sha256":"{sha_uyumsuz}","agac_sha256":"{tree_uyumsuz}","arsiv_boyutu":{},"bagimliliklar":[]}}]}}"#,
        gz_uyumsuz.len()
    );
    let sig_sahte = imzala_indeks(&kp, "test-k1", "merkezi", "sahte", idx_sahte.as_bytes());

    let mut rotalar = HashMap::new();
    rotalar.insert(
        "/indeks/mat.json".to_string(),
        YanitModu::Tam {
            status: 200,
            headers: vec![],
            body: idx_json.as_bytes().to_vec(),
        },
    );
    rotalar.insert(
        "/indeks/mat.json.sig".to_string(),
        YanitModu::Tam {
            status: 200,
            headers: vec![],
            body: idx_sig,
        },
    );
    rotalar.insert(
        "/paketler/mat/1.2.0.tar.gz".to_string(),
        YanitModu::Tam {
            status: 200,
            headers: vec![],
            body: gz,
        },
    );
    rotalar.insert(
        "/indeks/sahte.json".to_string(),
        YanitModu::Tam {
            status: 200,
            headers: vec![],
            body: idx_sahte.into_bytes(),
        },
    );
    rotalar.insert(
        "/indeks/sahte.json.sig".to_string(),
        YanitModu::Tam {
            status: 200,
            headers: vec![],
            body: sig_sahte,
        },
    );
    rotalar.insert(
        "/paketler/sahte/1.0.0.tar.gz".to_string(),
        YanitModu::Tam {
            status: 200,
            headers: vec![],
            body: gz_uyumsuz,
        },
    );
    rotalar.insert(
        "/indeks/redirect.json".to_string(),
        YanitModu::Tam {
            status: 302,
            headers: vec![("Location".into(), "http://127.0.0.1/x".into())],
            body: vec![],
        },
    );
    rotalar.insert(
        "/indeks/rate.json".to_string(),
        YanitModu::Tam {
            status: 429,
            headers: vec![],
            body: vec![],
        },
    );
    rotalar.insert(
        "/indeks/srv500.json".to_string(),
        YanitModu::Tam {
            status: 500,
            headers: vec![],
            body: vec![],
        },
    );
    rotalar.insert("/indeks/yarim.json".to_string(), YanitModu::YarimKes);
    rotalar.insert("/indeks/yavas.json".to_string(), YanitModu::ZamanAsimi);

    let rt = tokio::runtime::Runtime::new().unwrap();
    let (port, bad_port) = rt.block_on(async {
        let r_arc = Arc::new(rotalar);
        let p1 = yerel_tls_sunucu_baslat(certs, key, r_arc.clone()).await;
        let p2 = yerel_tls_sunucu_baslat(bad_certs, bad_key, r_arc).await;
        (p1, p2)
    });

    let mut gk = GuvenKoku::yeni("merkezi");
    gk.anahtar_ekle("test-k1", pk, false);
    let cache = tmp.join("cache");
    let replay = tmp.join("replay");

    // 1. HTTP URL reddedilmeli
    let cfg_http = DepoYapilandirma::yeni(
        format!("http://127.0.0.1:{port}"),
        gk.clone(),
        cache.clone(),
        replay.clone(),
    );
    assert_eq!(DepoIstemcisi::yeni(cfg_http).err().unwrap().kod, "K0466");

    // 2. Güvenilmeyen sertifika (ozel_test_ca_pem olmadan) reddedilmeli
    let cfg_untrusted = DepoYapilandirma::yeni(
        format!("https://127.0.0.1:{port}"),
        gk.clone(),
        cache.clone(),
        replay.clone(),
    );
    let cli_untrusted = DepoIstemcisi::yeni(cfg_untrusted).unwrap();
    assert_eq!(
        rt.block_on(cli_untrusted.indeks_getir_ve_dogrula("mat", 1500))
            .unwrap_err()
            .kod,
        "K0467"
    );

    // 3. Hostname uyuşmazlığı (yanlis.example sertifikasına 127.0.0.1 ile bağlanma)
    let mut cfg_bad_host = DepoYapilandirma::yeni(
        format!("https://127.0.0.1:{bad_port}"),
        gk.clone(),
        cache.clone(),
        replay.clone(),
    );
    cfg_bad_host.ozel_test_ca_pem = Some(bad_host_pem);
    let cli_bad_host = DepoIstemcisi::yeni(cfg_bad_host).unwrap();
    assert_eq!(
        rt.block_on(cli_bad_host.indeks_getir_ve_dogrula("mat", 1500))
            .unwrap_err()
            .kod,
        "K0467"
    );

    // 4. Geçerli TLS istemcisi ile indeks -> 9C çözümleyici -> indirme -> 9D önbellek kurulumu
    let mut cfg_ok = DepoYapilandirma::yeni(
        format!("https://127.0.0.1:{port}"),
        gk,
        cache.clone(),
        replay,
    );
    cfg_ok.ozel_test_ca_pem = Some(ca_pem);
    cfg_ok.istek_zaman_asimi_sn = 1;
    let cli = DepoIstemcisi::yeni(cfg_ok).unwrap();

    // 404 / 302 / 429 / 500 / yarım / zaman aşımı kontrolleri
    let r_yok = rt
        .block_on(cli.indeks_getir_ve_dogrula("yok", 1500))
        .unwrap_err();
    assert_eq!(r_yok.kod, "K0468", "{}", r_yok.mesaj);
    assert_eq!(
        rt.block_on(cli.indeks_getir_ve_dogrula("redirect", 1500))
            .unwrap_err()
            .kod,
        "K0466"
    );
    assert_eq!(
        rt.block_on(cli.indeks_getir_ve_dogrula("rate", 1500))
            .unwrap_err()
            .kod,
        "K0468"
    );
    assert_eq!(
        rt.block_on(cli.indeks_getir_ve_dogrula("srv500", 1500))
            .unwrap_err()
            .kod,
        "K0468"
    );
    assert_eq!(
        rt.block_on(cli.indeks_getir_ve_dogrula("yarim", 1500))
            .unwrap_err()
            .kod,
        "K0467"
    );
    assert_eq!(
        rt.block_on(cli.indeks_getir_ve_dogrula("yavas", 1500))
            .unwrap_err()
            .kod,
        "K0467"
    );

    // Geçerli indeks indir, 9C PaketKatalogu ile çöz ve paketi indirip kur
    let imzali_mat = rt
        .block_on(cli.indeks_getir_ve_dogrula("mat", 1500))
        .unwrap();
    let mut katalog = ImzaliDepoKatalogu::default();
    katalog.imzali_indeks_ekle(&imzali_mat, "merkezi").unwrap();

    let app_man = Manifest::parse_and_validate(
        "[paket]\nad = \"uyg\"\nsurum = \"0.1.0\"\ngiris = \"src/ana.ak\"\n[bagimliliklar]\nmat = \"^1.0.0\"\n",
        None,
    )
    .unwrap();
    let lock = bagimliliklari_coz(&app_man, "0.9.0", &katalog, CozumSinirlari::default()).unwrap();
    assert_eq!(lock.paketler.len(), 1);
    assert_eq!(lock.paketler[0].surum.to_string(), "1.2.0");

    use crate::cozucu::PaketKatalogu;
    let secilen = katalog.adaylari_getir("org.kadir.mat").unwrap().remove(0);
    let kurulan = rt.block_on(cli.paketi_indir_ve_kur(&secilen)).unwrap();
    assert!(kurulan.join("src/ana.ak").is_file());
    assert!(onbellek_dogrula(&cache, "org.kadir.mat", &secilen.surum, &tree_sha).is_ok());

    // Var olan önbellek yeniden doğrulama (yeniden indirmeden OK)
    let kurulan2 = rt.block_on(cli.paketi_indir_ve_kur(&secilen)).unwrap();
    assert_eq!(kurulan, kurulan2);

    // İmzalı indeks ile arşiv içi kadir.toml uyuşmazlığı reddedilmeli (K0470)
    let imzali_sahte = rt
        .block_on(cli.indeks_getir_ve_dogrula("sahte", 1500))
        .unwrap();
    katalog
        .imzali_indeks_ekle(&imzali_sahte, "merkezi")
        .unwrap();
    let sahte_kayit = katalog.adaylari_getir("org.kadir.sahte").unwrap().remove(0);
    assert_eq!(
        rt.block_on(cli.paketi_indir_ve_kur(&sahte_kayit))
            .unwrap_err()
            .kod,
        "K0470"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}
