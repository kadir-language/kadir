# KADİR Godot GDExtension Köprüsü (Aşama 7G)

KADİR'in uzun vadeli 3D ve profesyonel oyun hedefi, sahne düzenleme ve render işini Godot 4 editörüne bırakırken oyun mantığının `.ak` dosyalarında yazılıp yerel paylaşımlı kütüphane (`libkadir_oyun.so` / `.dll` / `.dylib`) olarak Godot'ya yüklenmesidir.

## Mimari
```text
Godot 4 Sahnesi (.tscn)
       │  (GDExtension C API: gdextension_interface.h)
       ▼
kadir_godot_baslat (C ABI giriş noktası)
       │
       ▼
KADİR Derlenmiş Oyun Mantığı (.ak → Cranelift)
```

- **Çekirdekten İzolasyon:** Godot API'si KADİR derleyici çekirdeğine bağlanmaz; `kadir-runtime/src/game/godot.rs` içinde ayrı bir C ABI adaptörü (`kadir_godot_dugum_konum_ayarla`, `kadir_godot_sahne_degistir`, `kadir_godot_kare_isle`) olarak yer alır.
- **Mevcut Durum:** C ABI köprü arayüzü ve `.gdextension` manifest üreteci uygulandı ve birim testiyle doğrulandı; canlı Godot 4 editörü testi bu ortamda Godot kurulu olmadığından dışarıda bırakılmıştır.
