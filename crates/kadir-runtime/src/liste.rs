//! RC + COW değer semantikli KADİR Listesi.
//!
//! Her liste `KadirBaslik { rc, tur: TUR_LISTE }` ile başlar.
//! Değiştiren her işlem (`ekle`, `çıkar`, `ayarla`, `sırala`, `boşalt`) önce `rc > 1` ise
//! listeyi kopyalar (Copy-on-Write) ve `*slot` işaretçisini günceller.

use crate::abi::{
    ELEM_HEAP, ELEM_MANTIK, ELEM_ONDALIK, ELEM_TAM, KOD_ELEMAN_YOK, KOD_SIRA_YOK, KadirBaslik,
    KadirMetin, TUR_LISTE,
};
use crate::{
    kadir_hata, kadir_nesne_esit, kadir_nesne_release, kadir_nesne_retain, metin_slice,
    sayac_artir, sayac_azalt, yaz_baytlar,
};
use std::cmp::Ordering;
use std::ffi::c_void;

#[repr(C)]
pub struct KadirListe {
    pub baslik: KadirBaslik,
    pub elem_kind: u8,
    pub elem_print: u8,
    pub items: Vec<u64>,
}

fn cow_unique(slot: *mut *mut KadirListe) -> &'static mut KadirListe {
    // SAFETY: derleyici yalnızca geçerli, null olmayan bir yerel yuva adresi geçirir.
    let p = unsafe { *slot };
    // SAFETY: `p` geçerli bir `KadirListe` gösterir.
    let l = unsafe { &mut *p };
    if l.baslik.rc > 1 {
        l.baslik.rc -= 1;
        let cloned_items = l.items.clone();
        if l.elem_kind == ELEM_HEAP {
            for &it in &cloned_items {
                // SAFETY: `ELEM_HEAP` elemanları geçerli heap nesnesi işaretçileridir.
                unsafe { kadir_nesne_retain(it as *mut c_void) };
            }
        }
        let yeni = Box::new(KadirListe {
            baslik: KadirBaslik {
                rc: 1,
                tur: TUR_LISTE,
            },
            elem_kind: l.elem_kind,
            elem_print: l.elem_print,
            items: cloned_items,
        });
        sayac_artir();
        let raw = Box::into_raw(yeni);
        // SAFETY: `slot` yazılabilir geçerli yuva adresidir.
        unsafe { *slot = raw };
        // SAFETY: yeni tahsis edilen kutu geçerlidir.
        unsafe { &mut *raw }
    } else {
        l
    }
}

/// Türkçe alfabe sırası (a b c ç d e f g ğ h ı i j k l m n o ö p r s ş t u ü v y z).
pub fn turkce_metin_karsilastir(a: &str, b: &str) -> Ordering {
    fn key(c: char) -> (u8, u32, char) {
        let lower = match c {
            'I' => 'ı',
            'İ' => 'i',
            _ => c.to_lowercase().next().unwrap_or(c),
        };
        let rank = match lower {
            'a' => 1,
            'b' => 2,
            'c' => 3,
            'ç' => 4,
            'd' => 5,
            'e' => 6,
            'f' => 7,
            'g' => 8,
            'ğ' => 9,
            'h' => 10,
            'ı' => 11,
            'i' => 12,
            'j' => 13,
            'k' => 14,
            'l' => 15,
            'm' => 16,
            'n' => 17,
            'o' => 18,
            'ö' => 19,
            'p' => 20,
            'r' => 21,
            's' => 22,
            'ş' => 23,
            't' => 24,
            'u' => 25,
            'ü' => 26,
            'v' => 27,
            'y' => 28,
            'z' => 29,
            _ => 100,
        };
        if rank < 100 {
            (0, rank as u32, c)
        } else {
            (1, lower as u32, c)
        }
    }
    let mut ia = a.chars();
    let mut ib = b.chars();
    loop {
        match (ia.next(), ib.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ca), Some(cb)) => {
                let (ka, kb) = (key(ca), key(cb));
                let ord = (ka.0, ka.1).cmp(&(kb.0, kb.1));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_liste_yeni(elem_kind: u8) -> *mut KadirListe {
    sayac_artir();
    Box::into_raw(Box::new(KadirListe {
        baslik: KadirBaslik {
            rc: 1,
            tur: TUR_LISTE,
        },
        elem_kind,
        elem_print: elem_kind,
        items: Vec::new(),
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_liste_yeni_bicimli(elem_kind: u8, elem_print: u8) -> *mut KadirListe {
    sayac_artir();
    Box::into_raw(Box::new(KadirListe {
        baslik: KadirBaslik {
            rc: 1,
            tur: TUR_LISTE,
        },
        elem_kind,
        elem_print,
        items: Vec::new(),
    }))
}

/// # Safety
/// `p` null veya geçerli `KadirListe` olmalı.
pub unsafe fn liste_release_ic(p: *mut KadirListe) {
    if p.is_null() {
        return;
    }
    // SAFETY: `p` geçerli bir `KadirListe` gösterir.
    let l = unsafe { &mut *p };
    if l.baslik.rc > 1 {
        l.baslik.rc -= 1;
        return;
    }
    // SAFETY: `rc == 1` olduğu için tek sahip biziz; kutuyu geri alıp serbest bırakıyoruz.
    let boxed = unsafe { Box::from_raw(p) };
    if boxed.elem_kind == ELEM_HEAP {
        for it in boxed.items {
            // SAFETY: her eleman geçerli bir heap nesnesidir.
            unsafe { kadir_nesne_release(it as *mut c_void) };
        }
    }
    sayac_azalt();
}

/// # Safety
/// `p` null veya geçerli `KadirListe` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_liste_uzunluk(p: *const KadirListe) -> i64 {
    if p.is_null() {
        return 0;
    }
    // SAFETY: `p` geçerli bir `KadirListe` gösterir.
    unsafe { (*p).items.len() as i64 }
}

/// # Safety
/// `slot` geçerli bir `*mut KadirListe` yuvası olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_liste_ekle(slot: *mut *mut KadirListe, val: u64) {
    let l = cow_unique(slot);
    if l.elem_kind == ELEM_HEAP {
        // SAFETY: `val` geçerli bir heap nesnesi işaretçisidir.
        unsafe { kadir_nesne_retain(val as *mut c_void) };
    }
    l.items.push(val);
}

/// 1 tabanlı indeksle eleman okur (`elem_kind == ELEM_HEAP` ise `retain` eder).
/// # Safety
/// `p` geçerli bir `KadirListe` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_liste_al(p: *const KadirListe, idx1: i64, satir: u32) -> u64 {
    // SAFETY: `p` geçerli bir `KadirListe` gösterir.
    let l = unsafe { &*p };
    if idx1 < 1 || (idx1 as usize) > l.items.len() {
        kadir_hata(KOD_SIRA_YOK, satir);
        return 0;
    }
    let val = l.items[(idx1 - 1) as usize];
    if l.elem_kind == ELEM_HEAP {
        // SAFETY: `val` geçerli bir heap nesnesidir.
        unsafe { kadir_nesne_retain(val as *mut c_void) };
    }
    val
}

/// 1 tabanlı indeksle eleman değiştirir (COW).
/// # Safety
/// `slot` geçerli bir `*mut KadirListe` yuvası olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_liste_ayarla(
    slot: *mut *mut KadirListe,
    idx1: i64,
    val: u64,
    satir: u32,
) {
    // SAFETY: `slot` geçerli yuva adresidir.
    let len = unsafe { (*(*slot)).items.len() };
    if idx1 < 1 || (idx1 as usize) > len {
        kadir_hata(KOD_SIRA_YOK, satir);
        return;
    }
    let l = cow_unique(slot);
    let idx = (idx1 - 1) as usize;
    if l.elem_kind == ELEM_HEAP {
        // SAFETY: `val` ve `l.items[idx]` geçerli heap nesneleridir.
        unsafe {
            kadir_nesne_retain(val as *mut c_void);
            kadir_nesne_release(l.items[idx] as *mut c_void);
        }
    }
    l.items[idx] = val;
}

/// 1 tabanlı indeksle eleman çıkarır (COW).
/// # Safety
/// `slot` geçerli bir `*mut KadirListe` yuvası olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_liste_cikar_sira(slot: *mut *mut KadirListe, idx1: i64, satir: u32) {
    // SAFETY: `slot` geçerli yuva adresidir.
    let len = unsafe { (*(*slot)).items.len() };
    if idx1 < 1 || (idx1 as usize) > len {
        kadir_hata(KOD_SIRA_YOK, satir);
        return;
    }
    let l = cow_unique(slot);
    let removed = l.items.remove((idx1 - 1) as usize);
    if l.elem_kind == ELEM_HEAP {
        // SAFETY: `removed` geçerli heap nesnesidir.
        unsafe { kadir_nesne_release(removed as *mut c_void) };
    }
}

pub(crate) fn esit_eleman_dis(kind: u8, a: u64, b: u64) -> bool {
    esit_eleman(kind, a, b)
}

fn esit_eleman(kind: u8, a: u64, b: u64) -> bool {
    match kind {
        ELEM_TAM => (a as i64) == (b as i64),
        ELEM_ONDALIK => f64::from_bits(a) == f64::from_bits(b),
        ELEM_MANTIK => (a != 0) == (b != 0),
        ELEM_HEAP => {
            // SAFETY: `a` ve `b` geçerli heap nesneleridir.
            unsafe { kadir_nesne_esit(a as *const c_void, b as *const c_void) != 0 }
        }
        _ => false,
    }
}

/// İlk eşleşen değeri çıkarır (COW); bulunamazsa `KOD_ELEMAN_YOK`.
/// # Safety
/// `slot` geçerli bir `*mut KadirListe` yuvası olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_liste_cikar_deger(slot: *mut *mut KadirListe, val: u64, satir: u32) {
    // SAFETY: `slot` geçerli yuva adresidir.
    let (kind, pos) = unsafe {
        let l = &*(*slot);
        let p = l
            .items
            .iter()
            .position(|&x| esit_eleman(l.elem_kind, x, val));
        (l.elem_kind, p)
    };
    let Some(idx) = pos else {
        kadir_hata(KOD_ELEMAN_YOK, satir);
        return;
    };
    let l = cow_unique(slot);
    let removed = l.items.remove(idx);
    if kind == ELEM_HEAP {
        // SAFETY: `removed` geçerli heap nesnesidir.
        unsafe { kadir_nesne_release(removed as *mut c_void) };
    }
}

/// # Safety
/// `p` geçerli bir `KadirListe` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_liste_var_mi(p: *const KadirListe, val: u64) -> u8 {
    // SAFETY: `p` geçerli bir `KadirListe` gösterir.
    let l = unsafe { &*p };
    u8::from(l.items.iter().any(|&x| esit_eleman(l.elem_kind, x, val)))
}

/// Listeyi boşaltır (COW).
/// # Safety
/// `slot` geçerli bir `*mut KadirListe` yuvası olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_liste_bosalt(slot: *mut *mut KadirListe) {
    let l = cow_unique(slot);
    if l.elem_kind == ELEM_HEAP {
        for it in l.items.drain(..) {
            // SAFETY: her eleman geçerli heap nesnesidir.
            unsafe { kadir_nesne_release(it as *mut c_void) };
        }
    } else {
        l.items.clear();
    }
}

/// Listeyi yerinde sıralar (COW). `elem_sort`: 0=Tam, 1=Ondalik, 2=Mantik, 3=Metin.
/// # Safety
/// `slot` geçerli bir `*mut KadirListe` yuvası olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_liste_sirala(slot: *mut *mut KadirListe, elem_sort: u8, azalan: u8) {
    let l = cow_unique(slot);
    l.items.sort_by(|&a, &b| {
        let ord = match elem_sort {
            0 => (a as i64).cmp(&(b as i64)),
            1 => f64::from_bits(a).total_cmp(&f64::from_bits(b)),
            2 => (a != 0).cmp(&(b != 0)),
            3 => {
                // SAFETY: `a` ve `b` geçerli `KadirMetin` işaretçileridir.
                let sa = unsafe { metin_slice(a as *const KadirMetin) };
                // SAFETY: `b` geçerli `KadirMetin` işaretçisidir.
                let sb = unsafe { metin_slice(b as *const KadirMetin) };
                turkce_metin_karsilastir(sa, sb)
            }
            _ => Ordering::Equal,
        };
        if azalan != 0 { ord.reverse() } else { ord }
    });
}

/// Listeyi ekrana `[a, b, c]` biçiminde yazar (`elem_print`: 0=Tam, 1=Ondalik, 2=Mantik, 3=Metin, 4=Liste, 5=Sozluk).
/// # Safety
/// `p` geçerli bir `KadirListe` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_yaz_parca_liste(p: *const KadirListe, elem_print: u8) {
    // SAFETY: `p` geçerli `KadirListe` gösterir.
    let l = unsafe { &*p };
    yaz_baytlar(b"[");
    for (i, &it) in l.items.iter().enumerate() {
        if i > 0 {
            yaz_baytlar(b", ");
        }
        crate::sozluk::yaz_eleman(elem_print, it);
    }
    yaz_baytlar(b"]");
}

/// # Safety
/// `p` geçerli bir `KadirListe` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_yaz_liste(p: *const KadirListe, elem_print: u8) {
    // SAFETY: `p` geçerli `KadirListe` gösterir.
    unsafe { kadir_yaz_parca_liste(p, elem_print) };
    yaz_baytlar(b"\n");
}

/// # Safety
/// `a` ve `b` null veya geçerli `KadirListe` olmalı.
pub unsafe fn liste_esit(a: *const KadirListe, b: *const KadirListe) -> bool {
    if a == b {
        return true;
    }
    if a.is_null() || b.is_null() {
        return false;
    }
    // SAFETY: `a` ve `b` geçerli `KadirListe` gösterir.
    let (la, lb) = unsafe { (&*a, &*b) };
    if la.elem_kind != lb.elem_kind || la.items.len() != lb.items.len() {
        return false;
    }
    la.items
        .iter()
        .zip(lb.items.iter())
        .all(|(&x, &y)| esit_eleman(la.elem_kind, x, y))
}
