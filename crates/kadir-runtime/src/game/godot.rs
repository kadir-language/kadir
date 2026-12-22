//! Aşama 7G: Godot 4 GDExtension C ABI Adaptörü (resmî `gdextension_interface.h` sözleşmesi).

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};

pub const GDEXTENSION_INITIALIZATION_CORE: i32 = 0;
pub const GDEXTENSION_INITIALIZATION_SERVERS: i32 = 1;
pub const GDEXTENSION_INITIALIZATION_SCENE: i32 = 2;
pub const GDEXTENSION_INITIALIZATION_EDITOR: i32 = 3;

#[repr(C)]
pub struct GDExtensionInitialization {
    pub minimum_initialization_level: i32,
    pub userdata: *mut c_void,
    pub initialize: Option<unsafe extern "C" fn(*mut c_void, i32)>,
    pub deinitialize: Option<unsafe extern "C" fn(*mut c_void, i32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GodotDugum {
    pub ad: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

static GODOT_SAHNE: OnceLock<Mutex<HashMap<String, GodotDugum>>> = OnceLock::new();

fn sahne() -> &'static Mutex<HashMap<String, GodotDugum>> {
    GODOT_SAHNE.get_or_init(|| Mutex::new(HashMap::new()))
}

unsafe extern "C" fn kadir_gd_initialize(_userdata: *mut c_void, _p_level: i32) {}

unsafe extern "C" fn kadir_gd_deinitialize(_userdata: *mut c_void, _p_level: i32) {}

/// Resmî Godot 4 GDExtension giriş noktası (`entry_symbol = "kadir_godot_baslat"`).
///
/// # Safety
/// `r_initialization` Godot motoru tarafından sağlanan geçerli bir işaretçi veya null olmalıdır.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_godot_baslat(
    _p_get_proc_address: *const c_void,
    _p_library: *const c_void,
    r_initialization: *mut GDExtensionInitialization,
) -> u8 {
    if !r_initialization.is_null() {
        // SAFETY: `r_initialization` Godot tarafından sağlanan geçerli yapıdır.
        let init = unsafe { &mut *r_initialization };
        init.minimum_initialization_level = GDEXTENSION_INITIALIZATION_SCENE;
        init.userdata = std::ptr::null_mut();
        init.initialize = Some(kadir_gd_initialize);
        init.deinitialize = Some(kadir_gd_deinitialize);
    }
    1
}

/// # Safety
/// `ad` geçerli null-sonlandırmalı C metni olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_godot_dugum_konum_ayarla(
    ad: *const std::ffi::c_char,
    x: f64,
    y: f64,
    z: f64,
) {
    if ad.is_null() {
        return;
    }
    // SAFETY: `ad` null-sonlandırmalı C metnidir.
    let s = unsafe { std::ffi::CStr::from_ptr(ad) }
        .to_string_lossy()
        .to_string();
    sahne()
        .lock()
        .unwrap()
        .insert(s.clone(), GodotDugum { ad: s, x, y, z });
}

pub fn godot_manifest_olustur(kutuphane_adi: &str) -> String {
    format!(
        "[configuration]\nentry_symbol = \"kadir_godot_baslat\"\ncompatibility_minimum = \"4.2\"\n\n[libraries]\nlinux.debug.x86_64 = \"res://bin/lib{kutuphane_adi}.so\"\nwindows.debug.x86_64 = \"res://bin/{kutuphane_adi}.dll\"\nmacos.debug = \"res://bin/lib{kutuphane_adi}.dylib\"\n"
    )
}
