---
title: "Functions & Recursion"
description: "Defining functions (iş), parameters, return values, and recursion."
---

Functions (`iş`) take named parameters and return values via `sonucunu geri ver.`.

```kadir title="isler.ak"
topla diye bir iş oluştur:
    birinci ve ikinci sayıları al.
    birinci + ikinci sonucunu geri ver.
tamamdır.

topla işini 10 ve 20 ile yap, sonucu toplam olarak aklında tut.
toplam de.
```

Recursive functions are supported with built-in recursion depth protection and compile-time monomorphization.

## Closures & Higher-Order Functions (Stage 12E)

Anonymous closures capture outer variables **by value** (read-only inside the closure; later outer updates do not mutate the captured copy) and named functions can be passed as first-class values with `AD işi`.

```kadir title="kapamalar.ak"
değişken çarpan 3 olsun.
üç_katı bir iş olarak x tam sayı alıp x * çarpan sonucunu veren iş olsun.
çarpan artık 99 olsun.

üç_katı işini 4 ile yap, sonucu son1 olarak aklında tut.
son1 de.

sayılar [1, 2, 3, 4, 5] olsun.
sayılar'ı (x alıp x 2'den büyük) ile süz, sonucu büyükler olarak aklında tut.
büyükler'i (x alıp x * 10) ile dönüştür, sonucu onluklar olarak aklında tut.
onluklar'ı 0 başlangıcıyla topla işi ile katla, sonucu toplam olarak aklında tut.
```

- **Forms:** single-line (`bir iş olarak ... alıp ... sonucunu veren iş`), short (`(x alıp ...)`), multi-line (`AD bir iş olarak ... alıp: ... tamamdır.`), and named function reference (`AD işi`).
- **Eager collection pipelines:** `süz` (filter), `dönüştür` (map), and `katla` (fold) produce new collections without mutating the input list.

## Generic Functions (Stage 12F-B)

Functions can declare explicit type parameters (`[T]`, `[A, B]`), typed generic parameters (`x T değeri`, `girdi T listesi`, `f (T -> U)`), and infer type arguments at call sites or accept explicit type arguments (`bos_secenek[tam sayı]`).

```kadir title="genel_isler.ak"
kutula[T] diye bir iş oluştur:
    x T değeri al.
    k diye bir Kutu[T] oluştur:
        değer x olsun.
        etiket "oto" olsun.
    tamamdır.
    k sonucunu geri ver.
tamamdır.

kutula işini 42 ile yap, sonucu k1 olarak aklında tut.
f_kutu kutula[tam sayı] işi olsun.
```
