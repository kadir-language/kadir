//! UTF-8 dosya ve klasör işlemleri.
//! Tüm hatalar Türkçe açıklanır ve `hata_kur_mesaj` ile yakalanabilir hata olarak bildirilir.

use crate::abi::{ELEM_HEAP, KadirMetin};
use crate::liste::{KadirListe, kadir_liste_ekle, kadir_liste_yeni_bicimli};
use crate::{hata_kur_mesaj, kadir_nesne_release, metin_slice, metin_yeni_rust};
use std::ffi::c_void;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::Path;

fn io_hatasi_kur(satir: u32, yol: &str, e: std::io::Error) {
    let aciklama = match e.kind() {
        ErrorKind::NotFound => format!("`{yol}` dosyasını veya klasörünü bulamadım."),
        ErrorKind::PermissionDenied => format!("`{yol}` için erişim iznim yok."),
        ErrorKind::AlreadyExists => format!("`{yol}` zaten var."),
        ErrorKind::DirectoryNotEmpty => format!("`{yol}` klasörü boş olmadığı için silemedim."),
        ErrorKind::InvalidData => format!("`{yol}` geçerli UTF-8 metni değil."),
        ErrorKind::StorageFull => format!("Disk dolu; `{yol}` yazılamadı."),
        _ => format!("`{yol}` işleminde hata: {e}"),
    };
    hata_kur_mesaj(satir, aciklama);
}

/// # Safety
/// `yol` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_dosya_oku(yol: *const KadirMetin, satir: u32) -> *mut KadirMetin {
    // SAFETY: `yol` geçerlidir.
    let path_s = unsafe { metin_slice(yol) };
    match crate::async_rt::blocking_io(|| fs::read(path_s)) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(s) => metin_yeni_rust(&s),
            Err(_) => {
                hata_kur_mesaj(
                    satir,
                    format!("`{path_s}` dosyası geçerli UTF-8 metni değil."),
                );
                std::ptr::null_mut()
            }
        },
        Err(e) => {
            io_hatasi_kur(satir, path_s, e);
            std::ptr::null_mut()
        }
    }
}

/// Güvenli atomik yazma: aynı klasörde geçici dosyaya yazar ve yeniden adlandırır.
/// # Safety
/// `icerik` ve `yol` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_dosya_yaz(
    icerik: *const KadirMetin,
    yol: *const KadirMetin,
    satir: u32,
) {
    // SAFETY: `icerik` ve `yol` geçerlidir.
    let data = unsafe { metin_slice(icerik) };
    let path_s = unsafe { metin_slice(yol) };
    let target = Path::new(path_s);
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let fname = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("dosya");
    let tmp_path = parent.join(format!(".{fname}.kadir_tmp_{}", std::process::id()));

    let res = (|| -> std::io::Result<()> {
        let mut f = fs::File::create(&tmp_path)?;
        f.write_all(data.as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp_path, target)?;
        Ok(())
    })();

    if let Err(e) = res {
        let _ = fs::remove_file(&tmp_path);
        io_hatasi_kur(satir, path_s, e);
    }
}

/// # Safety
/// `icerik` ve `yol` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_dosya_ekle(
    icerik: *const KadirMetin,
    yol: *const KadirMetin,
    satir: u32,
) {
    // SAFETY: `icerik` ve `yol` geçerlidir.
    let data = unsafe { metin_slice(icerik) };
    let path_s = unsafe { metin_slice(yol) };
    match fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path_s)
    {
        Ok(mut f) => {
            if let Err(e) = f.write_all(data.as_bytes()) {
                io_hatasi_kur(satir, path_s, e);
            }
        }
        Err(e) => io_hatasi_kur(satir, path_s, e),
    }
}

/// # Safety
/// `yol` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_dosya_sil(yol: *const KadirMetin, satir: u32) {
    // SAFETY: `yol` geçerlidir.
    let path_s = unsafe { metin_slice(yol) };
    if let Err(e) = fs::remove_file(path_s) {
        io_hatasi_kur(satir, path_s, e);
    }
}

/// # Safety
/// `kaynak` ve `hedef` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_dosya_kopyala(
    kaynak: *const KadirMetin,
    hedef: *const KadirMetin,
    satir: u32,
) {
    // SAFETY: `kaynak` ve `hedef` geçerlidir.
    let src = unsafe { metin_slice(kaynak) };
    let dst = unsafe { metin_slice(hedef) };
    if let Err(e) = fs::copy(src, dst) {
        io_hatasi_kur(satir, src, e);
    }
}

/// # Safety
/// `eski` ve `yeni` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_dosya_adlandir(
    eski: *const KadirMetin,
    yeni: *const KadirMetin,
    satir: u32,
) {
    // SAFETY: `eski` ve `yeni` geçerlidir.
    let src = unsafe { metin_slice(eski) };
    let dst = unsafe { metin_slice(yeni) };
    if let Err(e) = fs::rename(src, dst) {
        io_hatasi_kur(satir, src, e);
    }
}

/// # Safety
/// `yol` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_klasor_olustur(yol: *const KadirMetin, satir: u32) {
    // SAFETY: `yol` geçerlidir.
    let path_s = unsafe { metin_slice(yol) };
    if let Err(e) = fs::create_dir_all(path_s) {
        io_hatasi_kur(satir, path_s, e);
    }
}

/// # Safety
/// `yol` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_klasor_sil(yol: *const KadirMetin, satir: u32) {
    // SAFETY: `yol` geçerlidir.
    let path_s = unsafe { metin_slice(yol) };
    if let Err(e) = fs::remove_dir(path_s) {
        io_hatasi_kur(satir, path_s, e);
    }
}

/// # Safety
/// `yol` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_klasor_listele(
    yol: *const KadirMetin,
    satir: u32,
) -> *mut KadirListe {
    // SAFETY: `yol` geçerlidir.
    let path_s = unsafe { metin_slice(yol) };
    let Ok(rd) = fs::read_dir(path_s) else {
        if let Err(e) = fs::read_dir(path_s) {
            io_hatasi_kur(satir, path_s, e);
        }
        return std::ptr::null_mut();
    };
    let mut adlar: Vec<String> = Vec::new();
    for entry in rd {
        match entry {
            Ok(en) => {
                if let Some(s) = en.file_name().to_str() {
                    adlar.push(s.to_string());
                }
            }
            Err(e) => {
                io_hatasi_kur(satir, path_s, e);
                return std::ptr::null_mut();
            }
        }
    }
    adlar.sort();
    let mut liste = kadir_liste_yeni_bicimli(ELEM_HEAP, 3);
    for ad in adlar {
        let m = metin_yeni_rust(&ad);
        // SAFETY: `liste` ve `m` geçerlidir.
        unsafe {
            kadir_liste_ekle(&mut liste, m as u64);
            kadir_nesne_release(m as *mut c_void);
        }
    }
    liste
}
