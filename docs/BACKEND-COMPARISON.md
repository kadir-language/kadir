# Makine Kodu Üretimi Karşılaştırması

| Ölçüt | Cranelift | LLVM (inkwell/llvm-sys) |
|---|---|---|
| Kurulum | Saf Rust crate; `cargo build` yeter | Sistemde eşleşen `llvm-NN-dev` + `llvm-config` gerekir; **bu makinede yok** (yalnız libllvm21/22 çalışma kitaplığı) |
| Sürüm bağlılığı | Aylık kırıcı API (0.139.0); sürüm sabitle | `llvm-sys` ana sürüme kilitli (231.x) ↔ sistem LLVM; uyumsuzluk sık |
| Derleme hızı (derleyicimizin) | Hızlı | Yavaş, büyük bağımlılık, uzun `cargo build` |
| Üretilen kodun hızı | İyi (özellikle basit programlar) ama LLVM'den geri | En iyi (O2/O3, vektörleme, LTO) |
| Hedef | x86-64, AArch64, RISC-V64, s390x (PE/Mach-O/ELF objeleri) | Çok geniş (WebAssembly, ARM32, MIPS, …) |
| Wasm çıkışı | **Yok** (Wasm'ı yalnız okur) | **Var** (wasm32) |
| Android/iOS | ARM64: var (NDK/Xcode ile bağlama gerekir) | Var, daha olgun |
| Hata ayıklama bilgisi | DWARF kısmi | İyi |
| Lisans | Apache-2.0 WITH LLVM-exception | Apache-2.0 WITH LLVM-exception (LLVM), inkwell Apache-2.0 |
| Rust entegrasyonu | `cranelift-frontend`, `-module`, `-object` | `inkwell` güvenli sarmalayıcı, ama LLVM sürümü eşleşmeli |
| Kullanım örnekleri | rustc_codegen_cranelift, Wasmtime | rustc, Clang, Swift, Julia… |

## Kararım
1. **İlk arka uç: Cranelift.** Gerekçe: bu makinede sıfır ek kurulum, küçük yapı yükü, "ilk native derleme" riskini en aza indirir; ilk ürün için optimizasyon gücü kritik değil (KADİR IR kendi optimizasyonlarını yapar).
2. **İkinci arka uç: LLVM**, `--features llvm` ile **opsiyonel**, "release" optimizasyonları ve Wasm için. LLVM'e geçerken tek bir değişiklik: `Backend` trait'inin yeni bir uygulaması (IR dokunulmaz).
3. **Wasm: Cranelift ile yapılamaz**; Aşama 5'te IR'dan doğrudan `wasm-encoder` ile **ayrı bir çıkış üretici** (Wasm yapısal kontrol akışı → IR dalları için "Relooper/Stackifier" gerekir; zor kısım budur, ŞİMDİDEN not).
4. Bağlama: ilk sürümde sistem `cc` (mevcut gcc 15.2). Windows/macOS/Android/iOS için kendi başına bir iş (Aşama 6).

## Riskler
- Cranelift API'sı değişir → `=` ile tam sürüm kilidi + dokunulan API'yi tek dosyada (`codegen/cranelift.rs`) tut.
- LLVM'e geç kalınırsa "yeniden yazım" olmaması için IR'ı baştan LLVM benzeri tipli yap (yapıldı).
- İlk çıktı doğruluğu: `file`, `readelf -h -d`, `objdump -d` ile doğrulanır; yalnızca uzantı yeterli sayılmaz.

## "Assembly göster" (`kadir asm`)
Cranelift `--emit-asm` üretebilir (vcode disassembly); olmadığında `objdump -d` ile çevrilir. Aşama 1'de basit hâli: nesne dosyasını `objdump` ile göster ve mümkünse Cranelift'in kendi `disasm` çıktısını kullan.
