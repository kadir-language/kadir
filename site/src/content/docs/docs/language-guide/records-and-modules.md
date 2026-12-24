---
title: "Records & Modules"
description: "User-defined records, nested fields, and multi-file modules."
---

```kadir title="kayitlar.ak"
kişi diye bir tür tanımla:
    ad metin türünde olsun.
    yaş tam sayı türünde olsun.
tamamdır.

kadir diye bir kişi oluştur:
    adı "Kadir" olsun.
    yaşı 25 olsun.
tamamdır.

kadir'in yaşı artık 26 olsun.
kadir'in adını de.
```

Modules export symbols with `dışarıya aç.` and import local files via `modul kütüphanesini ad olarak kullan.`.

## Enums & Algebraic Data Types (`durum`)

```kadir title="durumlar.ak"
durum Şekil:
    Nokta
    Daire(yarıçap: ondalıklı sayı)
    Dikdörtgen(genişlik: ondalıklı sayı, yükseklik: ondalıklı sayı)
tamamdır.

s1 Şekil::Daire(yarıçap: 2.5) olsun.
s2 Şekil::Dikdörtgen(3.0, 4.0) olsun.
s3 Şekil::Nokta olsun.

s4 diye bir Şekil'in Daire durumunu oluştur:
    yarıçap'ı 5.0 olsun.
tamamdır.
```

Enums support parameterless and payload-carrying variants, nested enums, record fields, lists/dicts, structural equality, and module exports (`Şekil türünü dışarıya aç.`).

## Pattern Matching (`eşle`)

```kadir title="esleme.ak"
şekil eşle:
    Şekil::Nokta =>
        "Point" de.
    Şekil::Daire(r) =>
        r de.
    Şekil::Dikdörtgen(genişlik: g, yükseklik: y) =>
        g * y de.
    _ =>
        "Other" de.
tamamdır.
```

The compiler enforces **exhaustiveness** and **reachability** at compile time, reporting missing variants by name and rejecting unreachable arms. Each arm has an isolated lexical scope with deterministic RC + COW cleanup.

## `Seçenek[T]` and `Sonuç[T, H]`

```kadir title="secenek_sonuc.ak"
s1 Seçenek::Var(42) olsun.
s2 Seçenek[tam sayı]::Yok olsun.
r1 Sonuç[tam sayı, metin]::Başarılı(100) olsun.

s1 eşle:
    Seçenek::Var(x) =>
        x de.
    Seçenek::Yok =>
        0 de.
tamamdır.
```

`Seçenek[T]` (`Var`, `Yok`) and `Sonuç[T, H]` (`Başarılı`, `Başarısız`) are monomorphized into concrete `durum` types and checked exhaustively by `eşle`.

## User-Defined Generic Types (Stage 12F-A)

```kadir title="genel_turler.ak"
Kutu[T] diye bir tür tanımla:
    değer T türünde olsun.
    etiket metin türünde olsun.
tamamdır.

durum BağlıListe[T]:
    ListeBos
    Dugum(deger: T, sonraki: BağlıListe[T])
tamamdır.

k1 diye bir Kutu oluştur:
    değer 42 olsun.
    etiket "sayı" olsun.
tamamdır.

bl BağlıListe[tam sayı]::Dugum(10, BağlıListe[tam sayı]::ListeBos) olsun.
```

Parametric records (`tür[T]`) and enums (`durum[T]`), multi-parameter types (`Çift[A, B]`), nested `Applied` fields, field-based type inference, and finite recursive ADTs (`BağlıListe[T]`) are monomorphized into concrete RC+COW types with zero runtime ABI changes.
