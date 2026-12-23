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
