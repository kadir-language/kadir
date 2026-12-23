<div align="center">

```text
 _  __   _    ____ ___ ____
| |/ /  / \  |  _ \_ _|  _ \
| ' /  / _ \ | | | | || |_) |
| . \ / ___ \| |_| | ||  _ <
|_|\_\_/   \_\____/___|_| \_\
```

# KADİR Programlama Dili (`KADIR Programming Language`)

**Programlama, kendi dilinde düşünmek kadar doğal olabilir.**

Türkçe doğal cümle yapısını deterministik biçimde ayrıştıran, kendi ara temsilini (IR) kullanan ve Cranelift ile yerel makine kodu üreten genel amaçlı, statik tipli programlama dili.

[![Sürüm](https://img.shields.io/badge/sürüm-v0.1.0-blue.svg)](https://github.com/kadir-language/kadir/releases/tag/v0.1.0)
[![Lisans](https://img.shields.io/badge/lisans-MIT%20%2F%20Apache--2.0-green.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Linux%20x86--64-lightgrey.svg)](#platform-desteği)

[English](README.md) | **Türkçe**

[Kurulum](#kurulum) • [İlk Program](#ilk-programını-çalıştır) • [Örnekler](#proje-örnekleri) • [Dokümantasyon](#dokümantasyon)

</div>

---

## KADİR'ı Tanıyalım

KADİR, karşınızdaki insana bir işi anlatır gibi Türkçe cümlelerle kod yazmanızı sağlar; bunu yaparken deterministik ayrıştırmadan, statik tip güvenliğinden ve yerel makine kodu performansından ödün vermez.

- **Türkçe doğal sözdizimi:** Programlar kapalı ve tek anlamlı Türkçe cümle kalıplarıyla yazılır. Derleme veya çalışma sırasında yapay zekâ ya da LLM kullanılmaz.
- **Türkçe morfoloji motoru:** Ayrıştırma sonrasında çalışan özel ek motoru, ünlü uyumunu, iyelik eklerini ve hâl eklerini kesin kurallarla çözer.
- **Gerçek native derleme:** `.ak` kaynak dosyaları KADİR IR üzerinden Cranelift (`0.139.0`) ve Rust tabanlı C ABI Runtime ile yerel çalıştırılabilir dosyalara derlenir.
- **Kendi IR ve Runtime mimarisi:** Bellek yönetimi, referans sayımı ve yazma anında kopyalama (RC + COW) değer semantiğiyle deterministik olarak yürütülür.
- **Genel amaçlı yaklaşım:** Küçük betiklerden kayıt türlerine, ağ servislerine, veritabanlarına, masaüstü arayüzlerine ve 2D oyunlara kadar uzanan bir altyapı sunar.

---

## KADİR Nasıl Görünür?

Aşağıdaki örneklerin tamamı `kadir` 0.1.0 derleyicisiyle doğrudan derlenip çalıştırılarak doğrulanmıştır.

### Değişkenler ve Metin Yerleştirme

Değerler `olsun.` ile tanımlanır, `de.` ile ekrana yazdırılır; süslü parantezler değişkenleri doğrudan metin içine yerleştirir.

```text
isim "Kadir" olsun.
yaş 25 olsun.

"Merhaba {isim}, yaşın {yaş}." de.
```

### Koşullar

Soru ekleri katı ünlü uyumuna (`mı / mi / mu / mü`) uyar; bloklar `öyleyse:` / `değilse:` ile açılır ve `tamamdır.` ile kapanır.

```text
yaş 20 olsun.

yaş 18'den büyük mü? öyleyse:
    "Girebilirsin!" de.
değilse:
    "Giremezsin!" de.
tamamdır.
```

### Döngüler

Belirli tekrar (`kere şunu yap:`) ve koşullu tekrar (`olduğu sürece şunu yap:`) yapıları `döngüden çık.` ve `sonrakine geç.` komutlarını destekler.

```text
5 kere şunu yap:
    "Merhaba dünya!" de.
tamamdır.
```

### İşler (Fonksiyonlar)

İşler açık parametre adları alır, deterministik sonuç döndürür, özyineleme ve monomorphization destekler.

```text
topla diye bir iş oluştur:
    birinci ve ikinci sayıları al.
    birinci + ikinci sonucunu geri ver.
tamamdır.

topla işini 10 ve 20 ile yap, sonucu toplam olarak aklında tut.
toplam de.
```

---

## Neden KADİR?

### Türkçe Sözdizimi ve Morfoloji Motoru
Her cümle kalıbı tek bir kesin AST düğümüne karşılık gelir. Ayrıştırma sonrası `kadir-morphology`, `sayıyı`, `listenin`, `kişinin yaşı` gibi ekleri katı ünlü uyumu ve Unicode NFC normalizasyonuyla çözer.

### Native Derleyici
`kadir`, `.ak` dosyalarını `kadir-ir` ve Cranelift üzerinden `libkadir_runtime.a` ile bağlanan bağımsız Linux x86-64 ELF programlarına dönüştürür; çalışma anında Python veya sanal makine gerektirmez.

### Değişkenler, Veri Tipleri, Listeler ve Sözlükler
Tam sayılar, ondalıklı sayılar (ekranda Türkçe virgül gösterimiyle), mantıksal değerler, Unicode grafem kümesi tabanlı metinler, listeler ve ekleme sırasını koruyan sözlükler RC + COW değer semantiğiyle sunulur.

### Fonksiyonlar, Özyineleme ve Kullanıcı Tanımlı Türler
Adlandırılmış işler (`iş`), derinlik korumalı özyineleme, iç içe alanlara sahip kullanıcı tanımlı kayıtlar (`tür tanımla` / `oluştur`) ve çok dosyalı modüller (`kütüphanesini kullan.` / `dışarıya aç.`) desteklenir.

### Dosya İşlemleri, JSON, HTTP, WebSocket ve SQLite
Atomik dosya okuma/yazma, JSON işleme, HTTPS istemcisi (`reqwest`), HTTP sunucusu (`axum`), WebSocket ve `sqlx` (`0.9.1`, gömülü SQLite `3.54.1`) tabanlı SQLite desteği sunar. SQL sorgularında kullanıcı verileri her zaman `?` yer tutucuları ve `parametreleriyle` bağlanmalıdır.

### Grafik Arayüzü ve 2D Oyun Altyapısı *(Linux'ta doğrulandı; ek arka uçlar deneysel)*
`eframe`/`egui` tabanlı masaüstü pencere arayüzü ile klavye/fare girişi, çarpışma denetimi ve ses destekli 2D oyun döngüsü içerir. Canlı `raylib` derlemesi ve Godot 4 GDExtension doğrulaması henüz deneyseldir.

### Yerel Paket Yöneticisi *(Çevrimdışı ve yerel TLS doğrulandı; merkezi depo henüz canlı değil)*
`kadir.toml`, `kadir.lock`, deterministik SemVer 2.0 çözücü, `.tar.gz` arşiv doğrulama, SHA-256 ağaç özeti ve Ed25519 imzalı indeks desteği içerir. Kamuya açık merkezi üretim paketi deposu henüz kurulmamıştır.

---

## Kurulum

### Hazır Dağıtım Paketi (Linux x86-64)

Resmî `0.1.0` sürümünü [GitHub Releases](https://github.com/kadir-language/kadir/releases/tag/v0.1.0) sayfasından indirip doğrulayın:

```bash
curl -LO https://github.com/kadir-language/kadir/releases/download/v0.1.0/kadir-0.1.0-x86_64-unknown-linux-gnu.tar.gz
curl -LO https://github.com/kadir-language/kadir/releases/download/v0.1.0/kadir-0.1.0-x86_64-unknown-linux-gnu.tar.gz.sha256

sha256sum -c kadir-0.1.0-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf kadir-0.1.0-x86_64-unknown-linux-gnu.tar.gz
cd kadir-0.1.0-x86_64-unknown-linux-gnu
./install.sh
```

`install.sh`, `kadir` ikilisini ve `libkadir_runtime.a` kitaplığını `~/.local/share/kadir/bin` altına kurar ve `~/.local/bin/kadir` bağlantısını oluşturur. `~/.local/bin` dizininin `PATH` içinde olduğundan emin olun:

```bash
export PATH="$HOME/.local/bin:$PATH"
kadir --version
```

### Kaynak Koddan Derleme

Rust `1.100.1` (edition `2024`) ve bir C bağlayıcısı (`cc` / `gcc`) gerektirir:

```bash
git clone https://github.com/kadir-language/kadir.git
cd kadir
cargo build --workspace --release --locked
./target/release/kadir --version
```

---

## İlk Programını Çalıştır

1. `merhaba.ak` adlı bir dosya oluşturun:

```text
"Merhaba dünya!" de.
```

2. Yerel çalıştırılabilir programa derleyip çalıştırın:

```bash
kadir derle merhaba.ak -o merhaba
./merhaba
```

Veya tek adımda derleyip çalıştırın:

```bash
kadir çalıştır merhaba.ak
```

---

## Proje Örnekleri

[`examples/`](examples) klasöründeki gerçek örnekleri inceleyebilirsiniz:

- [İlk Program](examples/merhaba.ak) — Tek Türkçe cümleyle yerel çıktı üretimi.
- [Döngüler](examples/donguler.ak) — Sabit ve koşullu döngüler, `döngüden çık.` ve `sonrakine geç.`.
- [Listeler](examples/listeler.ak) — Liste işlemleri, Türkçe sıralama ve değer semantiği.
- [İşler (Fonksiyonlar)](examples/isler.ak) — İş tanımlama, sayısal çokbiçimlilik ve özyineleme.
- [Kayıtlar](examples/kayitlar.ak) — İç içe kullanıcı tanımlı türler ve iyelik ekleri.
- [Dosya İşlemleri](examples/dosyalar.ak) — Dosya açma/kapama ayrıntısı olmadan okuma ve yazma.
- [Veritabanı (SQLite)](examples/veritabani.ak) — Parametreli SQLite sorguları ve tablo oluşturma.
- [Modüler Programlama](examples/modul_proje/ana.ak) — Çok dosyalı projede dışa aktarılan iş ve kayıtlar.
- [2D Oyun](examples/oyun_ilk.ak) — Hareket, çarpışma ve puan içeren oynanabilir 2D oyun döngüsü.

---

## Platform Desteği

| Hedef | Durum | Açıklama |
|---|---|---|
| **Linux x86-64** | **Resmî Doğrulanmış** | Native ELF derleme, yürütme ve sızıntısız `0.1.0` sürümü doğrulandı. |
| **Windows** | Deneysel | COFF nesne dosyası ve şablon üretimi; gerçek Windows ortamında doğrulanmadı. |
| **macOS** | Deneysel | Mach-O nesne dosyası üretimi; gerçek macOS ortamında doğrulanmadı. |
| **Android / iOS** | Deneysel | ARM64 nesne dosyası ve proje şablonları; cihaz paketi doğrulanmadı. |
| **WebAssembly** | Deneysel | Temel yapılar için `wasm-encoder` çıktısı mevcut; kayıtlar doğrulanmadı. |

---

## Dokümantasyon

### Dil Öğrenme ve Sözdizimi
- [Dil Kılavuzu](docs/LANGUAGE-GUIDE.md) — KADİR söz dizimi ve standart yeteneklerin tam özeti.
- [Gramer Belgesi](docs/GRAMMAR.md) — Cümle kalıpları, blok kuralları ve ayrılmış sözcükler.
- [Türkçe Morfoloji](docs/TURKISH-MORPHOLOGY.md) — Ek çözümleme, ünlü uyumu ve ses olayları.
- [Vizyon](docs/VISION.md) — Tasarım felsefesi ve temel ilkeler.

### Tür Sistemi, Derleyici ve Runtime
- [Tür Sistemi](docs/TYPE-SYSTEM.md) — Statik tipleme, tip çıkarımı ve kapsam kuralları.
- [Derleyici Mimarisi](docs/COMPILER-ARCHITECTURE.md) — `.ak` kaynağından IR ve Cranelift'e giden boru hattı.
- [Runtime ve C ABI](docs/RUNTIME.md) — Rust çalışma zamanı kitaplığı ve C ABI sınırı.
- [Bellek Modeli](docs/MEMORY-MODEL.md) — Referans sayımı ve yazma anında kopyalama semantiği.

### Platformlar ve Yol Haritası
- [Platform Hedefleri](docs/PLATFORM-TARGETS.md) — Çapraz derleme ve SDK kısıtlamaları.
- [Yol Haritası](docs/ROADMAP.md) — Tamamlanan aşamalar ve gelecek hedefler.
- [Teknik Kararlar](docs/DECISIONS.md) — Mühendislik karar kayıtları.

---

## Katkı ve Lisans

Katkılar, hata bildirimleri ve öneriler için [kadir-language/kadir](https://github.com/kadir-language/kadir) deposundaki [GitHub Issues](https://github.com/kadir-language/kadir/issues) sayfasını kullanabilirsiniz.

KADİR, **MIT OR Apache-2.0** çift lisansı altında sunulmaktadır. Ayrıntılar için [LICENSE](LICENSE), [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) ve [CHANGELOG.md](CHANGELOG.md) dosyalarına bakınız.
