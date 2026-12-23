//! Aşama 12B: Enum / Cebirsel Veri Türleri (`KadirDurum`) bellek yönetimi (RC + COW).

use crate::abi::{ELEM_HEAP, ELEM_ONDALIK, TUR_DURUM};
use crate::{kadir_nesne_esit, kadir_nesne_release, kadir_nesne_retain, sayac_artir, sayac_azalt};
use std::ffi::c_void;

#[repr(C)]
pub struct KadirDurum {
    pub rc: u32,
    pub tur: u32,
    pub tur_kimligi: u32,
    pub etiket: u16,
    pub alan_sayisi: u16,
    pub tipler: *mut u8,
    pub alanlar: *mut u64,
}

/// # Safety
/// `tipler` dizisi en az `alan_sayisi` bayt uzunluğunda geçerli bir işaretçi olmalı (veya `alan_sayisi == 0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_durum_yeni(
    tur_kimligi: u32,
    etiket: u16,
    alan_sayisi: u16,
    tipler: *const u8,
) -> *mut KadirDurum {
    let n = alan_sayisi as usize;
    let tip_ptr = if n == 0 || tipler.is_null() {
        std::ptr::null_mut()
    } else {
        // SAFETY: çağıran `alan_sayisi` bayt garanti eder.
        let mut tip_box = unsafe { std::slice::from_raw_parts(tipler, n) }
            .to_vec()
            .into_boxed_slice();
        let p = tip_box.as_mut_ptr();
        std::mem::forget(tip_box);
        p
    };

    let alan_ptr = if n == 0 {
        std::ptr::null_mut()
    } else {
        let mut alan_box = vec![0u64; n].into_boxed_slice();
        let p = alan_box.as_mut_ptr();
        std::mem::forget(alan_box);
        p
    };

    sayac_artir();
    Box::into_raw(Box::new(KadirDurum {
        rc: 1,
        tur: TUR_DURUM,
        tur_kimligi,
        etiket,
        alan_sayisi,
        tipler: tip_ptr,
        alanlar: alan_ptr,
    }))
}

/// # Safety
/// `d` geçerli bir `KadirDurum` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_durum_etiket(d: *const KadirDurum) -> i64 {
    if d.is_null() {
        return -1;
    }
    // SAFETY: `d` geçerli.
    unsafe { (*d).etiket as i64 }
}

/// # Safety
/// `d` geçerli bir `KadirDurum` ve `indeks < d.alan_sayisi` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_durum_alan_al(d: *const KadirDurum, indeks: u32) -> u64 {
    if d.is_null() {
        return 0;
    }
    // SAFETY: `d` geçerli.
    let dr = unsafe { &*d };
    let idx = indeks as usize;
    if idx >= dr.alan_sayisi as usize || dr.alanlar.is_null() {
        return 0;
    }
    // SAFETY: `idx < alan_sayisi`.
    unsafe { *dr.alanlar.add(idx) }
}

unsafe fn durum_klonla(dr: &KadirDurum) -> *mut KadirDurum {
    let n = dr.alan_sayisi as usize;
    let yeni_ptr =
        unsafe { kadir_durum_yeni(dr.tur_kimligi, dr.etiket, dr.alan_sayisi, dr.tipler) };
    let yeni = unsafe { &mut *yeni_ptr };
    for i in 0..n {
        let v = unsafe { *dr.alanlar.add(i) };
        unsafe { *yeni.alanlar.add(i) = v };
        if !dr.tipler.is_null() && unsafe { *dr.tipler.add(i) } == ELEM_HEAP && v != 0 {
            unsafe { kadir_nesne_retain(v as *mut c_void) };
        }
    }
    yeni_ptr
}

/// # Safety
/// `d` geçerli bir `KadirDurum` işaretçisi ve `indeks < d.alan_sayisi` olmalı.
/// COW semantiğiyle gerekirse yeni bir kopya döndürür.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_durum_alan_yaz(
    d: *mut KadirDurum,
    indeks: u32,
    deger: u64,
) -> *mut KadirDurum {
    if d.is_null() {
        return d;
    }
    // SAFETY: `d` geçerli.
    let hedef = unsafe {
        let r = &mut *d;
        if r.rc > 1 {
            r.rc -= 1;
            durum_klonla(r)
        } else {
            d
        }
    };
    let dr = unsafe { &mut *hedef };
    let idx = indeks as usize;
    if idx < dr.alan_sayisi as usize && !dr.alanlar.is_null() && !dr.tipler.is_null() {
        let tip = unsafe { *dr.tipler.add(idx) };
        let eski = unsafe { *dr.alanlar.add(idx) };
        if tip == ELEM_HEAP {
            if deger != 0 {
                unsafe { kadir_nesne_retain(deger as *mut c_void) };
            }
            if eski != 0 {
                unsafe { kadir_nesne_release(eski as *mut c_void) };
            }
        }
        unsafe { *dr.alanlar.add(idx) = deger };
    }
    hedef
}

/// # Safety
/// `d`, `Box::into_raw` ile ayrılmış bir `KadirDurum` olmalı ve artık kullanılmamalı.
pub unsafe fn durum_release_ic(d: *mut KadirDurum) {
    if d.is_null() {
        return;
    }
    // SAFETY: `d` geçerli bir `KadirDurum` işaretçisidir.
    unsafe {
        if (*d).rc > 1 {
            (*d).rc -= 1;
            return;
        }
    }
    // SAFETY: son referans bırakıldı.
    let dr = unsafe { Box::from_raw(d) };
    let n = dr.alan_sayisi as usize;
    if n > 0 && !dr.alanlar.is_null() && !dr.tipler.is_null() {
        for i in 0..n {
            let tip = unsafe { *dr.tipler.add(i) };
            if tip == ELEM_HEAP {
                let v = unsafe { *dr.alanlar.add(i) };
                if v != 0 {
                    unsafe { kadir_nesne_release(v as *mut c_void) };
                }
            }
        }
        unsafe {
            let _ = Box::from_raw(std::ptr::slice_from_raw_parts_mut(dr.alanlar, n));
            let _ = Box::from_raw(std::ptr::slice_from_raw_parts_mut(dr.tipler, n));
        }
    }
    sayac_azalt();
}

/// # Safety
/// `a` ve `b` geçerli `KadirDurum` işaretçileri olmalı.
pub unsafe fn durum_esit(a: *const KadirDurum, b: *const KadirDurum) -> bool {
    if a == b {
        return true;
    }
    if a.is_null() || b.is_null() {
        return false;
    }
    // SAFETY: geçerli işaretçiler.
    let (da, db) = unsafe { (&*a, &*b) };
    if da.tur_kimligi != db.tur_kimligi
        || da.etiket != db.etiket
        || da.alan_sayisi != db.alan_sayisi
    {
        return false;
    }
    let n = da.alan_sayisi as usize;
    if n == 0 {
        return true;
    }
    if da.alanlar.is_null() || db.alanlar.is_null() || da.tipler.is_null() || db.tipler.is_null() {
        return false;
    }
    for i in 0..n {
        let tip = unsafe { *da.tipler.add(i) };
        let va = unsafe { *da.alanlar.add(i) };
        let vb = unsafe { *db.alanlar.add(i) };
        if tip == ELEM_HEAP {
            if unsafe { kadir_nesne_esit(va as *const c_void, vb as *const c_void) } == 0 {
                return false;
            }
        } else if tip == ELEM_ONDALIK {
            if f64::from_bits(va) != f64::from_bits(vb) {
                return false;
            }
        } else if va != vb {
            return false;
        }
    }
    true
}

fn durum_metin_gosterim(d: *const KadirDurum) -> String {
    if d.is_null() {
        return "durum(boş)".to_string();
    }
    // SAFETY: `d` geçerli bir `KadirDurum` işaretçisidir.
    let dr = unsafe { &*d };
    format!("durum#{}(etiket={})", dr.tur_kimligi, dr.etiket)
}

/// # Safety
/// `d` geçerli bir `KadirDurum` işaretçisi olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_yaz_durum(d: *const KadirDurum) {
    println!("{}", durum_metin_gosterim(d));
}

/// # Safety
/// `d` geçerli bir `KadirDurum` işaretçisi olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_yaz_parca_durum(d: *const KadirDurum) {
    print!("{}", durum_metin_gosterim(d));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::ELEM_TAM;
    use crate::metin_yeni_rust;

    #[test]
    fn durum_rc_cow_ve_esitlik_sizinti_yok() {
        let _g = crate::rc_cow_tests::TEST_LOCK.lock().unwrap();
        let tipler = [ELEM_HEAP, ELEM_TAM];
        unsafe {
            let s1 = metin_yeni_rust("Daire");
            let d1 = kadir_durum_yeni(1, 0, 2, tipler.as_ptr());
            let d1 = kadir_durum_alan_yaz(d1, 0, s1 as u64);
            let d1 = kadir_durum_alan_yaz(d1, 1, 42);
            assert_eq!(kadir_durum_etiket(d1), 0);
            assert_eq!(kadir_durum_alan_al(d1, 1), 42);

            // RC > 1 iken COW
            kadir_nesne_retain(d1 as *mut c_void);
            let d2 = kadir_durum_alan_yaz(d1, 1, 99);
            assert_ne!(d1, d2);
            assert_eq!(kadir_durum_alan_al(d1, 1), 42);
            assert_eq!(kadir_durum_alan_al(d2, 1), 99);
            assert!(!durum_esit(d1, d2));

            // Parametresiz durum
            let p1 = kadir_durum_yeni(1, 2, 0, std::ptr::null());
            let p2 = kadir_durum_yeni(1, 2, 0, std::ptr::null());
            assert!(durum_esit(p1, p2));

            kadir_nesne_release(p1 as *mut c_void);
            kadir_nesne_release(p2 as *mut c_void);
            kadir_nesne_release(d2 as *mut c_void);
            kadir_nesne_release(d1 as *mut c_void);
            kadir_nesne_release(s1 as *mut c_void);
        }
        assert_eq!(crate::kadir_canli_nesne_sayisi(), 0);
    }
}
