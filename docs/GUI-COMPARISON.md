# KADİR GUI Teknolojisi Karşılaştırması (Aşama 6B)

| Kriter | **Slint** | **egui / eframe** | **SDL3** |
|---|---|---|---|
| **Windows / Linux / macOS** | Evet | Evet | Evet |
| **Android / iOS** | Evet | Android (eframe/winit), iOS (winit) | Evet (test düzeyi platforma göre değişir) |
| **Masaüstü Widget'ları** (Buton, Metin Alanı, Liste, Tablo, Menü, Onay/Seçim) | Zengin (`.slint` bildirimli) | Zengin (dinamik anlık ağaç) | **Yok** (yalnızca pencere, girdi, ses, 2D/3D) |
| **Dokunmatik / Klavye / Fare** | Evet | Evet | Evet |
| **Ses** | Yok | Yok | **Var** (Aşama 7 oyunlar için ideal) |
| **C ABI Entegrasyonu** | C++ / Rust API (`.slint` derleme zamanı) | Rust adaptörü üzerinden temiz `#[unsafe(no_mangle)]` C ABI | Doğrudan C ABI |
| **Lisans** | **GPLv3** / Royalty-free (atıf kısıtlı) / Ticari | **MIT OR Apache-2.0** (KADİR ile birebir uyumlu) | **zlib** |
| **KADİR'deki Rolü** | Alternatif bildirimli arayüz adayı | **Aşama 6 Seçilen Masaüstü/Mobil GUI Altyapısı** | **Aşama 7 Oyun ve Düşük Seviyeli Grafik/Ses Altyapısı** |

## Karar (D-27)
1. **Aşama 6 Masaüstü/Mobil GUI:** `egui` + `eframe` (`MIT OR Apache-2.0`) Rust tarafında `kadir-runtime` içinde **`gui` özellik bayrağı** arkasında sarılır; dışarıya yalnızca C ABI (`kadir_gui_*`) sunulur. Böylece:
   - GPLv3 lisans yükümlülüğü doğmaz.
   - KADİR'in `"pencere aç: ... düğme ekle: ..."` dinamik Türkçe cümleleri çalışma zamanında doğrudan widget ağacına dönüşür.
   - GUI kullanmayan konsol/web programlarına `eframe`/`winit`/`glow` bağımlılıkları eklenmez.
2. **Aşama 7 Oyun:** `SDL3` (pencere, girdi, ses, gamepad) + `wgpu`/`raylib` Aşama 7'de ele alınacaktır.
