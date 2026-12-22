//! Türkçe duyarlı metin işleme (Unicode grafem kümesi tabanlı).

use crate::abi::{ELEM_HEAP, KadirMetin};
use crate::liste::{KadirListe, kadir_liste_ekle, kadir_liste_yeni_bicimli};
use crate::{hata_kur_mesaj, kadir_nesne_release, metin_slice, metin_yeni_rust};
use std::ffi::c_void;
use unicode_segmentation::UnicodeSegmentation;

pub fn tr_buyuk(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            'i' => out.push('İ'),
            'ı' => out.push('I'),
            _ => {
                for up in ch.to_uppercase() {
                    out.push(up);
                }
            }
        }
    }
    out
}

pub fn tr_kucult(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            'İ' => out.push('i'),
            'I' => {
                if chars.peek() == Some(&'\u{0307}') {
                    chars.next();
                    out.push('i');
                } else {
                    out.push('ı');
                }
            }
            _ => {
                for lo in ch.to_lowercase() {
                    out.push(lo);
                }
            }
        }
    }
    out
}

/// Unicode grafem kümesi (görünen karakter) sayısı.
/// # Safety
/// `m` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_metin_uzunluk(m: *const KadirMetin) -> i64 {
    // SAFETY: `m` geçerlidir.
    let s = unsafe { metin_slice(m) };
    s.graphemes(true).count() as i64
}

/// 1-tabanlı grafem kümesi indeksleme.
/// # Safety
/// `m` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_metin_karakter(
    m: *const KadirMetin,
    idx1: i64,
    satir: u32,
) -> *mut KadirMetin {
    // SAFETY: `m` geçerlidir.
    let s = unsafe { metin_slice(m) };
    let count = s.graphemes(true).count();
    if idx1 < 1 || (idx1 as usize) > count {
        hata_kur_mesaj(
            satir,
            format!("Metinde {idx1}. karakter yok; metin yalnızca {count} karakter uzunluğunda."),
        );
        return std::ptr::null_mut();
    }
    let g = s.graphemes(true).nth((idx1 - 1) as usize).unwrap_or("");
    metin_yeni_rust(g)
}

/// 1-tabanlı kapsayıcı grafem aralığı [bas1..=bit1].
/// # Safety
/// `m` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_metin_parca(
    m: *const KadirMetin,
    bas1: i64,
    bit1: i64,
    satir: u32,
) -> *mut KadirMetin {
    // SAFETY: `m` geçerlidir.
    let s = unsafe { metin_slice(m) };
    let grafemler: Vec<&str> = s.graphemes(true).collect();
    let count = grafemler.len();
    if bas1 < 1 || bit1 < bas1 || (bit1 as usize) > count {
        hata_kur_mesaj(
            satir,
            format!(
                "Metinden {bas1}..{bit1} aralığını alamadım; metin {count} karakter uzunluğunda."
            ),
        );
        return std::ptr::null_mut();
    }
    let parca: String = grafemler[(bas1 - 1) as usize..bit1 as usize].concat();
    metin_yeni_rust(&parca)
}

/// # Safety
/// `m` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_metin_buyut(m: *const KadirMetin) -> *mut KadirMetin {
    // SAFETY: `m` geçerlidir.
    let s = unsafe { metin_slice(m) };
    metin_yeni_rust(&tr_buyuk(s))
}

/// # Safety
/// `m` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_metin_kucult(m: *const KadirMetin) -> *mut KadirMetin {
    // SAFETY: `m` geçerlidir.
    let s = unsafe { metin_slice(m) };
    metin_yeni_rust(&tr_kucult(s))
}

/// # Safety
/// `a` ve `b` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_metin_birlestir(
    a: *const KadirMetin,
    b: *const KadirMetin,
) -> *mut KadirMetin {
    // SAFETY: `a` ve `b` geçerlidir.
    let sa = unsafe { metin_slice(a) };
    let sb = unsafe { metin_slice(b) };
    let mut out = String::with_capacity(sa.len() + sb.len());
    out.push_str(sa);
    out.push_str(sb);
    metin_yeni_rust(&out)
}

/// # Safety
/// `m` ve `aranan` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_metin_iceriyor_mu(
    m: *const KadirMetin,
    aranan: *const KadirMetin,
) -> u8 {
    // SAFETY: `m` ve `aranan` geçerlidir.
    let s = unsafe { metin_slice(m) };
    let a = unsafe { metin_slice(aranan) };
    u8::from(s.contains(a))
}

/// # Safety
/// `m` ve `onek` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_metin_basliyor_mu(
    m: *const KadirMetin,
    onek: *const KadirMetin,
) -> u8 {
    // SAFETY: `m` ve `onek` geçerlidir.
    let s = unsafe { metin_slice(m) };
    let p = unsafe { metin_slice(onek) };
    u8::from(s.starts_with(p))
}

/// # Safety
/// `m` ve `sonek` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_metin_bitiyor_mu(
    m: *const KadirMetin,
    sonek: *const KadirMetin,
) -> u8 {
    // SAFETY: `m` ve `sonek` geçerlidir.
    let s = unsafe { metin_slice(m) };
    let p = unsafe { metin_slice(sonek) };
    u8::from(s.ends_with(p))
}

/// # Safety
/// `m`, `eski` ve `yeni` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_metin_degistir(
    m: *const KadirMetin,
    eski: *const KadirMetin,
    yeni: *const KadirMetin,
) -> *mut KadirMetin {
    // SAFETY: tüm işaretçiler geçerlidir.
    let s = unsafe { metin_slice(m) };
    let e = unsafe { metin_slice(eski) };
    let y = unsafe { metin_slice(yeni) };
    metin_yeni_rust(&s.replace(e, y))
}

/// # Safety
/// `m` ve `ayirac` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_metin_bol(
    m: *const KadirMetin,
    ayirac: *const KadirMetin,
) -> *mut KadirListe {
    // SAFETY: `m` ve `ayirac` geçerlidir.
    let s = unsafe { metin_slice(m) };
    let a = unsafe { metin_slice(ayirac) };
    let mut liste = kadir_liste_yeni_bicimli(ELEM_HEAP, 3);
    if a.is_empty() {
        for g in s.graphemes(true) {
            let p = metin_yeni_rust(g);
            unsafe {
                kadir_liste_ekle(&mut liste, p as u64);
                kadir_nesne_release(p as *mut c_void);
            }
        }
    } else {
        for parca in s.split(a) {
            let p = metin_yeni_rust(parca);
            unsafe {
                kadir_liste_ekle(&mut liste, p as u64);
                kadir_nesne_release(p as *mut c_void);
            }
        }
    }
    liste
}

/// # Safety
/// `m` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_metin_kirp(m: *const KadirMetin) -> *mut KadirMetin {
    // SAFETY: `m` geçerlidir.
    let s = unsafe { metin_slice(m) };
    metin_yeni_rust(s.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turkce_buyuk_kucuk_ve_grafem() {
        let _g = crate::rc_cow_tests::TEST_LOCK.lock().unwrap();
        assert_eq!(tr_buyuk("kadir"), "KADİR");
        assert_eq!(tr_buyuk("ışık"), "IŞIK");
        assert_eq!(tr_kucult("KADİR"), "kadir");
        assert_eq!(tr_kucult("IŞIK"), "ışık");
        // Birleşik karakter `e\u{0301}` tek grafem kümesidir
        let m = metin_yeni_rust("e\u{0301}a");
        unsafe {
            assert_eq!(kadir_metin_uzunluk(m), 2);
            let k1 = kadir_metin_karakter(m, 1, 1);
            assert_eq!(metin_slice(k1), "e\u{0301}");
            kadir_nesne_release(k1 as *mut c_void);
            kadir_nesne_release(m as *mut c_void);
        }
    }
}
