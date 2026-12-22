//! RC + COW değer semantikli ve ekleme-sıralı KADİR Sözlüğü.

use crate::abi::{ELEM_HEAP, KOD_ANAHTAR_YOK, KadirBaslik, KadirMetin, TUR_SOZLUK};
use crate::liste::esit_eleman_dis;
use crate::{
    kadir_hata, kadir_nesne_release, kadir_nesne_retain, metin_slice, ondalik_ekran_metni,
    sayac_artir, sayac_azalt, yaz_baytlar,
};
use std::ffi::c_void;

#[repr(C)]
pub struct KadirSozluk {
    pub baslik: KadirBaslik,
    pub key_kind: u8,
    pub val_kind: u8,
    pub key_print: u8,
    pub val_print: u8,
    pub entries: Vec<(u64, u64)>,
}

fn cow_unique(slot: *mut *mut KadirSozluk) -> &'static mut KadirSozluk {
    // SAFETY: derleyici geçerli bir yuva adresi geçirir.
    let p = unsafe { *slot };
    // SAFETY: `p` geçerli bir `KadirSozluk` gösterir.
    let d = unsafe { &mut *p };
    if d.baslik.rc > 1 {
        d.baslik.rc -= 1;
        let cloned = d.entries.clone();
        for &(k, v) in &cloned {
            if d.key_kind == ELEM_HEAP {
                // SAFETY: geçerli heap nesnesi.
                unsafe { kadir_nesne_retain(k as *mut c_void) };
            }
            if d.val_kind == ELEM_HEAP {
                // SAFETY: geçerli heap nesnesi.
                unsafe { kadir_nesne_retain(v as *mut c_void) };
            }
        }
        let yeni = Box::new(KadirSozluk {
            baslik: KadirBaslik {
                rc: 1,
                tur: TUR_SOZLUK,
            },
            key_kind: d.key_kind,
            val_kind: d.val_kind,
            key_print: d.key_print,
            val_print: d.val_print,
            entries: cloned,
        });
        sayac_artir();
        let raw = Box::into_raw(yeni);
        // SAFETY: `slot` yazılabilir geçerli yuva adresidir.
        unsafe { *slot = raw };
        // SAFETY: yeni kutu geçerlidir.
        unsafe { &mut *raw }
    } else {
        d
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_sozluk_yeni(
    key_kind: u8,
    val_kind: u8,
    key_print: u8,
    val_print: u8,
) -> *mut KadirSozluk {
    sayac_artir();
    Box::into_raw(Box::new(KadirSozluk {
        baslik: KadirBaslik {
            rc: 1,
            tur: TUR_SOZLUK,
        },
        key_kind,
        val_kind,
        key_print,
        val_print,
        entries: Vec::new(),
    }))
}

/// # Safety
/// `p` null veya geçerli `KadirSozluk` olmalı.
pub unsafe fn sozluk_release_ic(p: *mut KadirSozluk) {
    if p.is_null() {
        return;
    }
    // SAFETY: `p` geçerli `KadirSozluk` gösterir.
    let d = unsafe { &mut *p };
    if d.baslik.rc > 1 {
        d.baslik.rc -= 1;
        return;
    }
    // SAFETY: `rc == 1`, tek sahip biziz.
    let boxed = unsafe { Box::from_raw(p) };
    for (k, v) in boxed.entries {
        if boxed.key_kind == ELEM_HEAP {
            // SAFETY: geçerli heap nesnesi.
            unsafe { kadir_nesne_release(k as *mut c_void) };
        }
        if boxed.val_kind == ELEM_HEAP {
            // SAFETY: geçerli heap nesnesi.
            unsafe { kadir_nesne_release(v as *mut c_void) };
        }
    }
    sayac_azalt();
}

/// # Safety
/// `p` null veya geçerli `KadirSozluk` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_sozluk_uzunluk(p: *const KadirSozluk) -> i64 {
    if p.is_null() {
        return 0;
    }
    // SAFETY: `p` geçerli `KadirSozluk` gösterir.
    unsafe { (*p).entries.len() as i64 }
}

/// # Safety
/// `p` geçerli `KadirSozluk` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_sozluk_al(p: *const KadirSozluk, key: u64, satir: u32) -> u64 {
    // SAFETY: `p` geçerli `KadirSozluk` gösterir.
    let d = unsafe { &*p };
    for &(k, v) in &d.entries {
        if esit_eleman_dis(d.key_kind, k, key) {
            if d.val_kind == ELEM_HEAP {
                // SAFETY: `v` geçerli heap nesnesidir.
                unsafe { kadir_nesne_retain(v as *mut c_void) };
            }
            return v;
        }
    }
    kadir_hata(KOD_ANAHTAR_YOK, satir);
    0
}

/// # Safety
/// `slot` geçerli `*mut KadirSozluk` yuvası olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_sozluk_ayarla(slot: *mut *mut KadirSozluk, key: u64, val: u64) {
    let d = cow_unique(slot);
    for &mut (k, ref mut v) in &mut d.entries {
        if esit_eleman_dis(d.key_kind, k, key) {
            if d.val_kind == ELEM_HEAP {
                // SAFETY: eski/yeni değerler geçerli heap nesneleridir.
                unsafe {
                    kadir_nesne_retain(val as *mut c_void);
                    kadir_nesne_release(*v as *mut c_void);
                }
            }
            *v = val;
            return;
        }
    }
    if d.key_kind == ELEM_HEAP {
        // SAFETY: `key` geçerli heap nesnesidir.
        unsafe { kadir_nesne_retain(key as *mut c_void) };
    }
    if d.val_kind == ELEM_HEAP {
        // SAFETY: `val` geçerli heap nesnesidir.
        unsafe { kadir_nesne_retain(val as *mut c_void) };
    }
    d.entries.push((key, val));
}

/// # Safety
/// `p` geçerli `KadirSozluk` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_sozluk_var_mi(p: *const KadirSozluk, key: u64) -> u8 {
    // SAFETY: `p` geçerli `KadirSozluk` gösterir.
    let d = unsafe { &*p };
    u8::from(
        d.entries
            .iter()
            .any(|&(k, _)| esit_eleman_dis(d.key_kind, k, key)),
    )
}

/// # Safety
/// `slot` geçerli `*mut KadirSozluk` yuvası olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_sozluk_cikar(slot: *mut *mut KadirSozluk, key: u64, satir: u32) {
    // SAFETY: `slot` geçerli yuva adresidir.
    let pos = unsafe {
        let d = &*(*slot);
        d.entries
            .iter()
            .position(|&(k, _)| esit_eleman_dis(d.key_kind, k, key))
    };
    let Some(idx) = pos else {
        kadir_hata(KOD_ANAHTAR_YOK, satir);
        return;
    };
    let d = cow_unique(slot);
    let (rk, rv) = d.entries.remove(idx);
    if d.key_kind == ELEM_HEAP {
        // SAFETY: geçerli heap nesnesi.
        unsafe { kadir_nesne_release(rk as *mut c_void) };
    }
    if d.val_kind == ELEM_HEAP {
        // SAFETY: geçerli heap nesnesi.
        unsafe { kadir_nesne_release(rv as *mut c_void) };
    }
}

/// 1 tabanlı indeksle anahtar okur.
/// # Safety
/// `p` geçerli `KadirSozluk` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_sozluk_anahtar_al(
    p: *const KadirSozluk,
    idx1: i64,
    satir: u32,
) -> u64 {
    // SAFETY: `p` geçerli `KadirSozluk` gösterir.
    let d = unsafe { &*p };
    if idx1 < 1 || (idx1 as usize) > d.entries.len() {
        kadir_hata(KOD_ANAHTAR_YOK, satir);
        return 0;
    }
    let k = d.entries[(idx1 - 1) as usize].0;
    if d.key_kind == ELEM_HEAP {
        // SAFETY: geçerli heap nesnesi.
        unsafe { kadir_nesne_retain(k as *mut c_void) };
    }
    k
}

/// 1 tabanlı indeksle değer okur.
/// # Safety
/// `p` geçerli `KadirSozluk` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_sozluk_deger_al(
    p: *const KadirSozluk,
    idx1: i64,
    satir: u32,
) -> u64 {
    // SAFETY: `p` geçerli `KadirSozluk` gösterir.
    let d = unsafe { &*p };
    if idx1 < 1 || (idx1 as usize) > d.entries.len() {
        kadir_hata(KOD_ANAHTAR_YOK, satir);
        return 0;
    }
    let v = d.entries[(idx1 - 1) as usize].1;
    if d.val_kind == ELEM_HEAP {
        // SAFETY: geçerli heap nesnesi.
        unsafe { kadir_nesne_retain(v as *mut c_void) };
    }
    v
}

pub(crate) fn yaz_eleman(print_kind: u8, val: u64) {
    match print_kind {
        0 => yaz_baytlar(format!("{}", val as i64).as_bytes()),
        1 => yaz_baytlar(ondalik_ekran_metni(f64::from_bits(val)).as_bytes()),
        2 => yaz_baytlar(if val != 0 {
            b"do\xc4\x9fru"
        } else {
            b"yanl\xc4\xb1\xc5\x9f"
        }),
        3 => {
            yaz_baytlar(b"\"");
            // SAFETY: `val` geçerli `KadirMetin` işaretçisidir.
            let s = unsafe { metin_slice(val as *const KadirMetin) };
            yaz_baytlar(s.as_bytes());
            yaz_baytlar(b"\"");
        }
        4 => {
            // SAFETY: `val` geçerli `KadirListe` işaretçisidir.
            let l = unsafe { &*(val as *const crate::liste::KadirListe) };
            unsafe { crate::liste::kadir_yaz_parca_liste(l, l.elem_print) };
        }
        5 => {
            // SAFETY: `val` geçerli `KadirSozluk` işaretçisidir.
            unsafe { kadir_yaz_parca_sozluk(val as *const KadirSozluk) };
        }
        _ => yaz_baytlar(b"<nesne>"),
    }
}

/// # Safety
/// `p` geçerli `KadirSozluk` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_yaz_parca_sozluk(p: *const KadirSozluk) {
    // SAFETY: `p` geçerli `KadirSozluk` gösterir.
    let d = unsafe { &*p };
    yaz_baytlar(b"{");
    for (i, &(k, v)) in d.entries.iter().enumerate() {
        if i > 0 {
            yaz_baytlar(b", ");
        }
        yaz_eleman(d.key_print, k);
        yaz_baytlar(b": ");
        yaz_eleman(d.val_print, v);
    }
    yaz_baytlar(b"}");
}

/// # Safety
/// `p` geçerli `KadirSozluk` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_yaz_sozluk(p: *const KadirSozluk) {
    // SAFETY: `p` geçerli `KadirSozluk` gösterir.
    unsafe { kadir_yaz_parca_sozluk(p) };
    yaz_baytlar(b"\n");
}

/// # Safety
/// `a` ve `b` null veya geçerli `KadirSozluk` olmalı.
pub unsafe fn sozluk_esit(a: *const KadirSozluk, b: *const KadirSozluk) -> bool {
    if a == b {
        return true;
    }
    if a.is_null() || b.is_null() {
        return false;
    }
    // SAFETY: `a` ve `b` geçerli `KadirSozluk` gösterir.
    let (da, db) = unsafe { (&*a, &*b) };
    if da.key_kind != db.key_kind
        || da.val_kind != db.val_kind
        || da.entries.len() != db.entries.len()
    {
        return false;
    }
    da.entries.iter().all(|&(ka, va)| {
        db.entries.iter().any(|&(kb, vb)| {
            esit_eleman_dis(da.key_kind, ka, kb) && esit_eleman_dis(da.val_kind, va, vb)
        })
    })
}
