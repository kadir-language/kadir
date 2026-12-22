# Araştırma Notları (Aşama 0)

## 1. Ortam denetimi (2026-12-22, bu makinede ölçüldü)

| Öğe | Bulgu |
|---|---|
| İşletim sistemi | Ubuntu 26.04.1 LTS, çekirdek 7.0.0, **x86_64** |
| Donanım | 8 çekirdek, 14 GiB RAM |
| Rust / Cargo / rustup | **KURULU DEĞİL** |
| Kararlı Rust (resmî kanal bildirimi) | 1.100.1 (2026-11-25) |
| C bağlayıcı | `gcc 15.2`, `cc`, `ld` (GNU binutils 2.46) mevcut |
| Doğrulama araçları | `file`, `readelf`, `objdump`, `as` mevcut |
| LLVM | Yalnızca çalışma kitaplıkları (`libllvm21`, `libllvm22`). **`llvm-config`, `llvm-NN-dev`, `clang`, `llc` yok** |
| Ağ | Var (crates.io, static.rust-lang.org erişilebilir) |
| Proje klasörü | `/home/x/Masaüstü/kadir` — boştu, mevcut dosya yok |

**Sonuç:** Aşama 1 için önce Rust kurulmalı (`rustup`, ~/.cargo altına, kullanıcı onayıyla). LLVM'i kullanmak ayrıca `llvm-NN-dev` kurulumu ve sürüm eşleştirmesi gerektirir; Cranelift için ek sistem paketi gerekmez.

## 2. Bağımlılık durumu (crates.io API, bugün sorgulandı)

| Crate | Son sürüm | Son güncelleme | Lisans | Değerlendirme |
|---|---|---|---|---|
| logos | 0.16.2 | 2026-12-06 | MIT OR Apache-2.0 | Sağlıklı. Ama bizim bağlama duyarlı lexer ihtiyacımıza az katkı verir (bkz. DECISIONS D-05) |
| chumsky | kararlı 0.14.2; **1.0 hâlâ alpha** (1.0.0-alpha.8) | 2026-11-17 | MIT | API sürekli değişiyor; 1.0'a "kararlı" denemez |
| lalrpop | 0.23.2 | 2026-10-19 | Apache-2.0 OR MIT | Sağlıklı; LR(1) harici lexer ister, çakışma raporlar |
| cranelift-codegen/-frontend/-object | 0.139.0 | 2026-12-21 | Apache-2.0 WITH LLVM-exception | Çok aktif; **her ay kırıcı sürüm** → tam sürüm sabitlenmeli |
| inkwell | 0.11.0 | 2026-10-20 | Apache-2.0 | `llvm-sys` üzerinden LLVM'e bağlı |
| llvm-sys | 231.0.6 | 2026-12-14 | (MIT) | LLVM ana sürümüne sıkı bağlı; sistemdeki LLVM 21/22 ile **eşleşme ayrıca doğrulanmalı** |
| ariadne | API "max_stable" 0.6.0 (2025-10-28); sürüm listesi ise 2.0.0 gösteriyor — **tutarsız, Aşama 1'de `cargo add` ile netleştirilecek** | — | MIT | ~14 aydır sürüm yok görünüyor; kullanılabilir ama arkasına kendi soyutlamamız konmalı |
| codespan-reporting | 0.13.1 | 2025-10-22 | Apache-2.0 | Alternatif |
| unicode-normalization | 0.1.26 | 2026-10-16 | (MIT OR Apache-2.0) AND Unicode-3.0 | NFC için; standart kitaplıkta yok |
| unicode-xid | 0.2.6 | 2024-09-19 | MIT OR Apache-2.0 | Kararlı, değişmesi gerekmiyor |

Not: Lisanslar crates.io meta verisinden okundu; Aşama 1'de `cargo metadata`/`cargo deny` ile yeniden doğrulanacak. Zemberek: depo bakımı yavaş, JVM bağımlı; yalnızca **araştırma/karşılaştırma** için, derleyiciye bağımlılık **yok** (D-07).

## 3. Konu bazlı çıkarımlar

**Inform 7** — Doğal dil görünümlü, ancak çok serbest; çözümleme çoğu zaman "en iyi tahmin"e dayanır. KADİR'e dersi: kalıpları az ve sabit tut; Inform'daki "tahmin" yerine KADİR hata verir.

**Attempto Controlled English (ACE)** — Sabit sözlük + sabit gramer + belirsizlik için *katı yorumlama kuralları*. KADİR'in "tek yorum yoksa hata" ilkesi ACE'in "kasten belirli, kasten kısıtlı" yaklaşımıyla örtüşür. ACE her belirsizliği önceden bildirilmiş kurala bağlar; KADİR de bunu yapar (örn. `ve` bağlamı, bkz. LANGUAGE-GUIDE).

**Türkçe biçimbilim** — Türkçe sondan eklemelidir ve ekleme sırası ile ses olayları (ünlü uyumu, ünsüz benzeşmesi/yumuşaması, ünlü düşmesi) sonlu durumlu dönüştürücülerle (iki düzeyli biçimbilim, Oflazer/Koskenniemi geleneği) modellenir. Zemberek-NLP, TRMorph, Oflazer çözümleyicisi bu yaklaşımı kullanır. **KADİR'e dersi:** kapalı ve küçük bir ek kümesi (6–7 ek, büyük çoğunluğu iyelik dışı) için tam bir morfolojik çözümleyiciye gerek yoktur. Ancak bu çözümleyiciler **çok sayıda geçerli analiz üretir** (ör. `yaşı` hem belirtme hem iyelik); biz bunu *dilbilgisel rol + kapsamdaki değişkenler* ile daraltır, hâlâ birden fazla kalırsa hata veririz.

**Rust derleyici mimarisi** — rustc kademeli indirgeme yapar (AST → HIR → THIR → MIR → backend IR) ve arka uçları (LLVM, Cranelift, GCC) `rustc_codegen_*` soyutlamasıyla ayırır. KADİR için ders: tek yüksek seviyeli AST + tek **tipli alt-seviye IR** + değiştirilebilir arka uç.

**LLVM vs Cranelift** — ayrıntı: BACKEND-COMPARISON.md.

**WebAssembly** — Kendi başına DOM/Fetch vb. API'ye erişimi yoktur; JS "yapıştırıcı" kodu veya Component Model/WASI ile içe aktarılan fonksiyonlar gerekir. **Cranelift Wasm üretmez** (Wasm'ı girdi olarak okur). Wasm hedefi için ayrı çıkış üretici gerekir (D-12).

**Android** — NDK (clang + sysroot), `aarch64-linux-android`; JNI veya NativeActivity köprüsü; APK/AAB paketleme Gradle ya da `aapt2`+`apksigner`. **iOS** — `aarch64-apple-ios`, Xcode/`xcrun`, imzalama; **yalnızca macOS'ta** yapılabilir (Apple lisans ve araç zinciri).

**Oyun motorları** — Godot: GDExtension (C ABI) ile yerel kitaplık; Bevy: Rust-yerel, ECS, C ABI ile kullanılamaz (Rust API'si kararsız); wgpu: Rust API, `wgpu-native` C başlığı var; SDL3/Raylib: C ABI, KADİR için en az sürtünmeli. **Öneri:** Aşama 7'de önce SDL3/raylib C ABI, ardından Godot GDExtension.

**Statik / dinamik tip** — DECISIONS D-08 ve TYPE-SYSTEM.md.

**Bellek yönetimi** — MEMORY-MODEL.md.

## 4. Dürüstlük notu

Yukarıdaki araştırma yalnızca (a) bu makinede çalıştırılan komutlara, (b) crates.io ve Rust kanal bildirimine yapılan canlı sorgulara ve (c) benim bilgime dayanır. Sürüm numaraları dışındaki teknik iddialar (ör. inkwell–LLVM sürüm eşleşmesi, Cranelift'in tam hedef listesi) **Aşama 1'in ilk gününde bir küçük deneme programıyla doğrulanacak**; doğrulanana kadar "varsayım" sayılır.
