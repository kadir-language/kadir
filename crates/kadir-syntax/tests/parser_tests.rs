//! Parser kabul, ret, belirsizlik ve panik-yok (fuzz) testleri.

use kadir_syntax::ast::*;
use kadir_syntax::parse;

fn ok(src: &str) -> Program {
    let r = parse(src);
    assert!(
        !r.has_errors(),
        "beklenmeyen hata ({src}): {:?}",
        r.diagnostics
    );
    r.program
}

fn err_code(src: &str, code: &str) {
    let r = parse(src);
    assert!(r.has_errors(), "hata bekleniyordu ({src})");
    assert!(
        r.diagnostics.iter().any(|d| d.code == code),
        "beklenen kod {code}, gelenler: {:?}",
        r.diagnostics
            .iter()
            .map(|d| (d.code, &d.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn kabul_temel_kalıplar() {
    let p = ok(r#"
        yaş 20 olsun.
        yaş artık 21 olsun.
        oyuncu1, 10 + 2 * 3 olsun.
        yaş 18'den büyük mü? öyleyse:
            "Girebilirsin!" de.
        yoksa yaş en az 13 mü? öyleyse:
            "Ailenle" de.
        değilse:
            "Küçük" de.
        tamamdır.
    "#);
    assert_eq!(p.stmts.len(), 4);
}

#[test]
fn kabul_mantiksal_ve_parantez() {
    ok("yaş 18'den büyük ve yaş 65'ten küçük mü? öyleyse: \"ok\" de. tamamdır.");
    ok("(yaş 18'den büyük veya yaş 5'e eşit) ve aktif doğru mu? öyleyse: \"ok\" de. tamamdır.");
    ok("yaş (a + b)'den büyük mü? öyleyse: \"ok\" de. tamamdır.");
}

#[test]
fn ret_soru_eki_uyumu_zorunlu() {
    err_code("yaş 18'den büyük mi? öyleyse: \"x\" de. tamamdır.", "K0223");
    err_code("yaş 18'e eşit mu? öyleyse: \"x\" de. tamamdır.", "K0223");
    err_code("yaş en az 5 mı? öyleyse: \"x\" de. tamamdır.", "K0223");
}

#[test]
fn ret_ek_uyumu_ve_hal() {
    err_code("yaş 18'dan büyük mü? öyleyse: \"x\" de. tamamdır.", "K0234");
    err_code("yaş 18'e büyük mü? öyleyse: \"x\" de. tamamdır.", "K0235");
    err_code("yaş 18'den eşit mi? öyleyse: \"x\" de. tamamdır.", "K0235");
}

#[test]
fn ret_belirsiz_veya_gecersiz_kalip() {
    err_code(
        "yaş 18'den büyük mü ve küçük mü? öyleyse: \"x\" de. tamamdır.",
        "K0230",
    );
    err_code("olsun 5 olsun.", "K0206");
    err_code("de 5 olsun.", "K0206");
    err_code("yaş 20", "K0202");
    err_code("tamamdır.", "K0201");
    err_code("yaş 18'den büyük mü? öyleyse: \"x\" de.", "K0216");
    err_code(
        "yaş 18'den büyük mü? öyleyse: \"x\" de. değilse: \"y\" de. değilse: \"z\" de. tamamdır.",
        "K0214",
    );
    err_code(
        "yoksa yaş 5'ten büyük mü? öyleyse: \"x\" de. tamamdır.",
        "K0201",
    );
}

#[test]
fn coklu_hata_kurtarma() {
    let r = parse("x = 5.\ny 3,5 olsun.\nz 10 olsun.");
    assert!(r.diagnostics.len() >= 2);
    assert!(!r.program.stmts.is_empty());
}

#[test]
fn fuzz_rastgele_girdide_panik_yok() {
    // Deterministik LCG ile üretilmiş bozuk Türkçe/ASCII girdiler
    let alphabet: Vec<char> = "abcçdefgğhıijklmnoöprsştuüvyzİI0123456789 .,?:()'\"+-*/%=#\n\t"
        .chars()
        .collect();
    let mut seed: u64 = 0x5A17_CAFE_1234_5678;
    for case in 0..300 {
        let len = (case % 80) + 1;
        let mut s = String::new();
        for _ in 0..len {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let idx = ((seed >> 32) as usize) % alphabet.len();
            s.push(alphabet[idx]);
        }
        let _ = parse(&s);
    }
}

#[test]
fn kabul_asama2_donguler_artirma_ve_metin_yerlestirme() {
    let p = ok(r#"
        sayı 1 olsun.
        5 kere şunu yap:
            "Değer: {sayı}" de.
            sayıyı 1 artır.
            sayı 3'e eşit mi? öyleyse:
                sonrakine geç.
            tamamdır.
        tamamdır.

        sayı 10'dan küçük olduğu sürece şunu yap:
            sayıyı 2 azalt.
            sayı 6'dan büyük mü? öyleyse:
                döngüden çık.
            tamamdır.
        tamamdır.
    "#);
    assert_eq!(p.stmts.len(), 3);
}

#[test]
fn ret_asama2_gecersiz_kalip_ve_metin_hatalari() {
    err_code("yaşı artır.", "K0242");
    err_code("sayıyı azalt.", "K0242");
    err_code("kere şunu yap: \"x\" de. tamamdır.", "K0243");
    err_code(
        "sayı 10'dan küçük sürece şunu yap: \"x\" de. tamamdır.",
        "K0245",
    );
    err_code("olduğu sürece şunu yap: \"x\" de. tamamdır.", "K0244");
    err_code("\"Merhaba {}\" de.", "K0107");
    err_code("\"Merhaba {a{b}}\" de.", "K0106");
    err_code("\"Merhaba {isim\" de.", "K0105");
    err_code("\"Merhaba {a + b}\" de.", "K0108");
}

#[test]
fn is_sozdizimi_20_ornek_belirsizliksiz_dogrulama() {
    // 0, 1, 2, 3, 4 parametre; sonuçlu/sonuçsuz; ifade/parantezli argüman; özyineleme
    ok(r#"
        selamla diye bir iş oluştur:
            "Merhaba" de.
        tamamdır.
        selamla işini yap.

        kare diye bir iş oluştur:
            x sayıyı al.
            x * x sonucunu geri ver.
        tamamdır.
        kare işini 5 ile yap, sonucu k1 olarak aklında tut.
        kare işini (2 + 3) ile yap, sonucu k2 olarak aklında tut.

        topla diye bir iş oluştur:
            birinci ve ikinci sayıları al.
            birinci + ikinci sonucunu geri ver.
        tamamdır.
        topla işini 10 ve 20 ile yap, sonucu t1 olarak aklında tut.
        topla işini 1.5 ve 2.5 ile yap, sonucu t2 olarak aklında tut.
        topla işini (a + 1) ve (b * 2) ile yap, sonucu t3 olarak aklında tut.

        uc_topla diye bir iş oluştur:
            a, b ve c sayıları al.
            a + b + c sonucunu geri ver.
        tamamdır.
        uc_topla işini 1 ve 2 ve 3 ile yap, sonucu t4 olarak aklında tut.

        dort_topla diye bir iş oluştur:
            a, b, c ve d değerleri al.
            a + b + c + d sonucunu geri ver.
        tamamdır.
        dort_topla işini 1 ve 2 ve 3 ve 4 ile yap, sonucu t5 olarak aklında tut.

        yaz_liste diye bir iş oluştur:
            l listeyi al.
            l de.
            işten çık.
        tamamdır.
        yaz_liste işini [1, 2, 3] ile yap.

        faktoriyel diye bir iş oluştur:
            n sayıyı al.
            n 1'den küçük veya n 1'e eşit mi? öyleyse:
                1 sonucunu geri ver.
            tamamdır.
            faktoriyel işini (n - 1) ile yap, sonucu alt olarak aklında tut.
            n * alt sonucunu geri ver.
        tamamdır.
        faktoriyel işini 5 ile yap, sonucu f5 olarak aklında tut.

        mantik_is diye bir iş oluştur:
            a ve b değerleri al.
            a doğru ve b yanlış mı? öyleyse:
                1 sonucunu geri ver.
            tamamdır.
            0 sonucunu geri ver.
        tamamdır.
        mantik_is işini (x 5'ten büyük) ve (y 10'dan küçük) ile yap, sonucu m1 olarak aklında tut.
    "#);

    // Negatifler (belirsizlik/yanlış biçim)
    err_code("f diye bir iş oluştur: x sayıları al. tamamdır.", "K0260");
    err_code(
        "f diye bir iş oluştur: x ve y sayıyı al. tamamdır.",
        "K0260",
    );
    err_code(
        "f diye bir iş oluştur: x ve x sayıları al. tamamdır.",
        "K0261",
    );
    err_code("f işini 10 yap.", "K0262");
    err_code("f işini ile yap.", "K0262");
}

#[test]
fn esle_desen_ayristirma_ve_hatalar() {
    ok(r#"
        şekil eşle:
            Şekil::Nokta =>
                "nokta" de.
            Şekil::Daire(r) =>
                r de.
            Şekil::Dikdörtgen(genişlik: g, yükseklik: y) =>
                alan g * y olsun.
                alan de.
            Şekil::Renkli(Renk::Rgb(k, y, m), etiket) =>
                etiket de.
            _ =>
                "diğer" de.
        tamamdır.
    "#);

    err_code("x eşle:\n    Şekil::Nokta\ntamamdır.", "K0299");
    err_code("x eşle:\ntamamdır.", "K0299");
    err_code(
        "x eşle:\n    Şekil::Nokta() => \"a\" de.\ntamamdır.",
        "K0299",
    );
    err_code("x eşle:\n    Şekil::Nokta =>\ntamamdır.", "K0299");
}

#[test]
fn secenek_ve_sonuc_ayristirma() {
    ok(r#"
        s1 Seçenek::Var(42) olsun.
        s2 Seçenek[tam sayı]::Yok olsun.
        r1 Sonuç[tam sayı, metin]::Başarılı(10) olsun.
        r2 Sonuç[Seçenek[tam sayı], metin]::Başarısız("hata") olsun.

        s1 eşle:
            Seçenek::Var(x) =>
                x de.
            Seçenek::Yok =>
                "yok" de.
        tamamdır.

        r1 eşle:
            Sonuç[tam sayı, metin]::Başarılı(d) =>
                d de.
            Sonuç::Başarısız(h) =>
                h de.
        tamamdır.
    "#);
}

#[test]
fn kapama_ve_yuksek_dereceli_is_ayristirma() {
    ok(r#"
        iki_katı bir iş olarak x sayısını alıp x * 2 sonucunu veren iş olsun.
        kısa (x alıp x + 1) olsun.
        ikili bir iş olarak a ve b sayısını alıp:
            toplam a + b olsun.
            toplam sonucunu geri ver.
        tamamdır.

        topla diye bir iş oluştur: a ve b sayıları al. a + b sonucunu geri ver. tamamdır.
        İşleyici diye bir tür tanımla:
            f (tam sayı, tam sayı -> tam sayı) türünde olsun.
        tamamdır.
        uygula diye bir iş oluştur: f, a ve b değerleri al.
            f işini a ve b ile yap, sonucu s olarak aklında tut.
            s sonucunu geri ver.
        tamamdır.
        yazıcı bir iş olarak x sayısını alıp:
            x de.
        tamamdır.

        sayılar [1, 2, 3, 4] olsun.
        sayılar'ı (x alıp x 2'den büyük) ile süz, sonucu büyükler olarak aklında tut.
        sayılar'ı (x alıp x * 10) ile dönüştür, sonucu onluklar olarak aklında tut.
        sayılar'ı 0 başlangıcıyla topla işi ile katla, sonucu toplam olarak aklında tut.
    "#);

    err_code("f (x alıp) olsun.", "K0237");
    err_code("f bir iş olarak x sayısını alıp tamamdır.", "K0205");
}

#[test]
fn asama12f_a_genel_turler_ayristirma() {
    ok(r#"
        Kutu[T] diye bir tür tanımla:
            değer T türünde olsun.
            etiket metin türünde olsun.
        tamamdır.

        Çift[A, B] diye bir tür tanımla:
            ilk A türünde olsun.
            ikinci B türünde olsun.
        tamamdır.

        durum BağlıListe[T]:
            BoşHal
            Düğüm(değer: T, sonraki: BağlıListe[T])
        tamamdır.

        k1 diye bir Kutu[tam sayı] oluştur:
            değer 42 olsun.
            etiket "sayı" olsun.
        tamamdır.

        k2 diye bir Kutu oluştur:
            değer "merhaba" olsun.
            etiket "yazı" olsun.
        tamamdır.
    "#);

    err_code(
        "Kutu[T, T] diye bir tür tanımla:\n    x T türünde olsun.\ntamamdır.",
        "K0261",
    );
}

#[test]
fn asama12f_b_genel_isler_ayristirma() {
    ok(r#"
        kutula[T] diye bir iş oluştur:
            x T değeri al.
            k diye bir Kutu[T] oluştur:
                değer x olsun.
                etiket "oto" olsun.
            tamamdır.
            k sonucunu geri ver.
        tamamdır.

        çiftle[A, B] diye bir iş oluştur:
            a A değeri ve b B değeri al.
            a sonucunu geri ver.
        tamamdır.

        kopyala_liste[T] diye bir iş oluştur:
            girdi T listesi al.
            girdi'yi (öğe alıp öğe) ile dönüştür, sonucu yeni_liste olarak aklında tut.
            yeni_liste sonucunu geri ver.
        tamamdır.

        uygula_genel[T, U] diye bir iş oluştur:
            f (T -> U) değeri ve x T değeri al.
            f işini x ile yap, sonucu s olarak aklında tut.
            s sonucunu geri ver.
        tamamdır.

        kutula işini 42 ile yap, sonucu k1 olarak aklında tut.
        boş_kutu[tam sayı] işini yap, sonucu k2 olarak aklında tut.
        f1 kutula[tam sayı] işi olsun.
    "#);

    err_code(
        "kotu[T, T] diye bir iş oluştur:\n    1 sonucunu geri ver.\ntamamdır.",
        "K0261",
    );
}
