//! Aşama 12E: Closure / Kapama (`KadirKapama`) bellek yönetimi (RC + değer yakalama).

use crate::abi::{ELEM_HEAP, TUR_KAPAMA};
use crate::{kadir_nesne_release, kadir_nesne_retain, sayac_artir, sayac_azalt};
use std::ffi::c_void;
use std::mem::{align_of, offset_of, size_of};

#[repr(C)]
pub struct KadirKapama {
    pub rc: u32,
    pub tur: u32,
    pub fn_ptr: *const c_void,
    pub env_len: u32,
    pub _pad: u32,
    pub env_kinds: *mut u8,
    pub env_vals: *mut u64,
}

const _: () = {
    assert!(size_of::<KadirKapama>() == 40);
    assert!(align_of::<KadirKapama>() == 8);
    assert!(offset_of!(KadirKapama, rc) == 0);
    assert!(offset_of!(KadirKapama, tur) == 4);
    assert!(offset_of!(KadirKapama, fn_ptr) == 8);
    assert!(offset_of!(KadirKapama, env_len) == 16);
    assert!(offset_of!(KadirKapama, env_kinds) == 24);
    assert!(offset_of!(KadirKapama, env_vals) == 32);
};

/// # Safety
/// `fn_ptr` geçerli bir makine kodu fonksiyon adresi olmalı.
/// `env_len > 0` ise `env_kinds` ve `env_vals` dizileri en az `env_len` eleman içermelidir.
/// Ödünç alınan her `ELEM_HEAP` yakalaması burada yalnızca bir kez `retain` edilir.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_kapama_yeni(
    fn_ptr: *const c_void,
    env_len: u32,
    env_kinds: *const u8,
    env_vals: *const u64,
) -> *mut KadirKapama {
    let n = env_len as usize;
    let (kinds_ptr, vals_ptr) = if n == 0 || env_kinds.is_null() || env_vals.is_null() {
        (std::ptr::null_mut(), std::ptr::null_mut())
    } else {
        // SAFETY: çağıran `n` elemanlı geçerli diziler sağlar.
        let mut kinds_box = unsafe { std::slice::from_raw_parts(env_kinds, n) }
            .to_vec()
            .into_boxed_slice();
        let mut vals_box = unsafe { std::slice::from_raw_parts(env_vals, n) }
            .to_vec()
            .into_boxed_slice();
        for i in 0..n {
            if kinds_box[i] == ELEM_HEAP && vals_box[i] != 0 {
                unsafe { kadir_nesne_retain(vals_box[i] as *mut c_void) };
            }
        }
        let kp = kinds_box.as_mut_ptr();
        let vp = vals_box.as_mut_ptr();
        std::mem::forget(kinds_box);
        std::mem::forget(vals_box);
        (kp, vp)
    };

    sayac_artir();
    Box::into_raw(Box::new(KadirKapama {
        rc: 1,
        tur: TUR_KAPAMA,
        fn_ptr,
        env_len: if kinds_ptr.is_null() { 0 } else { env_len },
        _pad: 0,
        env_kinds: kinds_ptr,
        env_vals: vals_ptr,
    }))
}

/// # Safety
/// `k`, `Box::into_raw` ile ayrılmış geçerli bir `KadirKapama` işaretçisi olmalı.
pub unsafe fn kapama_release_ic(k: *mut KadirKapama) {
    if k.is_null() {
        return;
    }
    // SAFETY: `k` geçerli bir `KadirKapama` işaretçisidir.
    unsafe {
        if (*k).rc > 1 {
            (*k).rc -= 1;
            return;
        }
    }
    // SAFETY: son referans bırakıldı.
    let kr = unsafe { Box::from_raw(k) };
    let n = kr.env_len as usize;
    if n > 0 && !kr.env_kinds.is_null() && !kr.env_vals.is_null() {
        for i in 0..n {
            let kind = unsafe { *kr.env_kinds.add(i) };
            if kind == ELEM_HEAP {
                let v = unsafe { *kr.env_vals.add(i) };
                if v != 0 {
                    unsafe { kadir_nesne_release(v as *mut c_void) };
                }
            }
        }
        unsafe {
            let _ = Box::from_raw(std::ptr::slice_from_raw_parts_mut(kr.env_kinds, n));
            let _ = Box::from_raw(std::ptr::slice_from_raw_parts_mut(kr.env_vals, n));
        }
    }
    sayac_azalt();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::ELEM_TAM;
    use crate::{kadir_canli_nesne_sayisi, metin_yeni_rust};

    #[test]
    fn kapama_rc_ve_temizlik_sizinti_yok() {
        let _g = crate::rc_cow_tests::TEST_LOCK.lock().unwrap();
        let baslangic = kadir_canli_nesne_sayisi();
        unsafe {
            let s = metin_yeni_rust("yakalanan");
            let kinds = [ELEM_HEAP, ELEM_TAM];
            let vals = [s as u64, 42u64];
            let k1 = kadir_kapama_yeni(std::ptr::null(), 2, kinds.as_ptr(), vals.as_ptr());
            assert_eq!((*k1).rc, 1);
            assert_eq!((*s).rc, 2);
            kadir_nesne_release(s as *mut c_void);
            assert_eq!((*s).rc, 1);

            kadir_nesne_retain(k1 as *mut c_void);
            assert_eq!((*k1).rc, 2);
            kadir_nesne_release(k1 as *mut c_void);
            assert_eq!((*k1).rc, 1);
            kadir_nesne_release(k1 as *mut c_void);

            let k0 = kadir_kapama_yeni(std::ptr::null(), 0, std::ptr::null(), std::ptr::null());
            assert!((*k0).env_kinds.is_null());
            assert!((*k0).env_vals.is_null());
            kadir_nesne_release(k0 as *mut c_void);
        }
        assert_eq!(kadir_canli_nesne_sayisi(), baslangic);
    }
}
