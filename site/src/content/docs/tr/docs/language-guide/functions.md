---
title: "Fonksiyonlar ve Özyineleme"
description: "İş tanımlama, parametreler, değer döndürme ve özyineleme."
---

İşler (`iş`) adlandırılmış parametreler alır ve `sonucunu geri ver.` ile değer döndürür.

```kadir title="isler.ak"
topla diye bir iş oluştur:
    birinci ve ikinci sayıları al.
    birinci + ikinci sonucunu geri ver.
tamamdır.

topla işini 10 ve 20 ile yap, sonucu toplam olarak aklında tut.
toplam de.
```

Özyinelemeli çağrılar derinlik koruması ve derleme zamanı monomorphization ile desteklenir.

## Kapamalar (Closure) ve Yüksek Dereceli İşler (Aşama 12E)

Anonim işler dış kapsamdaki değişkenleri **değerle** yakalar (kapama içinde salt okunurdur; dışarıdaki sonraki güncellemeler yakalanan kopyayı değiştirmez) ve isimli işler `AD işi` biçiminde birinci sınıf değer olarak aktarılabilir.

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

- **Biçimler:** tek satırlı (`bir iş olarak ... alıp ... sonucunu veren iş`), kısa (`(x alıp ...)`), çok satırlı (`AD bir iş olarak ... alıp: ... tamamdır.`) ve isimli iş referansı (`AD işi`).
- **Eager koleksiyon işlemleri:** `süz`, `dönüştür` ve `katla` girdi listesini değiştirmeden yeni sonuç üretir.

## Genel İşler (Aşama 12F-B)

İşler açık tür parametreleri (`[T]`, `[A, B]`) ve türlü genel parametreler (`x T değeri`, `girdi T listesi`, `f (T -> U)`) alabilir; çağrı noktasında tür çıkarımı yapılır veya açık tür argümanı (`bos_secenek[tam sayı]`) verilir.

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
