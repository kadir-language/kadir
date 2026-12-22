//! Aşama 9D — Katman 2: Katı POSIX USTAR `.tar.gz` Güvenli Arşiv Açıcı.
//!
//! * Yalnızca `.tar.gz` (tek GZIP üyesi, artçı veri yok) ve POSIX USTAR kabul edilir.
//! * GNU/PAX uzantıları, Symlink, HardLink, FIFO, aygıt dosyaları ve özel girişler reddedilir.
//! * Gerçek okunan/yazılan baytlar akış sırasında sayılır (GZIP bombası koruması).
//! * Tüm yollar normalize edilir; `../`, mutlak yol, `\`, NUL, Windows yasaklı adlar ve
//!   büyük/küçük harf çakışmaları reddedilir.

use crate::kilit::validate_sha256_hex;
use crate::manifest::{ManifestHata, Sha256};
use flate2::bufread::GzDecoder;
use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

pub const MAX_SIKISTIRILMIS_BAYT: u64 = 32 * 1024 * 1024; // 32 MB
pub const MAX_ACILMIS_BAYT: u64 = 128 * 1024 * 1024; // 128 MB
pub const MAX_TEK_DOSYA_BAYT: u64 = 16 * 1024 * 1024; // 16 MB
pub const MAX_GIRIS_SAYISI: usize = 5_000;
pub const MAX_YOL_BAYT: usize = 256;
pub const MAX_DIZIN_DERINLIK: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TarGirisTuru {
    Dosya,
    Dizin,
}

fn windows_yasakli_ad_mi(bilesen: &str) -> bool {
    let govde = bilesen.split('.').next().unwrap_or(bilesen);
    let upper = govde.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

pub fn arsiv_yolunu_dogrula(ham: &str, tur: TarGirisTuru) -> Result<String, ManifestHata> {
    if ham.contains('\0') {
        return Err(ManifestHata::yeni(
            "K0444",
            None,
            "Güvenlik hatası: Arşiv yolunda NUL baytı bulundu.",
        ));
    }
    if ham.contains('\\') {
        return Err(ManifestHata::yeni(
            "K0444",
            None,
            format!("Güvenlik hatası: Arşiv yolunda ters eğik çizgi (`\\`) yasaktır (`{ham}`)."),
        ));
    }
    if ham.starts_with('/') || ham.starts_with("//") {
        return Err(ManifestHata::yeni(
            "K0444",
            None,
            format!("Güvenlik hatası: Arşivde mutlak yol yasaktır (`{ham}`)."),
        ));
    }
    if ham.len() >= 2 && ham.as_bytes()[0].is_ascii_alphabetic() && ham.as_bytes()[1] == b':' {
        return Err(ManifestHata::yeni(
            "K0444",
            None,
            format!("Güvenlik hatası: Arşivde Windows sürücü yolu yasaktır (`{ham}`)."),
        ));
    }

    let trimmed = if tur == TarGirisTuru::Dizin {
        ham.strip_suffix('/').unwrap_or(ham)
    } else {
        if ham.ends_with('/') {
            return Err(ManifestHata::yeni(
                "K0444",
                None,
                format!("Normal dosya yolu `/` ile bitemez (`{ham}`)."),
            ));
        }
        ham
    };
    if trimmed.is_empty() || trimmed == "." {
        return Err(ManifestHata::yeni(
            "K0444",
            None,
            format!("Geçersiz boş veya `.` arşiv yolu (`{ham}`)."),
        ));
    }

    let nfc_yol: String = trimmed.nfc().collect();
    if nfc_yol.len() > MAX_YOL_BAYT {
        return Err(ManifestHata::yeni(
            "K0446",
            None,
            format!("Arşiv yolu uzunluğu sınırı ({MAX_YOL_BAYT} bayt) aşıldı (`{nfc_yol}`)."),
        ));
    }

    let segs: Vec<&str> = nfc_yol.split('/').collect();
    if segs.len() > MAX_DIZIN_DERINLIK {
        return Err(ManifestHata::yeni(
            "K0446",
            None,
            format!("Dizin derinliği sınırı ({MAX_DIZIN_DERINLIK}) aşıldı (`{nfc_yol}`)."),
        ));
    }
    for seg in &segs {
        if seg.is_empty() || *seg == "." || *seg == ".." {
            return Err(ManifestHata::yeni(
                "K0444",
                None,
                format!("Güvenlik hatası: Geçersiz yol bileşeni (`{ham}`)."),
            ));
        }
        if windows_yasakli_ad_mi(seg) || seg.ends_with('.') || seg.ends_with(' ') {
            return Err(ManifestHata::yeni(
                "K0444",
                None,
                format!(
                    "Platformlar arası uyumluluk hatası: Geçersiz veya yasaklı dosya adı `{seg}` (`{ham}`)."
                ),
            ));
        }
    }
    Ok(nfc_yol)
}

pub fn dosya_sha256_ve_boyut_dogrula(
    arsiv_yolu: &Path,
    beklenen_sha256: &str,
) -> Result<(), ManifestHata> {
    let beklenen = validate_sha256_hex(beklenen_sha256, "arsiv_sha256", None)?;
    let meta = std::fs::metadata(arsiv_yolu).map_err(|e| {
        ManifestHata::yeni(
            "K0440",
            None,
            format!("Arşiv dosyası açılamadı (`{}`): {e}", arsiv_yolu.display()),
        )
    })?;
    if !meta.is_file() {
        return Err(ManifestHata::yeni(
            "K0440",
            None,
            format!(
                "`{}` geçerli bir arşiv dosyası değil.",
                arsiv_yolu.display()
            ),
        ));
    }
    if meta.len() > MAX_SIKISTIRILMIS_BAYT {
        return Err(ManifestHata::yeni(
            "K0446",
            None,
            format!(
                "Sıkıştırılmış arşiv boyutu sınırı ({MAX_SIKISTIRILMIS_BAYT} bayt) aşıldı ({} bayt).",
                meta.len()
            ),
        ));
    }
    let mut f = File::open(arsiv_yolu).map_err(|e| {
        ManifestHata::yeni(
            "K0440",
            None,
            format!("Arşiv dosyası okunamadı (`{}`): {e}", arsiv_yolu.display()),
        )
    })?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 16 * 1024];
    let mut total = 0u64;
    loop {
        let n = f
            .read(&mut buf)
            .map_err(|e| ManifestHata::yeni("K0440", None, format!("Arşiv okuma hatası: {e}")))?;
        if n == 0 {
            break;
        }
        total = total
            .checked_add(n as u64)
            .ok_or_else(|| ManifestHata::yeni("K0446", None, "Arşiv boyutu taşması."))?;
        if total > MAX_SIKISTIRILMIS_BAYT {
            return Err(ManifestHata::yeni(
                "K0446",
                None,
                format!(
                    "Sıkıştırılmış arşiv boyutu sınırı ({MAX_SIKISTIRILMIS_BAYT} bayt) aşıldı."
                ),
            ));
        }
        hasher.update(&buf[..n]);
    }
    let gercek = hasher.finalize_hex();
    if gercek != beklenen {
        return Err(ManifestHata::yeni(
            "K0441",
            None,
            format!(
                "Arşiv SHA-256 doğrulaması başarısız (beklenen `{beklenen}`, gerçek `{gercek}`)."
            ),
        ));
    }
    Ok(())
}

fn c_string_alan(slice: &[u8]) -> Result<&str, ManifestHata> {
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    if slice[end..].iter().any(|&b| b != 0) {
        return Err(ManifestHata::yeni(
            "K0444",
            None,
            "Güvenlik hatası: Arşiv başlığı yolunda NUL baytı enjeksiyonu tespit edildi.",
        ));
    }
    std::str::from_utf8(&slice[..end]).map_err(|_| {
        ManifestHata::yeni(
            "K0444",
            None,
            "Arşiv başlığında geçersiz UTF-8 yol verisi var.",
        )
    })
}

fn parse_octal_u64(slice: &[u8], alan: &str) -> Result<u64, ManifestHata> {
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    let s = std::str::from_utf8(&slice[..end])
        .map_err(|_| ManifestHata::yeni("K0443", None, format!("Tar `{alan}` alanı geçersiz.")))?
        .trim();
    if s.is_empty() {
        return Ok(0);
    }
    let mut val = 0u64;
    for b in s.bytes() {
        if !(b'0'..=b'7').contains(&b) {
            return Err(ManifestHata::yeni(
                "K0443",
                None,
                format!("Tar `{alan}` alanında geçersiz sekizlik sayı (`{s}`)."),
            ));
        }
        val = val
            .checked_mul(8)
            .and_then(|v| v.checked_add((b - b'0') as u64))
            .ok_or_else(|| {
                ManifestHata::yeni(
                    "K0446",
                    None,
                    format!("Tar `{alan}` alanında sayısal taşma."),
                )
            })?;
    }
    Ok(val)
}

fn dogrula_tar_checksum(hdr: &[u8; 512]) -> Result<(), ManifestHata> {
    let beklenen = parse_octal_u64(&hdr[148..156], "chksum")?;
    let mut sum = 0u64;
    for (idx, &b) in hdr.iter().enumerate() {
        if (148..156).contains(&idx) {
            sum += b' ' as u64;
        } else {
            sum += b as u64;
        }
    }
    if sum != beklenen {
        return Err(ManifestHata::yeni(
            "K0443",
            None,
            format!("Bozuk tar başlığı sağlama toplamı (beklenen {beklenen}, hesaplanan {sum})."),
        ));
    }
    Ok(())
}

fn read_exact_or_eof<R: Read>(r: &mut R, buf: &mut [u8]) -> Result<bool, ManifestHata> {
    let mut read_total = 0;
    while read_total < buf.len() {
        let n = r.read(&mut buf[read_total..]).map_err(|e| {
            ManifestHata::yeni("K0442", None, format!("GZIP/Tar okuma hatası: {e}"))
        })?;
        if n == 0 {
            if read_total == 0 {
                return Ok(false);
            }
            return Err(ManifestHata::yeni(
                "K0442",
                None,
                "Arşiv beklenmedik biçimde yarım kesilmiş.",
            ));
        }
        read_total += n;
    }
    Ok(true)
}

fn guvenli_dizin_olustur(kok: &Path, goreli: &str) -> Result<PathBuf, ManifestHata> {
    let mut cur = kok.to_path_buf();
    for seg in goreli.split('/') {
        cur.push(seg);
        let meta = std::fs::symlink_metadata(&cur);
        match meta {
            Ok(m) => {
                if m.file_type().is_symlink() || !m.file_type().is_dir() {
                    return Err(ManifestHata::yeni(
                        "K0445",
                        None,
                        format!(
                            "Güvenlik hatası: Hedef dizin bileşeni geçerli bir dizin değil (`{goreli}`)."
                        ),
                    ));
                }
            }
            Err(_) => {
                std::fs::create_dir(&cur).map_err(|e| {
                    ManifestHata::yeni(
                        "K0445",
                        None,
                        format!("Dizin oluşturulamadı (`{goreli}`): {e}"),
                    )
                })?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&cur, std::fs::Permissions::from_mode(0o755));
                }
            }
        }
    }
    let c_kok = std::fs::canonicalize(kok)
        .map_err(|e| ManifestHata::yeni("K0445", None, format!("Geçici kök çözümlenemedi: {e}")))?;
    let c_cur = std::fs::canonicalize(&cur).map_err(|e| {
        ManifestHata::yeni("K0445", None, format!("Hedef dizin çözümlenemedi: {e}"))
    })?;
    if !c_cur.starts_with(&c_kok) {
        return Err(ManifestHata::yeni(
            "K0444",
            None,
            "Güvenlik hatası: Hedef dizin geçici açma klasörü dışına taştı.",
        ));
    }
    Ok(cur)
}

/// `.tar.gz` arşivini önce SHA-256 ile doğrular, ardından `hedef_gecici_kok` içine
/// tüm USTAR, yol, tür ve boyut sınırlarını denetleyerek güvenli biçimde açar.
#[allow(dead_code)]
pub fn guvenli_targz_ac(
    arsiv_yolu: &Path,
    beklenen_arsiv_sha256: &str,
    hedef_gecici_kok: &Path,
) -> Result<(), ManifestHata> {
    dosya_sha256_ve_boyut_dogrula(arsiv_yolu, beklenen_arsiv_sha256)?;

    let f = File::open(arsiv_yolu).map_err(|e| {
        ManifestHata::yeni(
            "K0440",
            None,
            format!("Arşiv açılamadı (`{}`): {e}", arsiv_yolu.display()),
        )
    })?;
    let mut gz = GzDecoder::new(BufReader::new(f));

    let mut toplam_acilan = 0u64;
    let mut giris_sayisi = 0usize;
    let mut gorulen_kucuk: HashSet<String> = HashSet::new();
    let mut gorulen_dosyalar: HashSet<String> = HashSet::new();
    let mut gorulen_dizinler: HashSet<String> = HashSet::new();
    let mut zero_blocks = 0usize;
    let mut hdr = [0u8; 512];

    loop {
        let got = read_exact_or_eof(&mut gz, &mut hdr)?;
        if !got {
            if zero_blocks == 0 {
                return Err(ManifestHata::yeni(
                    "K0442",
                    None,
                    "Arşiv sonu eksik veya GZIP akışı kesilmiş.",
                ));
            }
            break;
        }
        if hdr.iter().all(|&b| b == 0) {
            zero_blocks += 1;
            if zero_blocks == 2 {
                // İkinci sıfır bloktan sonra geride kalan olası 0 bloklarını da tüket, ama
                // GZIP üyesi bittikten sonra artçı veri olmadığını doğrula!
                break;
            }
            continue;
        }
        if zero_blocks > 0 {
            return Err(ManifestHata::yeni(
                "K0443",
                None,
                "Tar arşivinde bozuk bitiş bloğu.",
            ));
        }

        // POSIX USTAR sihir kontrolü (`ustar\0` veya `ustar `)
        if &hdr[257..263] != b"ustar\0" && &hdr[257..263] != b"ustar " {
            return Err(ManifestHata::yeni(
                "K0443",
                None,
                "Desteklenmeyen tar biçimi: yalnızca POSIX USTAR kabul edilir.",
            ));
        }
        dogrula_tar_checksum(&hdr)?;

        giris_sayisi += 1;
        if giris_sayisi > MAX_GIRIS_SAYISI {
            return Err(ManifestHata::yeni(
                "K0446",
                None,
                format!("Arşiv giriş sayısı sınırı ({MAX_GIRIS_SAYISI}) aşıldı."),
            ));
        }

        let typeflag = hdr[156];
        let tur = match typeflag {
            b'0' | 0 => TarGirisTuru::Dosya,
            b'5' => TarGirisTuru::Dizin,
            b'1' => {
                return Err(ManifestHata::yeni(
                    "K0445",
                    None,
                    "Güvenlik hatası: Arşivde hard link girişi yasaktır.",
                ));
            }
            b'2' => {
                return Err(ManifestHata::yeni(
                    "K0445",
                    None,
                    "Güvenlik hatası: Arşivde sembolik bağlantı (symlink) yasaktır.",
                ));
            }
            b'3' | b'4' | b'6' => {
                return Err(ManifestHata::yeni(
                    "K0445",
                    None,
                    "Güvenlik hatası: Arşivde aygıt dosyası veya FIFO yasaktır.",
                ));
            }
            b'L' | b'K' | b'x' | b'g' | b'S' | b'D' | b'M' | b'N' | b'V' => {
                return Err(ManifestHata::yeni(
                    "K0443",
                    None,
                    format!(
                        "Desteklenmeyen GNU/PAX tar uzantısı (`{}`).",
                        typeflag as char
                    ),
                ));
            }
            other => {
                return Err(ManifestHata::yeni(
                    "K0445",
                    None,
                    format!("Bilinmeyen veya özel tar giriş türü (`{other}`)."),
                ));
            }
        };

        let name = c_string_alan(&hdr[0..100])?;
        let prefix = c_string_alan(&hdr[345..500])?;
        let raw_path = if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}/{name}")
        };
        let norm_yol = arsiv_yolunu_dogrula(&raw_path, tur)?;
        let lower_key = norm_yol.to_lowercase();
        if !gorulen_kucuk.insert(lower_key) {
            return Err(ManifestHata::yeni(
                "K0444",
                None,
                format!(
                    "Arşivde yinelenen veya büyük/küçük harf çakışmalı yol bulundu (`{norm_yol}`)."
                ),
            ));
        }

        let size = parse_octal_u64(&hdr[124..136], "size")?;
        if tur == TarGirisTuru::Dizin && size != 0 {
            return Err(ManifestHata::yeni(
                "K0443",
                None,
                format!("Dizin girişinin boyutu sıfır olmalıdır (`{norm_yol}`)."),
            ));
        }
        if size > MAX_TEK_DOSYA_BAYT {
            return Err(ManifestHata::yeni(
                "K0446",
                None,
                format!(
                    "Tek dosya boyutu sınırı ({MAX_TEK_DOSYA_BAYT} bayt) aşıldı (`{norm_yol}`)."
                ),
            ));
        }

        // Üst yolların hiçbiri daha önce normal dosya olarak yazılmamış olmalı
        if let Some((parent_rel, _)) = norm_yol.rsplit_once('/') {
            let mut acc = String::new();
            for seg in parent_rel.split('/') {
                if !acc.is_empty() {
                    acc.push('/');
                }
                acc.push_str(seg);
                if gorulen_dosyalar.contains(&acc) {
                    return Err(ManifestHata::yeni(
                        "K0444",
                        None,
                        format!("Dosya ve dizin yol çakışması (`{acc}` hem dosya hem dizin)."),
                    ));
                }
            }
        }

        match tur {
            TarGirisTuru::Dizin => {
                if gorulen_dosyalar.contains(&norm_yol) {
                    return Err(ManifestHata::yeni(
                        "K0444",
                        None,
                        format!("Dosya ve dizin yol çakışması (`{norm_yol}`)."),
                    ));
                }
                gorulen_dizinler.insert(norm_yol.clone());
                let _ = guvenli_dizin_olustur(hedef_gecici_kok, &norm_yol)?;
            }
            TarGirisTuru::Dosya => {
                if gorulen_dizinler.contains(&norm_yol) {
                    return Err(ManifestHata::yeni(
                        "K0444",
                        None,
                        format!("Dosya ve dizin yol çakışması (`{norm_yol}`)."),
                    ));
                }
                gorulen_dosyalar.insert(norm_yol.clone());

                let (ust_dir, dosya_adi) = match norm_yol.rsplit_once('/') {
                    Some((p, f_name)) => (guvenli_dizin_olustur(hedef_gecici_kok, p)?, f_name),
                    None => (hedef_gecici_kok.to_path_buf(), norm_yol.as_str()),
                };
                let dosya_yolu = ust_dir.join(dosya_adi);

                let mut out = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&dosya_yolu)
                    .map_err(|e| {
                        ManifestHata::yeni(
                            "K0445",
                            None,
                            format!("Hedef dosya oluşturulamadı (`{norm_yol}`): {e}"),
                        )
                    })?;

                let mut kalan = size;
                let mut buf = [0u8; 16 * 1024];
                while kalan > 0 {
                    let want = usize::try_from(kalan.min(buf.len() as u64)).unwrap_or(buf.len());
                    let n = gz.read(&mut buf[..want]).map_err(|e| {
                        ManifestHata::yeni("K0442", None, format!("GZIP veri okuma hatası: {e}"))
                    })?;
                    if n == 0 {
                        return Err(ManifestHata::yeni(
                            "K0442",
                            None,
                            format!(
                                "`{norm_yol}` dosyası başlıkta belirtilen boyuttan ({size} bayt) kısa."
                            ),
                        ));
                    }
                    toplam_acilan = toplam_acilan
                        .checked_add(n as u64)
                        .ok_or_else(|| ManifestHata::yeni("K0446", None, "Boyut taşması."))?;
                    if toplam_acilan > MAX_ACILMIS_BAYT {
                        return Err(ManifestHata::yeni(
                            "K0446",
                            None,
                            format!(
                                "Açılmış toplam boyut sınırı ({MAX_ACILMIS_BAYT} bayt) aşıldı."
                            ),
                        ));
                    }
                    out.write_all(&buf[..n]).map_err(|e| {
                        ManifestHata::yeni("K0445", None, format!("Dosya yazma hatası: {e}"))
                    })?;
                    kalan -= n as u64;
                }
                out.flush().map_err(|e| {
                    ManifestHata::yeni("K0445", None, format!("Dosya flush hatası: {e}"))
                })?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(
                        &dosya_yolu,
                        std::fs::Permissions::from_mode(0o644),
                    );
                }

                // Tar 512 bayt blok hizalama dolgusu
                let pad = (512 - (size % 512)) % 512;
                if pad > 0 {
                    let mut pad_buf = [0u8; 512];
                    if !read_exact_or_eof(&mut gz, &mut pad_buf[..pad as usize])? {
                        return Err(ManifestHata::yeni(
                            "K0442",
                            None,
                            "Tar blok dolgusu beklenmedik biçimde kesilmiş.",
                        ));
                    }
                }
            }
        }
    }

    // GZIP akışının kalan sıfır bloklarını ve CRC32/ISIZE sonunu tüket
    let mut drain = [0u8; 512];
    loop {
        let n = gz.read(&mut drain).map_err(|e| {
            ManifestHata::yeni(
                "K0442",
                None,
                format!("GZIP CRC veya sonlandırma doğrulaması başarısız: {e}"),
            )
        })?;
        if n == 0 {
            break;
        }
        if !drain[..n].iter().all(|&b| b == 0) {
            return Err(ManifestHata::yeni(
                "K0443",
                None,
                "Tar bitiş işaretinden sonra beklenmeyen veri bulundu.",
            ));
        }
    }

    // Tek GZIP üyesi kontrolü: GZIP bitişinden sonra alttaki BufReader'da başka veri/üye olmamalı!
    let mut raw_reader = gz.into_inner();
    let rem = raw_reader.fill_buf().map_err(|e| {
        ManifestHata::yeni("K0442", None, format!("Arşiv sonu kontrol hatası: {e}"))
    })?;
    if !rem.is_empty() {
        return Err(ManifestHata::yeni(
            "K0442",
            None,
            "GZIP arşivinde tek üye dışında beklenmeyen ek veri bulundu.",
        ));
    }

    Ok(())
}
