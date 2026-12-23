//! Aşama 8D: Kullanıcı tanımlı kayıt (`KadirKayit`) bellek yönetimi (RC + COW) ve yapısal eşitlik.

use crate::abi::{ELEM_HEAP, ELEM_ONDALIK, TUR_KAYIT};
use crate::{kadir_nesne_esit, kadir_nesne_release, kadir_nesne_retain, sayac_artir, sayac_azalt};
use std::ffi::c_void;

#[repr(C)]
pub struct KadirKayit {
    pub rc: u32,
    pub tur: u32,
    pub tur_kimligi: u32,
    pub alan_sayisi: u32,
    pub tipler: *mut u8,
    pub alanlar: *mut u64,
}

/// # Safety
/// `tipler` dizisi en az `alan_sayisi` bayt uzunluğunda geçerli bir işaretçi olmalı (veya `alan_sayisi == 0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_kayit_yeni(
    tur_kimligi: u32,
    alan_sayisi: u32,
    tipler: *const u8,
) -> *mut KadirKayit {
    let n = alan_sayisi as usize;
    let tip_vec = if n == 0 || tipler.is_null() {
        Vec::new()
    } else {
        // SAFETY: çağıran `alan_sayisi` bayt garanti eder.
        unsafe { std::slice::from_raw_parts(tipler, n) }.to_vec()
    };
    let mut tip_box = tip_vec.into_boxed_slice();
    let tip_ptr = if n == 0 {
        std::ptr::null_mut()
    } else {
        tip_box.as_mut_ptr()
    };
    std::mem::forget(tip_box);

    let mut alan_box = vec![0u64; n].into_boxed_slice();
    let alan_ptr = if n == 0 {
        std::ptr::null_mut()
    } else {
        alan_box.as_mut_ptr()
    };
    std::mem::forget(alan_box);

    sayac_artir();
    Box::into_raw(Box::new(KadirKayit {
        rc: 1,
        tur: TUR_KAYIT,
        tur_kimligi,
        alan_sayisi,
        tipler: tip_ptr,
        alanlar: alan_ptr,
    }))
}

/// # Safety
/// `k` geçerli bir `KadirKayit` ve `indeks < k.alan_sayisi` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_kayit_alan_al(k: *const KadirKayit, indeks: u32) -> u64 {
    if k.is_null() {
        return 0;
    }
    // SAFETY: `k` geçerli kayıt.
    let kr = unsafe { &*k };
    let idx = indeks as usize;
    if idx >= kr.alan_sayisi as usize || kr.alanlar.is_null() {
        return 0;
    }
    // SAFETY: `idx < alan_sayisi`.
    unsafe { *kr.alanlar.add(idx) }
}

unsafe fn kayit_klonla(kr: &KadirKayit) -> *mut KadirKayit {
    let n = kr.alan_sayisi as usize;
    let yeni_ptr = unsafe { kadir_kayit_yeni(kr.tur_kimligi, kr.alan_sayisi, kr.tipler) };
    let yeni = unsafe { &mut *yeni_ptr };
    for i in 0..n {
        let v = unsafe { *kr.alanlar.add(i) };
        unsafe { *yeni.alanlar.add(i) = v };
        if unsafe { *kr.tipler.add(i) } == ELEM_HEAP && v != 0 {
            unsafe { kadir_nesne_retain(v as *mut c_void) };
        }
    }
    yeni_ptr
}

/// # Safety
/// `k` geçerli bir `KadirKayit` işaretçisi ve `indeks < k.alan_sayisi` olmalı.
/// COW semantiğiyle gerekirse yeni bir kopya döndürür.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_kayit_alan_yaz(
    k: *mut KadirKayit,
    indeks: u32,
    deger: u64,
) -> *mut KadirKayit {
    if k.is_null() {
        return k;
    }
    // SAFETY: `k` geçerli.
    let hedef = unsafe {
        let r = &mut *k;
        if r.rc > 1 {
            r.rc -= 1;
            kayit_klonla(r)
        } else {
            k
        }
    };
    let kr = unsafe { &mut *hedef };
    let idx = indeks as usize;
    if idx < kr.alan_sayisi as usize && !kr.alanlar.is_null() && !kr.tipler.is_null() {
        let tip = unsafe { *kr.tipler.add(idx) };
        let eski = unsafe { *kr.alanlar.add(idx) };
        if tip == ELEM_HEAP {
            if deger != 0 {
                unsafe { kadir_nesne_retain(deger as *mut c_void) };
            }
            if eski != 0 {
                unsafe { kadir_nesne_release(eski as *mut c_void) };
            }
        }
        unsafe { *kr.alanlar.add(idx) = deger };
    }
    hedef
}

/// # Safety
/// `k` geçerli bir `KadirKayit` işaretçisi olmalı; `rc > 1` ise COW kopyası döndürür (`rc == 1`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_kayit_benzersiz(k: *mut KadirKayit) -> *mut KadirKayit {
    if k.is_null() {
        return k;
    }
    let r = unsafe { &mut *k };
    if r.rc > 1 {
        r.rc -= 1;
        unsafe { kayit_klonla(r) }
    } else {
        k
    }
}

/// # Safety
/// `ust` `rc == 1` olan geçerli bir `KadirKayit`, `indeks` ise kayıt türündeki bir alt alan olmalı.
/// Alt kaydı gerekirse COW ile ayırıp `ust` içine yazar ve `rc == 1` olan alt kaydı döndürür.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_kayit_alt_kayit_ac(
    ust: *mut KadirKayit,
    indeks: u32,
) -> *mut KadirKayit {
    if ust.is_null() {
        return std::ptr::null_mut();
    }
    let u = unsafe { &mut *ust };
    let idx = indeks as usize;
    if idx >= u.alan_sayisi as usize || u.alanlar.is_null() {
        return std::ptr::null_mut();
    }
    let old_child = unsafe { *u.alanlar.add(idx) } as *mut KadirKayit;
    if old_child.is_null() {
        return std::ptr::null_mut();
    }
    let ch = unsafe { &mut *old_child };
    if ch.rc > 1 {
        ch.rc -= 1;
        let new_child = unsafe { kayit_klonla(ch) };
        unsafe { *u.alanlar.add(idx) = new_child as u64 };
        new_child
    } else {
        old_child
    }
}

/// # Safety
/// `k` geçerli bir `KadirKayit` işaretçisi olmalı.
pub(crate) unsafe fn kayit_release_ic(k: *mut KadirKayit) {
    if k.is_null() {
        return;
    }
    let kr = unsafe { &mut *k };
    if kr.rc > 1 {
        kr.rc -= 1;
        return;
    }
    let n = kr.alan_sayisi as usize;
    for i in 0..n {
        if !kr.tipler.is_null()
            && !kr.alanlar.is_null()
            && unsafe { *kr.tipler.add(i) } == ELEM_HEAP
        {
            let v = unsafe { *kr.alanlar.add(i) };
            if v != 0 {
                unsafe { kadir_nesne_release(v as *mut c_void) };
            }
        }
    }
    let boxed = unsafe { Box::from_raw(k) };
    if n > 0 {
        if !boxed.tipler.is_null() {
            let s = unsafe { std::slice::from_raw_parts_mut(boxed.tipler, n) };
            let _ = unsafe { Box::from_raw(s as *mut [u8]) };
        }
        if !boxed.alanlar.is_null() {
            let s = unsafe { std::slice::from_raw_parts_mut(boxed.alanlar, n) };
            let _ = unsafe { Box::from_raw(s as *mut [u64]) };
        }
    }
    sayac_azalt();
}

/// # Safety
/// `a` ve `b` geçerli `KadirKayit` işaretçileri olmalı.
pub(crate) unsafe fn kayit_esit(a: *const KadirKayit, b: *const KadirKayit) -> bool {
    if a == b {
        return true;
    }
    if a.is_null() || b.is_null() {
        return false;
    }
    let (ka, kb) = unsafe { (&*a, &*b) };
    if ka.tur_kimligi != kb.tur_kimligi || ka.alan_sayisi != kb.alan_sayisi {
        return false;
    }
    let n = ka.alan_sayisi as usize;
    for i in 0..n {
        let tip = unsafe { *ka.tipler.add(i) };
        let va = unsafe { *ka.alanlar.add(i) };
        let vb = unsafe { *kb.alanlar.add(i) };
        let esit = match tip {
            ELEM_ONDALIK => f64::from_bits(va) == f64::from_bits(vb),
            ELEM_HEAP => unsafe { kadir_nesne_esit(va as *const c_void, vb as *const c_void) != 0 },
            _ => va == vb,
        };
        if !esit {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::ELEM_TAM;
    use crate::{kadir_canli_nesne_sayisi, metin_yeni_rust};

    #[test]
    fn kayit_cow_ic_ice_ve_esitlik_sizinti_yok() {
        let _g = crate::rc_cow_tests::TEST_LOCK.lock().unwrap();
        let baslangic = kadir_canli_nesne_sayisi();
        let ic_tipler = [ELEM_HEAP];
        let dis_tipler = [ELEM_TAM, ELEM_HEAP];
        unsafe {
            let istanbul = metin_yeni_rust("İstanbul");
            let ankara = metin_yeni_rust("Ankara");
            let adres1 = kadir_kayit_yeni(1, 1, ic_tipler.as_ptr());
            let adres1 = kadir_kayit_alan_yaz(adres1, 0, istanbul as u64);

            let mut k1 = kadir_kayit_yeni(2, 2, dis_tipler.as_ptr());
            k1 = kadir_kayit_alan_yaz(k1, 0, 25);
            k1 = kadir_kayit_alan_yaz(k1, 1, adres1 as u64);

            let k2 = k1;
            kadir_nesne_retain(k2 as *mut c_void);

            assert_eq!(
                kadir_nesne_esit(k1 as *const c_void, k2 as *const c_void),
                1
            );

            // COW güncelleme: k1 yaşı 30 oluyor, k2 25 kalmalı.
            k1 = kadir_kayit_alan_yaz(k1, 0, 30);
            assert_eq!(kadir_kayit_alan_al(k1, 0), 30);
            assert_eq!(kadir_kayit_alan_al(k2, 0), 25);
            assert_eq!(
                kadir_nesne_esit(k1 as *const c_void, k2 as *const c_void),
                0
            );

            // İç içe adres güncellemesi: alan_al ödünç işaretçi döndürür, alan_yaz bir sahiplik tüketir.
            let mut a_k1 = kadir_kayit_alan_al(k1, 1) as *mut KadirKayit;
            kadir_nesne_retain(a_k1 as *mut c_void);
            a_k1 = kadir_kayit_alan_yaz(a_k1, 0, ankara as u64);
            k1 = kadir_kayit_alan_yaz(k1, 1, a_k1 as u64);
            kadir_nesne_release(a_k1 as *mut c_void);

            let a_k2 = kadir_kayit_alan_al(k2, 1) as *const KadirKayit;
            assert_ne!(kadir_kayit_alan_al(a_k2, 0), ankara as u64);

            // `kadir_kayit_alt_kayit_ac` üzerinden iç içe COW güncellemesi
            let k3 = kadir_kayit_yeni(2, 2, dis_tipler.as_ptr());
            let mut k3 = kadir_kayit_alan_yaz(k3, 0, 40);
            k3 = kadir_kayit_alan_yaz(k3, 1, adres1 as u64);
            let k3_alt = kadir_kayit_alt_kayit_ac(k3, 1);
            let _ = kadir_kayit_alan_yaz(k3_alt, 0, ankara as u64);
            assert_ne!(kadir_kayit_alan_al(k3_alt, 0), istanbul as u64);
            assert_eq!(kadir_kayit_alan_al(a_k2, 0), istanbul as u64);

            kadir_nesne_release(k3 as *mut c_void);
            kadir_nesne_release(istanbul as *mut c_void);
            kadir_nesne_release(ankara as *mut c_void);
            kadir_nesne_release(adres1 as *mut c_void);
            kadir_nesne_release(k1 as *mut c_void);
            kadir_nesne_release(k2 as *mut c_void);
        }
        assert_eq!(kadir_canli_nesne_sayisi(), baslangic);
    }
}
