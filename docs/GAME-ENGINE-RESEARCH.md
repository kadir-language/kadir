# KADİR Oyun Motoru Araştırması ve Teknoloji Seçimi (Aşama 7A)

## 1. İncelenen Teknolojiler

| Teknoloji | Sürüm (2026) | Lisans | Platformlar | C ABI | KADİR Entegrasyonu ve Değerlendirme |
|---|---|---|---|---|---|
| **raylib** | 6.2 | zlib | Windows, Linux, macOS, Android, iOS, Web | Doğrudan C API | **İlk tercih:** 2D/3D, kamera, ses, girdi ve doku yönetimi için sade C API sunar. Ancak kaynak derlemesi için `cmake`, `libX11-dev` ve `libGL-dev` gerektirir. |
| **Godot GDExtension** | 4.x | MIT | Masaüstü, Mobil, Web | Resmî C API (`gdextension_interface.h`) | **İleri seviye motor:** Sahne editörü, 3D ışık/materyal, iskelet animasyonu ve fizik Godot'da kalır; KADİR oyun mantığını C ABI eklentisi olarak sağlar. |
| **SDL3** | 3.4.22 | zlib | Windows, Linux, macOS, iOS, Android | Doğrudan C API | Düşük seviyeli pencere, girdi, ses ve gamepad altyapısı. Hazır yüksek seviyeli çizim/sahne yardımcıları raylib kadar pratik değildir. |
| **Macroquad** | 0.4.16 | MIT / Apache-2.0 | Masaüstü, Android, iOS, HTML5 | Yok (Rust API) | Mobil ve tarayıcı 2D oyunları için güçlüdür; ancak Rust API'si üzerinden KADİR C ABI sarmalayıcısı gerektirir. |
| **Bevy** | 0.20 | MIT / Apache-2.0 | Masaüstü, Mobil, Web | Yok (Rust ECS) | Çok güçlü ECS ve 3D motorudur; ancak kararlı C ABI sunmadığından ilk sürümde FFI karmaşıklığı yüksektir. |
| **wgpu** | 24+ | MIT / Apache-2.0 | Vulkan, Metal, DX12, GLES, WebGPU | `wgpu-native` C API | Oyun motoru değil, düşük seviyeli modern grafik altyapısıdır. |

## 2. Geliştirme Ortamı Bulgusu ve Pratik Mimari Karar (D-28)
Mevcut Ubuntu x86-64 geliştirme ortamında `cmake`, `pkg-config`, `/usr/include/X11/Xlib.h` ve `/usr/include/GL/gl.h` sistem geliştirme başlıkları kurulu değildir. Buna karşılık Saf Rust tabanlı `egui` / `eframe` + `winit` + `x11rb` + `wayland-client` + `glow` yığını Aşama 6'da sıfır sistem `-dev` başlığı ile derlenip doğrulanmıştır.

Bu nedenle **KADİR Game Runtime (`kadir-runtime/src/game/`)**:
1. **Ortak C ABI (`kadir_oyun_*`)** arkasında modüler olarak (`window.rs`, `graphics.rs`, `input.rs`, `physics.rs`, `audio.rs`, `loop_rt.rs`, `godot.rs`) tasarlanır.
2. **Gerçek Pencere Arka Ucu (`game-window` özelliği):** `eframe`/`egui` (`winit` + `glow`) ile gerçek X11/Wayland penceresi açar, donanım hızlandırmalı 2D/metin/sprite çizimi, gerçek klavye/fare girişi ve monotonik kare süresi (`Instant`) sağlar.
3. **Headless Piksel Tamponu + Otomatik Doğrulama (`KADIR_OYUN_HEADLESS=1`):** RGBA8 yazılım tamponu sayesinde her karedeki ekran temizleme, dikdörtgen/daire/çizgi/sprite çizimi, çarpışma, fizik ve puan toplama otomatik testlerle piksel düzeyinde doğrulanır.
4. **Harici C `raylib` / `Godot GDExtension` Bağlantısı:** `raylib 6.2` C ABI prototipi (`crates/kadir-runtime/src/game/raylib_backend.rs`, isteğe bağlı `game-raylib` özelliği — `cmake`, `pkg-config`, `libX11-dev` ve `libGL-dev` kurulu ortamlarda bağlanır) ve `Godot GDExtension` (`kadir_godot_baslat` resmî 3 parametreli C giriş noktası, `examples/godot_test/` + `scripts/godot_dogrula.sh`) aynı oyun mantığı C ABI'sine bağlanacak şekilde ayrıştırılmıştır.
5. **Özellik Kapısı:** Oyun kullanmayan konsol, web ve masaüstü programlarına `game` / `game-window` bağımlılıkları bağlanmaz.
