//! Anlam ve tip denetimi testleri.

use kadir_diagnostics::SourceMap;
use kadir_sema::{Ty, check};
use kadir_syntax::parse;

fn sema_ok(src: &str) -> kadir_sema::CheckResult {
    let sm = SourceMap::new("test.ak", src);
    let p = parse(&sm.text);
    assert!(!p.has_errors(), "parser hatası: {:?}", p.diagnostics);
    let c = check(&p.program, &sm);
    assert!(!c.has_errors(), "sema hatası: {:?}", c.diagnostics);
    c
}

fn sema_err(src: &str, code: &str) {
    let sm = SourceMap::new("test.ak", src);
    let p = parse(&sm.text);
    assert!(!p.has_errors(), "parser hatası: {:?}", p.diagnostics);
    let c = check(&p.program, &sm);
    assert!(c.has_errors(), "sema hatası bekleniyordu: {src}");
    assert!(
        c.diagnostics.iter().any(|d| d.code == code),
        "beklenen {code}, gelen: {:?}",
        c.diagnostics
            .iter()
            .map(|d| (d.code, &d.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn olsun_ve_artik_ayrimi() {
    sema_ok("yaş 20 olsun. yaş artık 21 olsun.");
    sema_err("yaş 20 olsun. yaş 21 olsun.", "K0303");
    sema_err("yaş artık 21 olsun.", "K0302");
}

#[test]
fn yazim_hatasinda_yakin_ad_onerisi() {
    let sm = SourceMap::new("test.ak", "yaş 20 olsun. yaaş artık 21 olsun.");
    let p = parse(&sm.text);
    let c = check(&p.program, &sm);
    assert!(
        c.diagnostics
            .iter()
            .any(|d| d.code == "K0302" && d.help.as_deref().is_some_and(|h| h.contains("yaş")))
    );
}

#[test]
fn turkce_buyuk_kucuk_harf_ve_ayni_degisken() {
    sema_ok("isim \"Kadir\" olsun. İSİM de.");
    sema_ok("isim \"Kadir\" olsun. ISIM 1 olsun. isim de. ısım de.");
    sema_err("isim \"Kadir\" olsun. İSİM \"Ali\" olsun.", "K0303");
}

#[test]
fn kapsam_ve_golgeleme_yasagi() {
    sema_err(
        "x 1 olsun. x 0'dan büyük mü? öyleyse: x 2 olsun. tamamdır.",
        "K0303",
    );
    sema_err(
        "doğru doğru mu? öyleyse: y 1 olsun. tamamdır. y de.",
        "K0301",
    ); // y bloğa özel
    // İlk dalda biten y başka bir yerde yeniden tanımlanabilir
    sema_ok("doğru doğru mu? öyleyse: y 1 olsun. tamamdır. y 2 olsun.");
}

#[test]
fn bolme_ve_tip_kurallari() {
    let c = sema_ok("a 30 olsun. b 20 olsun. r, a / b olsun.");
    assert_eq!(c.program.vars[2].ty, Ty::Ondalik);
    sema_err("a 1.5 olsun. b, a // 2 olsun.", "K0319");
    sema_err("a 20 olsun. a artık 20.5 olsun.", "K0310");
    sema_err("a, \"merhaba\" + 5 olsun.", "K0318");
}

#[test]
fn asama2_dongu_kontrol_ve_tur_denetimi() {
    sema_ok(
        "sayı 1 olsun. 5 kere şunu yap: sayı 2'ye eşit mi? öyleyse: sonrakine geç. tamamdır. sayı 4'e eşit mi? öyleyse: döngüden çık. tamamdır. tamamdır.",
    );
    sema_err("döngüden çık.", "K0321");
    sema_err("sonrakine geç.", "K0321");
    sema_err("doğru doğru mu? öyleyse: döngüden çık. tamamdır.", "K0321");
    sema_err("\"beş\" kere şunu yap: \"x\" de. tamamdır.", "K0320");
    sema_err("x \"merhaba\" olsun. x 1 artır.", "K0322");
    sema_err("x 10 olsun. x 1.5 artır.", "K0322");
}

#[test]
fn asama2_ek_cozumleme_ve_belirsizlik() {
    sema_ok("sayı 0 olsun. sayıyı 1 artır.");
    sema_ok("kitap 10 olsun. kitabı 2 artır.");
    sema_ok("bakiye 500 olsun. bakiye 100 azalt.");
    sema_ok("sepet 3 olsun. sepet'i 1 artır.");
    sema_err("sepet 3 olsun. sepedi 1 artır.", "K0305");
    sema_err("yaş 10 olsun. yaşı 20 olsun. yaşı 1 artır.", "K0304");
}

#[test]
fn asama2_metin_yerlestirme_ve_kapsam() {
    sema_ok("isim \"Kadir\" olsun. yaş 20 olsun. \"Merhaba {isim}, yaşın {yaş}.\" de.");
    sema_err("\"Merhaba {kim}.\" de.", "K0300");
    sema_err(
        "1 kere şunu yap: iç 5 olsun. tamamdır. \"{iç}\" de.",
        "K0301",
    );
}

#[test]
fn asama3_sozluk_ve_sonsuz_tur_engeli() {
    sema_ok("puanlar boş sözlük olsun. puanlar[\"Ahmet\"] 90 olsun. puanlar[\"Ahmet\"] de.");
    sema_err("d boş sözlük olsun. d[1.5] 10 olsun.", "K0331");
    sema_err("l boş liste olsun. l'ye l ekle.", "K0327");
}

#[test]
fn asama3_isler_kapsam_ve_monomorphization() {
    let c = sema_ok(
        r#"
        topla diye bir iş oluştur:
            birinci ve ikinci sayıları al.
            birinci + ikinci sonucunu geri ver.
        tamamdır.
        topla işini 10 ve 20 ile yap, sonucu t1 olarak aklında tut.
        topla işini 1.5 ve 2.5 ile yap, sonucu t2 olarak aklında tut.
    "#,
    );
    assert_eq!(c.program.funcs.len(), 2);

    // Üst düzey değişken iş içinde görünmez
    sema_err(
        "x 5 olsun. f diye bir iş oluştur: x de. tamamdır. f işini yap.",
        "K0300",
    );
    // Parametre sayısı uyuşmazlığı
    sema_err(
        "f diye bir iş oluştur: a ve b sayıları al. a + b sonucunu geri ver. tamamdır. f işini 1 ile yap.",
        "K0345",
    );
    // Değer döndürmeyen işten sonuç alma
    sema_err(
        "f diye bir iş oluştur: \"hi\" de. tamamdır. f işini yap, sonucu s olarak aklında tut.",
        "K0342",
    );
    // Tutarsız dönüş türü
    sema_err(
        "f diye bir iş oluştur: n sayıyı al. n 0'dan büyük mü? öyleyse: 1 sonucunu geri ver. değilse: \"a\" sonucunu geri ver. tamamdır. tamamdır. f işini 1 ile yap.",
        "K0343",
    );
}

#[test]
fn asama8_kayit_turleri_ve_modul_hatalari() {
    // Tekrarlanan alan
    sema_err(
        "kişi diye bir tür tanımla:\n    ad metin türünde olsun.\n    ad tam sayı türünde olsun.\ntamamdır.",
        "K0351",
    );
    // Doğrudan sonsuz boyutlu kayıt
    sema_err(
        "düğüm diye bir tür tanımla:\n    değer tam sayı türünde olsun.\n    sonraki düğüm türünde olsun.\ntamamdır.",
        "K0352",
    );
    // Dolaylı sonsuz boyutlu kayıt (A -> B -> A)
    sema_err(
        "a diye bir tür tanımla:\n    b_alani b türünde olsun.\ntamamdır.\nb diye bir tür tanımla:\n    a_alani a türünde olsun.\ntamamdır.",
        "K0352",
    );
    // Eksik alan
    sema_err(
        "kişi diye bir tür tanımla:\n    ad metin türünde olsun.\n    yaş tam sayı türünde olsun.\ntamamdır.\nk diye bir kişi oluştur:\n    adı \"Ali\" olsun.\ntamamdır.",
        "K0359",
    );
    // Bilinmeyen alan
    sema_err(
        "kişi diye bir tür tanımla:\n    ad metin türünde olsun.\ntamamdır.\nk diye bir kişi oluştur:\n    adı \"Ali\" olsun.\n    boyu 180 olsun.\ntamamdır.",
        "K0357",
    );
    // Hatalı alan türü
    sema_err(
        "kişi diye bir tür tanımla:\n    yaş tam sayı türünde olsun.\ntamamdır.\nk diye bir kişi oluştur:\n    yaşı \"yirmi\" olsun.\ntamamdır.",
        "K0355",
    );
    // İyelik ekinde belirsiz alan (yaş ve yaşı aynı kayıtta)
    sema_err(
        "t diye bir tür tanımla:\n    yaş tam sayı türünde olsun.\n    yaşı metin türünde olsun.\ntamamdır.\nx diye bir t oluştur:\n    yaş 10 olsun.\n    yaşı \"on\" olsun.\ntamamdır.\nx'in yaşını de.",
        "K0356",
    );
    // Liste içinde kendi türü (sonlu işaretçi -> GEÇERLİ)
    let sm = SourceMap::new("<test>", "düğüm diye bir tür tanımla:\n    ad metin türünde olsun.\n    altlar düğüm listesi türünde olsun.\ntamamdır.".to_string());
    let parsed = kadir_syntax::parse(&sm.text);
    assert!(parsed.diagnostics.is_empty());
    let checked = kadir_sema::check(&parsed.program, &sm);
    assert!(!checked.has_errors(), "{:?}", checked.diagnostics);
}

#[test]
fn asama12a_sabit_ve_degisken() {
    // Olumlu: sabit, değişken, eski sözdizimi, çalışma zamanı değeri ve iç içe kapsamlar
    let ok_src = r#"
sabit pi 3.14159 olsun.
değişken yaş 25 olsun.
eski 10 olsun.

artık yaş 26 olsun.
yaş artık 27 olsun.
eskiyi 2 artır.

sabit hesaplanan yaş * 2 olsun.
yaş 20'den büyük mü? öyleyse:
    sabit mesaj "büyük" olsun.
    mesaj de.
tamamdır.
"#;
    let sm = SourceMap::new("<test>", ok_src.to_string());
    let parsed = kadir_syntax::parse(&sm.text);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let checked = kadir_sema::check(&parsed.program, &sm);
    assert!(!checked.has_errors(), "{:?}", checked.diagnostics);

    // Olumsuz: sabit yeniden atama (her iki biçim)
    sema_err("sabit pi 3.14 olsun.\npi artık 3.0 olsun.", "K0365");
    sema_err("sabit pi 3.14 olsun.\nartık pi 3.0 olsun.", "K0365");

    // Olumsuz: sabit artırma ve azaltma (Türkçe ekle)
    sema_err("sabit sınır 10 olsun.\nsınırı 1 artır.", "K0365");
    sema_err("sabit sınır 10 olsun.\nsınırı 1 azalt.", "K0365");

    // Olumsuz: sabit liste mutasyonları
    sema_err("sabit liste [1, 2] olsun.\nlisteye 3 ekle.", "K0365");
    sema_err("sabit liste [1, 2] olsun.\nlisteden 1 çıkar.", "K0365");
    sema_err("sabit liste [2, 1] olsun.\nlisteyi sırala.", "K0365");
    sema_err("sabit liste [1] olsun.\nlisteyi boşalt.", "K0365");
    sema_err("sabit liste [1, 2] olsun.\nliste[0] 5 olsun.", "K0365");

    // Olumsuz: sabit sözlük mutasyonları (ekleme, güncelleme, silme, boşaltma)
    sema_err("sabit soz boş sözlük olsun.\nsoz[\"a\"] 1 olsun.", "K0365");
    sema_err(
        "d boş sözlük olsun.\nd[\"a\"] 1 olsun.\nsabit soz d olsun.\nsoz[\"a\"] 2 olsun.",
        "K0365",
    );
    sema_err(
        "d boş sözlük olsun.\nd[\"a\"] 1 olsun.\nsabit soz d olsun.\nsoz'dan \"a\" çıkar.",
        "K0365",
    );
    sema_err(
        "d boş sözlük olsun.\nd[\"a\"] 1 olsun.\nsabit soz d olsun.\nsoz'u boşalt.",
        "K0365",
    );

    // Olumsuz: sabit kayıt alanı mutasyonu (sözlük alanı dahil)
    sema_err(
        "kişi diye bir tür tanımla:\n    yaş tam sayı türünde olsun.\ntamamdır.\nalt diye bir kişi oluştur:\n    yaşı 10 olsun.\ntamamdır.\nsabit k alt olsun.\nk'nin yaşı artık 20 olsun.",
        "K0365",
    );
    sema_err(
        "d boş sözlük olsun.\nd[\"a\"] 1 olsun.\npoşet diye bir tür tanımla:\n    veri tam sayı -> tam sayı sözlüğü türünde olsun.\ntamamdır.\n# metin -> tam sayı sözlüğü alanı güncelleme engeli\nkutu diye bir tür tanımla:\n    notlar metin -> tam sayı sözlüğü türünde olsun.\ntamamdır.\nk1 diye bir kutu oluştur:\n    notları d olsun.\ntamamdır.\nsabit sk k1 olsun.\nsk'nin notları artık d olsun.",
        "K0365",
    );
}

#[test]
fn asama12b_enum_ve_adt() {
    // Olumlu: parametresiz, tek/çok alanlı, karma türler, iç içe enum, kayıt+enum, koleksiyon ve fonksiyon
    let ok_src = r#"
durum Renk:
    Kırmızı
    Yeşil
    Rgb(r: tam sayı, g: tam sayı, b: tam sayı)
tamamdır.

durum Şekil:
    Nokta
    Daire(yarıçap: ondalıklı sayı)
    Dikdörtgen(genişlik: ondalıklı sayı, yükseklik: ondalıklı sayı)
    Renkli(renk: Renk, etiket: metin)
tamamdır.

çizim diye bir tür tanımla:
    ad metin türünde olsun.
    şekil Şekil türünde olsun.
tamamdır.

s1 Şekil::Daire(yarıçap: 2.5) olsun.
s2 Şekil::Dikdörtgen(3.0, 4.0) olsun.
s3 Şekil::Nokta olsun.
s4 diye bir Şekil'in Renkli durumunu oluştur:
    renk'i Renk::Rgb(r: 255, g: 128, b: 0) olsun.
    etiket'i "güneş" olsun.
tamamdır.
s5 diye bir Şekil'in Nokta durumunu oluştur.

c1_tmp diye bir çizim oluştur:
    adı "test" olsun.
    şekili s1 olsun.
tamamdır.
sabit c1 c1_tmp olsun.

şekiller [s1, s2, s3] olsun.
sözlük boş sözlük olsun.
sözlük["bir"] s1 olsun.

d2 Şekil::Daire(yarıçap: 2.5) olsun.
s1 d2'ye eşit mi? öyleyse:
    "eşit" de.
tamamdır.

kimlik diye bir iş oluştur: x sayıyı al.
    x sonucunu geri ver.
tamamdır.
kimlik işini s4 ile yap, sonucu s6 olarak aklında tut.
"#;
    let sm = SourceMap::new("<test>", ok_src.to_string());
    let parsed = kadir_syntax::parse(&sm.text);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let checked = kadir_sema::check(&parsed.program, &sm);
    assert!(!checked.has_errors(), "{:?}", checked.diagnostics);

    // Olumsuz: yinelemeli durum adı (K0350)
    sema_err(
        "durum A:\n    X\ntamamdır.\ndurum A:\n    Y\ntamamdır.",
        "K0350",
    );
    // Olumsuz: yinelemeli varyant adı (K0371)
    sema_err("durum A:\n    X\n    X\ntamamdır.", "K0371");
    // Olumsuz: yinelemeli alan adı (K0351)
    sema_err(
        "durum A:\n    X(a: tam sayı, a: tam sayı)\ntamamdır.",
        "K0351",
    );
    // Olumsuz: tanımsız durum (K0372)
    sema_err("x Bilinmeyen::Bir olsun.", "K0372");
    // Olumsuz: tanımsız varyant (K0373)
    sema_err("durum A:\n    X\ntamamdır.\nx A::Y olsun.", "K0373");
    // Olumsuz: eksik alan (K0359)
    sema_err(
        "durum A:\n    X(a: tam sayı, b: metin)\ntamamdır.\nx A::X(a: 1) olsun.",
        "K0359",
    );
    // Olumsuz: fazla alan (K0357)
    sema_err(
        "durum A:\n    X(a: tam sayı)\ntamamdır.\nx A::X(a: 1, b: 2) olsun.",
        "K0357",
    );
    // Olumsuz: yinelenen alan (K0358)
    sema_err(
        "durum A:\n    X(a: tam sayı)\ntamamdır.\nx A::X(a: 1, a: 2) olsun.",
        "K0358",
    );
    // Olumsuz: tür uyuşmazlığı (K0355)
    sema_err(
        "durum A:\n    X(a: tam sayı)\ntamamdır.\nx A::X(a: \"metin\") olsun.",
        "K0355",
    );
    // Olumsuz: boş durum tanımı (ayrıştırma hatası)
    let bos = kadir_syntax::parse("durum Boş:\ntamamdır.");
    assert!(!bos.diagnostics.is_empty());
}

#[test]
fn asama12c_esle_ve_eksiksiz_durum_denetimi() {
    // Olumlu: eksiksiz, joker, iç içe, adlandırılmış alan, ayrı kol kapsamı
    let ok_src = r#"
durum Renk:
    Kırmızı
    Yeşil
    Rgb(r: tam sayı, g: tam sayı, b: tam sayı)
tamamdır.

durum Şekil:
    Nokta
    Daire(yarıçap: ondalıklı sayı)
    Dikdörtgen(genişlik: ondalıklı sayı, yükseklik: ondalıklı sayı)
    Renkli(renk: Renk, etiket: metin)
tamamdır.

s1 Şekil::Daire(yarıçap: 2.5) olsun.
s1 eşle:
    Şekil::Nokta =>
        "nokta" de.
    Şekil::Daire(yarıçap) =>
        yarıçap de.
    Şekil::Dikdörtgen(genişlik: g, yükseklik: y) =>
        g * y de.
    Şekil::Renkli(Renk::Kırmızı, etiket) =>
        etiket de.
    Şekil::Renkli(Renk::Yeşil, etiket) =>
        etiket de.
    Şekil::Renkli(Renk::Rgb(k, y, m), _) =>
        k + y + m de.
tamamdır.

r1 Renk::Kırmızı olsun.
r1 eşle:
    Renk::Kırmızı =>
        x 10 olsun.
        x de.
    _ =>
        x 20 olsun.
        x de.
tamamdır.
"#;
    let sm = SourceMap::new("<test>", ok_src.to_string());
    let parsed = kadir_syntax::parse(&sm.text);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let checked = kadir_sema::check(&parsed.program, &sm);
    assert!(!checked.has_errors(), "{:?}", checked.diagnostics);

    // Olumsuz: eksik varyant (Mavi adı mesajda görünmeli)
    let eksik_sm = SourceMap::new(
        "<test>",
        "durum Renk:\n    Kırmızı\n    Yeşil\n    Mavi\ntamamdır.\nr Renk::Kırmızı olsun.\nr eşle:\n    Renk::Kırmızı => \"k\" de.\n    Renk::Yeşil => \"y\" de.\ntamamdır.".to_string(),
    );
    let eksik_p = kadir_syntax::parse(&eksik_sm.text);
    let eksik_c = kadir_sema::check(&eksik_p.program, &eksik_sm);
    assert!(
        eksik_c
            .diagnostics
            .iter()
            .any(|d| d.code == "K0387" && d.message.contains("Renk::Mavi")),
        "{:?}",
        eksik_c.diagnostics
    );

    // Olumsuz: iç içe enumda eksik durum
    sema_err(
        "durum Renk:\n    Kırmızı\n    Mavi\ntamamdır.\ndurum Kutu:\n    Dolu(renk: Renk)\ntamamdır.\nk Kutu::Dolu(Renk::Kırmızı) olsun.\nk eşle:\n    Kutu::Dolu(Renk::Kırmızı) => \"k\" de.\ntamamdır.",
        "K0387",
    );

    // Olumsuz: yinelenen / ulaşılamayan kol
    sema_err(
        "durum Renk:\n    Kırmızı\n    Mavi\ntamamdır.\nr Renk::Kırmızı olsun.\nr eşle:\n    Renk::Kırmızı => \"1\" de.\n    Renk::Kırmızı => \"2\" de.\n    Renk::Mavi => \"3\" de.\ntamamdır.",
        "K0386",
    );

    // Olumsuz: _ sonrası kol
    sema_err(
        "durum Renk:\n    Kırmızı\n    Mavi\ntamamdır.\nr Renk::Kırmızı olsun.\nr eşle:\n    _ => \"hepsi\" de.\n    Renk::Mavi => \"mavi\" de.\ntamamdır.",
        "K0386",
    );

    // Olumsuz: yanlış enum türü
    sema_err(
        "durum A:\n    X\ntamamdır.\ndurum B:\n    Y\ntamamdır.\na A::X olsun.\na eşle:\n    B::Y => \"y\" de.\n    _ => \"z\" de.\ntamamdır.",
        "K0382",
    );

    // Olumsuz: yanlış alan sayısı
    sema_err(
        "durum A:\n    X(a: tam sayı, b: tam sayı)\ntamamdır.\na A::X(1, 2) olsun.\na eşle:\n    A::X(p) => p de.\ntamamdır.",
        "K0383",
    );

    // Olumsuz: tanımsız adlandırılmış alan
    sema_err(
        "durum A:\n    X(a: tam sayı)\ntamamdır.\na A::X(1) olsun.\na eşle:\n    A::X(yok_alan: p) => p de.\ntamamdır.",
        "K0357",
    );

    // Olumsuz: aynı desende yinelenen bağlama adı
    sema_err(
        "durum A:\n    X(a: tam sayı, b: tam sayı)\ntamamdır.\na A::X(1, 2) olsun.\na eşle:\n    A::X(p, p) => p de.\ntamamdır.",
        "K0385",
    );

    // Olumsuz: enum olmayan ifadede eşle
    sema_err(
        "x 5 olsun.\nx eşle:\n    _ => \"beş\" de.\ntamamdır.",
        "K0380",
    );

    // Olumsuz: kol değişkenine kol dışından erişim
    sema_err(
        "durum A:\n    X(a: tam sayı)\ntamamdır.\na A::X(5) olsun.\na eşle:\n    A::X(deger) => deger de.\ntamamdır.\ndeger de.",
        "K0301",
    );

    // Olumsuz: dış değişkeni gölgeleme yasağı
    sema_err(
        "deger 1 olsun.\ndurum A:\n    X(a: tam sayı)\ntamamdır.\na A::X(5) olsun.\na eşle:\n    A::X(deger) => deger de.\ntamamdır.",
        "K0304",
    );
}

#[test]
fn asama12d_secenek_ve_sonuc() {
    // Olumlu: Seçenek[T], Sonuç[T, H], kayıt alanı ve iç içe eşle
    let ok_src = r#"
durum Şekil:
    Nokta
    Daire(yarıçap: ondalıklı sayı)
tamamdır.

kişi diye bir tür tanımla:
    ad metin türünde olsun.
    notlar Seçenek[tam sayı] türünde olsun.
tamamdır.

s1 Seçenek::Var(42) olsun.
s2 Seçenek[tam sayı]::Yok olsun.
s3 Seçenek::Var(Şekil::Daire(2.5)) olsun.

k1 diye bir kişi oluştur:
    ad'ı "Kadir" olsun.
    notlar'ı s1 olsun.
tamamdır.

s1 eşle:
    Seçenek::Var(d) =>
        d de.
    Seçenek::Yok =>
        0 de.
tamamdır.

s3 eşle:
    Seçenek::Var(Şekil::Daire(r)) =>
        r de.
    Seçenek::Var(Şekil::Nokta) =>
        0.0 de.
    Seçenek::Yok =>
        -1.0 de.
tamamdır.

r1 Sonuç[tam sayı, metin]::Başarılı(100) olsun.
r2 Sonuç[tam sayı, metin]::Başarısız("geçersiz") olsun.
r1 eşle:
    Sonuç::Başarılı(v) =>
        v de.
    Sonuç::Başarısız(h) =>
        h de.
tamamdır.
"#;
    let sm = SourceMap::new("<test>", ok_src.to_string());
    let parsed = kadir_syntax::parse(&sm.text);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let checked = kadir_sema::check(&parsed.program, &sm);
    assert!(!checked.has_errors(), "{:?}", checked.diagnostics);

    // Olumsuz: Seçenek::Yok eksikliği (K0387)
    sema_err(
        "s Seçenek::Var(1) olsun.\ns eşle:\n    Seçenek::Var(x) => x de.\ntamamdır.",
        "K0387",
    );

    // Olumsuz: Sonuç::Başarısız eksikliği (K0387)
    sema_err(
        "r Sonuç[tam sayı, metin]::Başarılı(1) olsun.\nr eşle:\n    Sonuç::Başarılı(x) => x de.\ntamamdır.",
        "K0387",
    );

    // Olumsuz: yanlış tür argümanı sayısı (K0388)
    sema_err("s Seçenek[tam sayı, metin]::Yok olsun.", "K0388");

    // Olumsuz: çıkarılamayan Seçenek::Yok (K0389)
    sema_err("s Seçenek::Yok olsun.", "K0389");

    // Olumsuz: tür argümanı uyuşmazlığı (K0382)
    sema_err(
        "s Seçenek::Var(1) olsun.\ns eşle:\n    Seçenek[metin]::Var(x) => x de.\n    Seçenek[metin]::Yok => \"y\" de.\ntamamdır.",
        "K0382",
    );

    // Olumlu: iç içe parametrik türler (Seçenek[Seçenek[tam sayı]] ve Sonuç[Seçenek[tam sayı], metin])
    let ic_ice_src = r#"
ic1 Seçenek::Var(Seçenek::Var(99)) olsun.
ic2 Seçenek[Seçenek[tam sayı]]::Var(Seçenek[tam sayı]::Yok) olsun.
ic3 Seçenek[Seçenek[tam sayı]]::Yok olsun.

ic1 eşle:
    Seçenek::Var(Seçenek::Var(x)) =>
        x de.
    Seçenek::Var(Seçenek::Yok) =>
        0 de.
    Seçenek::Yok =>
        -1 de.
tamamdır.

son1 Sonuç[Seçenek[tam sayı], metin]::Başarılı(Seçenek::Var(7)) olsun.
son1 eşle:
    Sonuç::Başarılı(Seçenek::Var(n)) =>
        n de.
    Sonuç::Başarılı(Seçenek::Yok) =>
        0 de.
    Sonuç::Başarısız(h) =>
        h de.
tamamdır.
"#;
    let ic_sm = SourceMap::new("<test>", ic_ice_src.to_string());
    let ic_p = kadir_syntax::parse(&ic_sm.text);
    assert!(ic_p.diagnostics.is_empty(), "{:?}", ic_p.diagnostics);
    let ic_c = kadir_sema::check(&ic_p.program, &ic_sm);
    assert!(!ic_c.has_errors(), "{:?}", ic_c.diagnostics);

    // Olumsuz: iç içe parametrik türde eksik durum (Seçenek::Var(Seçenek::Yok) eksik)
    sema_err(
        "ic Seçenek::Var(Seçenek::Var(1)) olsun.\nic eşle:\n    Seçenek::Var(Seçenek::Var(x)) => x de.\n    Seçenek::Yok => 0 de.\ntamamdır.",
        "K0387",
    );
}

#[test]
fn kapama_ve_yuksek_dereceli_is_tip_denetimi() {
    let ok_src = r#"
topla diye bir iş oluştur: a ve b sayıları al. a + b sonucunu geri ver. tamamdır.
uygula diye bir iş oluştur: f ve x değerleri al.
    f işini x ile yap, sonucu s olarak aklında tut.
    s sonucunu geri ver.
tamamdır.

çarpan 3 olsun.
üç_katı bir iş olarak n tam sayı alıp n * çarpan sonucunu veren iş olsun.
uygula işini üç_katı ve 7 ile yap, sonucu son1 olarak aklında tut.

sayılar [1, 2, 3, 4] olsun.
sayılar'ı (x alıp x 2'den büyük) ile süz, sonucu büyükler olarak aklında tut.
sayılar'ı (x alıp x * 2) ile dönüştür, sonucu katlar olarak aklında tut.
sayılar'ı 0 başlangıcıyla topla işi ile katla, sonucu toplam olarak aklında tut.
"#;
    let sm = SourceMap::new("<test>", ok_src.to_string());
    let p = kadir_syntax::parse(&sm.text);
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    let c = kadir_sema::check(&p.program, &sm);
    assert!(!c.has_errors(), "{:?}", c.diagnostics);

    // K0395: kapama içinden yakalanan dış değişken değiştirilemez
    sema_err(
        "değişken x 10 olsun.\nf bir iş olarak y tam sayı alıp:\n    artık x 20 olsun.\n    x + y sonucunu geri ver.\ntamamdır.\n",
        "K0395",
    );

    // K0393: iş değerleri karşılaştırılamaz
    sema_err(
        "f1 (x tam sayı alıp x + 1) olsun.\nf2 (x tam sayı alıp x + 2) olsun.\nf1 f2'ye eşit mi? öyleyse:\n    1 de.\ntamamdır.\n",
        "K0393",
    );

    // K0394: iş değerleri doğrudan yazdırılamaz
    sema_err("f (x tam sayı alıp x + 1) olsun.\nf de.\n", "K0394");

    // K0392: tür bağlamı olmadan parametreli isimli iş referansı belirsiz
    sema_err(
        "topla diye bir iş oluştur: a ve b sayıları al. a + b sonucunu geri ver. tamamdır.\nf topla işi olsun.\n",
        "K0392",
    );

    // süz yüklemi mantık döndürmeli
    sema_err(
        "sayılar [1, 2, 3] olsun.\nsayılar'ı (x alıp x + 1) ile süz, sonucu s olarak aklında tut.\n",
        "K0391",
    );
}

#[test]
fn asama12f_a_genel_turler_ve_sinirlar() {
    // Olumlu: tek/çoklu tür parametresi, iç içe türler, önbellek isabeti, alanlardan çıkarım, bağımsız T, sonlu recursive
    let ok_src = r#"
Kutu[T] diye bir tür tanımla:
    değer T türünde olsun.
    etiket metin türünde olsun.
tamamdır.

Sarmal[T] diye bir tür tanımla:
    iç T türünde olsun.
tamamdır.

Çift[A, B] diye bir tür tanımla:
    ilk A türünde olsun.
    ikinci B türünde olsun.
tamamdır.

DiziKutusu[eleman] diye bir tür tanımla:
    öğeler Liste[eleman] türünde olsun.
    varsayılan Seçenek[eleman] türünde olsun.
tamamdır.

durum BağlıListe[T]:
    BosHal
    Dugum(deger: T, sonraki: BağlıListe[T])
tamamdır.

k1 diye bir Kutu[tam sayı] oluştur:
    değer 10 olsun.
    etiket "a" olsun.
tamamdır.

k1_tekrar diye bir Kutu[tam sayı] oluştur:
    değer 20 olsun.
    etiket "b" olsun.
tamamdır.

k2 diye bir Kutu[metin] oluştur:
    değer "selam" olsun.
    etiket "c" olsun.
tamamdır.

k3 diye bir Kutu oluştur:
    değer 99 olsun.
    etiket "çıkarım" olsun.
tamamdır.

s1 diye bir Sarmal[tam sayı] oluştur:
    iç 5 olsun.
tamamdır.

c1 diye bir Çift[tam sayı, metin] oluştur:
    ilk 1 olsun.
    ikinci "iki" olsun.
tamamdır.

dk1 diye bir DiziKutusu[Seçenek[tam sayı]] oluştur:
    öğeler [Seçenek[tam sayı]::Var(7)] olsun.
    varsayılan Seçenek[Seçenek[tam sayı]]::Yok olsun.
tamamdır.

bl1 BağlıListe[tam sayı]::Dugum(1, BağlıListe[tam sayı]::Dugum(2, BağlıListe[tam sayı]::BosHal)) olsun.
bl1 eşle:
    BağlıListe::Dugum(v, _) =>
        v de.
    BağlıListe::BosHal =>
        0 de.
tamamdır.
"#;
    let sm = SourceMap::new("<test>", ok_src.to_string());
    let p = kadir_syntax::parse(&sm.text);
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    let c = kadir_sema::check(&p.program, &sm);
    assert!(!c.has_errors(), "{:?}", c.diagnostics);

    // K0389: eksik tür çıkarımı (alanlardan parametre çıkarılamıyor)
    sema_err(
        r#"
BoşKutu[T] diye bir tür tanımla:
    etiket metin türünde olsun.
tamamdır.
bk diye bir BoşKutu oluştur:
    etiket "x" olsun.
tamamdır.
"#,
        "K0389",
    );

    // K0388: yanlış tür argümanı sayısı
    sema_err(
        r#"
Kutu[T] diye bir tür tanımla:
    değer T türünde olsun.
tamamdır.
k diye bir Kutu[tam sayı, metin] oluştur:
    değer 1 olsun.
tamamdır.
"#,
        "K0388",
    );

    // K0355: sonsuz büyüyen tür zinciri (A[T] -> A[Kutu[T]])
    sema_err(
        r#"
Kutu[T] diye bir tür tanımla:
    değer T türünde olsun.
tamamdır.
durum Büyüyen[T]:
    Son
    Katman(alt: Büyüyen[Kutu[T]])
tamamdır.
b Büyüyen[tam sayı]::Son olsun.
"#,
        "K0355",
    );

    // K0348: MAX_TYPE_DEPTH (16) sınırı
    sema_err(
        r#"
Kutu[T] diye bir tür tanımla:
    değer T türünde olsun.
tamamdır.
k diye bir Kutu[Kutu[Kutu[Kutu[Kutu[Kutu[Kutu[Kutu[Kutu[Kutu[Kutu[Kutu[Kutu[Kutu[Kutu[Kutu[tam sayı]]]]]]]]]]]]]]]] oluştur:
    değer 1 olsun.
tamamdır.
"#,
        "K0348",
    );
}

#[test]
fn asama12f_b_genel_isler_ve_tur_cikarimi() {
    let ok_src = r#"
Kutu[T] diye bir tür tanımla:
    değer T türünde olsun.
    etiket metin türünde olsun.
tamamdır.

DiziKutusu[eleman] diye bir tür tanımla:
    öğeler Liste[eleman] türünde olsun.
    varsayılan Seçenek[eleman] türünde olsun.
tamamdır.

Çift[A, B] diye bir tür tanımla:
    ilk A türünde olsun.
    ikinci B türünde olsun.
tamamdır.

kutula[T] diye bir iş oluştur:
    x T değeri al.
    k diye bir Kutu[T] oluştur:
        değer x olsun.
        etiket "oto" olsun.
    tamamdır.
    k sonucunu geri ver.
tamamdır.

aynı_mı[T] diye bir iş oluştur:
    birinci T değeri ve ikinci T değeri al.
    birinci ikinci'ye eşit sonucunu geri ver.
tamamdır.

kopyala_liste[T] diye bir iş oluştur:
    girdi T listesi al.
    girdi'yi (öğe alıp öğe) ile dönüştür, sonucu yeni_liste olarak aklında tut.
    yeni_liste sonucunu geri ver.
tamamdır.

kutudan_seceneğe[T] diye bir iş oluştur:
    k Kutu[T] değeri al.
    Seçenek[T]::Var(k'nin değer) sonucunu geri ver.
tamamdır.

ic_ice_al[T, H] diye bir iş oluştur:
    dk DiziKutusu[Seçenek[T]] değeri ve cf Çift[T, Liste[H]] değeri al.
    cf'nin ilk sonucunu geri ver.
tamamdır.

bos_secenek[T] diye bir iş oluştur:
    Seçenek[T]::Yok sonucunu geri ver.
tamamdır.

kutula işini 42 ile yap, sonucu k1 olarak aklında tut.
kutula[tam sayı] işini 99 ile yap, sonucu k1_b olarak aklında tut.
kutula işini "merhaba" ile yap, sonucu k2 olarak aklında tut.
aynı_mı işini 5 ve 5 ile yap, sonucu es1 olarak aklında tut.
kopyala_liste işini [1, 2, 3] ile yap, sonucu l2 olarak aklında tut.
kutudan_seceneğe işini k1 ile yap, sonucu s1 olarak aklında tut.
bos_secenek[tam sayı] işini yap, sonucu bs olarak aklında tut.
"#;
    let sm = SourceMap::new("<test>", ok_src.to_string());
    let p = kadir_syntax::parse(&sm.text);
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    let c = kadir_sema::check(&p.program, &sm);
    assert!(!c.has_errors(), "{:?}", c.diagnostics);

    // K0388: yanlış tür argümanı sayısı
    sema_err(
        r#"
kimlik[T] diye bir iş oluştur:
    x T değeri al.
    x sonucunu geri ver.
tamamdır.
kimlik[tam sayı, metin] işini 1 ile yap, sonucu r olarak aklında tut.
"#,
        "K0388",
    );

    // K0390: çelişkili argüman türleri
    sema_err(
        r#"
aynı_mı[T] diye bir iş oluştur:
    birinci T değeri ve ikinci T değeri al.
    birinci ikinci'ye eşit sonucunu geri ver.
tamamdır.
aynı_mı işini 10 ve "on" ile yap, sonucu r olarak aklında tut.
"#,
        "K0390",
    );

    // K0389: yalnızca dönüş türünde geçen parametre çıkarılamaz
    sema_err(
        r#"
bos_secenek[T] diye bir iş oluştur:
    Seçenek[T]::Yok sonucunu geri ver.
tamamdır.
bos_secenek işini yap, sonucu r olarak aklında tut.
"#,
        "K0389",
    );

    // K0348: sonsuz büyüyen recursive tür zinciri (f[T] -> f[Kutu[T]])
    sema_err(
        r#"
Kutu[T] diye bir tür tanımla:
    değer T türünde olsun.
tamamdır.
buyuyen[T] diye bir iş oluştur:
    x T değeri al.
    k diye bir Kutu[T] oluştur:
        değer x olsun.
    tamamdır.
    buyuyen işini k ile yap, sonucu s olarak aklında tut.
    1 sonucunu geri ver.
tamamdır.
buyuyen işini 5 ile yap, sonucu r olarak aklında tut.
"#,
        "K0348",
    );

    // K0392: belirsiz genel iş referansı
    sema_err(
        r#"
kimlik[T] diye bir iş oluştur:
    x T değeri al.
    x sonucunu geri ver.
tamamdır.
f kimlik işi olsun.
"#,
        "K0392",
    );
}
