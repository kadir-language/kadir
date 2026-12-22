# KADİR Çapraz Derleme ve Platform Hedefleri (Aşama 6A)

Bu belge, KADİR derleyicisinin (`Cranelift 0.139.0` + `kadir-ir` + `kadir-runtime`) hedeflediği 5 platformu, teknik gereksinimlerini ve mevcut Ubuntu x86-64 geliştirme ortamındaki gerçek doğrulama durumlarını dürüstçe özetler.

| Platform | Target Triple | Mimari / ABI | Nesne Biçimi | Bağlayıcı / SDK | Mevcut Ortam Durumu |
|---|---|---|---|---|---|
| **Linux x86-64** | `x86_64-unknown-linux-gnu` | x86-64 / SystemV | ELF64 | `cc` / `gcc` + `glibc` | **Tasarlandı · Uygulandı · Derlendi · Çalıştırıldı (Native ELF doğrulandı)** |
| **Windows x86-64** | `x86_64-pc-windows-gnu` | x86-64 / Win64 | COFF (.obj) → PE | `x86_64-w64-mingw32-gcc` veya `lld-link` + WinSDK | **Tasarlandı · Nesne (.obj) üretimi doğrulandı** (MinGW/Windows ortamı kurulu değil; PE bağlama/çalıştırma yapılmadı) |
| **macOS ARM64** | `aarch64-apple-darwin` | AArch64 / Apple AAPCS64 | Mach-O (.o) | Xcode `ld64` + macOS SDK | **Tasarlandı · Mach-O nesne (.o) üretimi doğrulandı** (macOS/Xcode yok; bağlama/çalıştırma yapılmadı) |
| **Android ARM64** | `aarch64-linux-android` | AArch64 / AAPCS64 | ELF64 (`libkadir_app.so`) | Android NDK + Kotlin/JNI + Gradle | **Tasarlandı · ELF64 nesne (.o) üretimi + APK/Gradle şablonu uygulandı** (NDK/SDK/emülatör kurulu değil; APK paketleme/emülatör testi yapılmadı) |
| **iOS ARM64** | `aarch64-apple-ios` | AArch64 / Apple AAPCS64 | Mach-O (.o → `.a`/Framework) | macOS + Xcode + iOS SDK (`xcodebuild`) | **Tasarlandı · Mach-O nesne (.o) üretimi + Xcode/Swift şablonu uygulandı** (macOS/Xcode yok; IPA/Simulator testi yapılmadı) |

## Önemli Mühendislik Kuralları
1. **Çapraz derleme ≠ çalıştırma:** Cranelift'in bir hedef için `.o` üretmesi o platformda uygulamanın çalıştığını kanıtlamaz; yalnızca mevcut ortamda gerçekten bağlanıp çalıştırılan hedefler "Çalıştırıldı" olarak raporlanır.
2. **ABI ve işaretçi boyutu:** Tüm 5 hedef 64-bit (`I64` işaretçi) olduğundan `KadirBaslik` (`rc: u32, tur: u32`) ve `#[repr(C)]` yapılar ABI düzeyinde uyumludur.
3. **Platforma özel kabuklar:**
   - Android'de `libkadir_app.so` JNI üzerinden otomatik üretilen `MainActivity.kt` + `AndroidManifest.xml` + `build.gradle.kts` kabuğuna bağlanır.
   - iOS'ta statik kütüphane (`libkadir_app.a`) otomatik üretilen `KadirApp.swift` + `Info.plist` + Xcode projesi + Mac doğrulama betiği (`scripts/ios_dogrula.sh`) ile bağlanır.
