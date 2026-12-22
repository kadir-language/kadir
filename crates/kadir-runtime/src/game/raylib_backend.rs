//! Aşama 7A/7B: raylib 6.2 C ABI Entegrasyon Prototipi (`game-raylib` özelliği).
//!
//! Bu modül, sistemde `raylib` C kütüphanesi (`libraylib.a` / `-lraylib`) ve
//! X11/OpenGL geliştirme başlıkları (`cmake`, `libx11-dev`, `libgl-dev`, `libasound2-dev`)
//! kurulu olduğunda `game-raylib` Cargo özelliği ile bağlanır.
//! Konsol, web ve GUI programlarına bağlanmaz.

#[cfg(feature = "game-raylib")]
pub mod ffi {
    use std::ffi::{c_char, c_int};

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct RlColor {
        pub r: u8,
        pub g: u8,
        pub b: u8,
        pub a: u8,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct RlTexture2D {
        pub id: u32,
        pub width: c_int,
        pub height: c_int,
        pub mipmaps: c_int,
        pub format: c_int,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct RlSound {
        pub stream: [u8; 32],
        pub frame_count: u32,
    }

    unsafe extern "C" {
        pub fn InitWindow(width: c_int, height: c_int, title: *const c_char);
        pub fn WindowShouldClose() -> bool;
        pub fn CloseWindow();
        pub fn SetTargetFPS(fps: c_int);
        pub fn BeginDrawing();
        pub fn EndDrawing();
        pub fn ClearBackground(color: RlColor);
        pub fn DrawRectangle(
            pos_x: c_int,
            pos_y: c_int,
            width: c_int,
            height: c_int,
            color: RlColor,
        );
        pub fn DrawText(
            text: *const c_char,
            pos_x: c_int,
            pos_y: c_int,
            font_size: c_int,
            color: RlColor,
        );
        pub fn LoadTexture(file_name: *const c_char) -> RlTexture2D;
        pub fn DrawTexture(texture: RlTexture2D, pos_x: c_int, pos_y: c_int, tint: RlColor);
        pub fn UnloadTexture(texture: RlTexture2D);
        pub fn IsKeyDown(key: c_int) -> bool;
        pub fn InitAudioDevice();
        pub fn CloseAudioDevice();
        pub fn LoadSound(file_name: *const c_char) -> RlSound;
        pub fn PlaySound(sound: RlSound);
        pub fn UnloadSound(sound: RlSound);
    }

    pub fn calistir_prototip(baslik: &str, w: i32, h: i32, kare_fn: extern "C" fn()) {
        let c_baslik = std::ffi::CString::new(baslik).unwrap_or_default();
        // SAFETY: `InitWindow` ve `raylib` döngüsü ana iş parçacığında tekil çalışır.
        unsafe {
            InitWindow(w, h, c_baslik.as_ptr());
            InitAudioDevice();
            SetTargetFPS(60);
            while !WindowShouldClose() {
                BeginDrawing();
                kare_fn();
                EndDrawing();
            }
            CloseAudioDevice();
            CloseWindow();
        }
    }
}
