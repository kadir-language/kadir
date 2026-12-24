//! Uçtan uca entegrasyon ve negatif testler: gerçek `kadir` ikilisini çalıştırır.

use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static SAYAC: AtomicUsize = AtomicUsize::new(0);

fn kadir_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_kadir"))
}

fn temp_dir_for(tag: &str) -> PathBuf {
    let id = SAYAC.fetch_add(1, Ordering::Relaxed);
    let p = std::env::temp_dir().join(format!("kadir_it_{tag}_{}_{id}", std::process::id()));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn compile_and_run(tag: &str, src: &str) -> (Output, Output) {
    let dir = temp_dir_for(tag);
    let ak = dir.join("prog.ak");
    let exe = dir.join("prog");
    std::fs::write(&ak, src).unwrap();

    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    if !comp.status.success() {
        let _ = std::fs::remove_dir_all(&dir);
        panic!(
            "derleme başarısız:\n{}",
            String::from_utf8_lossy(&comp.stderr)
        );
    }
    let run = Command::new(&exe).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    (comp, run)
}

#[test]
fn uctan_uca_merhaba_ve_kosul() {
    let (_, run) = compile_and_run("merhaba", "\"Merhaba dünya!\" de.\n");
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "Merhaba dünya!\n");

    let (_, run) = compile_and_run(
        "hedef",
        "yaş 20 olsun.\nyaş 18'den büyük mü? öyleyse:\n    \"Girebilirsin!\" de.\ndeğilse:\n    \"Giremezsin!\" de.\ntamamdır.\n",
    );
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "Girebilirsin!\n");

    let (_, run) = compile_and_run(
        "kucuk",
        "yaş 15 olsun.\nyaş 18'den büyük mü? öyleyse:\n    \"Girebilirsin!\" de.\ndeğilse:\n    \"Giremezsin!\" de.\ntamamdır.\n",
    );
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "Giremezsin!\n");
}

#[test]
fn uctan_uca_aritmetik_ve_ondalik_gosterim() {
    let (_, run) = compile_and_run(
        "mat",
        "a 30 olsun. b 20 olsun. a / b de. 7 // 2 de. (-7) // 2 de. 7 // (-2) de. (-7) // (-2) de. 7 % 2 de. (-7) % 2 de. 7 % (-2) de. (-7) % (-2) de.",
    );
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "1,5\n3\n-4\n-4\n3\n1\n1\n-1\n-1\n"
    );
}

#[test]
fn uctan_uca_mantik_kisa_devre_ve_turkce_adlar() {
    // `a 0'a eşit değil ve 10 // a 2'den büyük mü?` -> kısa devre sayesinde sıfıra bölme olmaz!
    let (_, run) = compile_and_run(
        "kisa",
        "a 0 olsun.\na 0'a eşit değil ve 10 // a 2'den büyük mü? öyleyse:\n    \"evet\" de.\ndeğilse:\n    \"hayır\" de.\ntamamdır.\n",
    );
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "hayır\n");

    let (_, run) = compile_and_run(
        "harf",
        "isim \"Çağrı\" olsun. İSİM de. ISIM 42 olsun. ısım de.",
    );
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "Çağrı\n42\n");
}

#[test]
fn calisma_zamani_hatalari_sifira_bolme_ve_tasma() {
    let (_, run) = compile_and_run("div0", "x, 10 // 0 olsun. x de.");
    assert!(!run.status.success());
    let err = String::from_utf8_lossy(&run.stderr);
    assert!(err.contains("Sıfıra bölemem."), "gelen: {err}");

    let (_, run) = compile_and_run("ovf", "x 9223372036854775807 olsun. y, x + 1 olsun. y de.");
    assert!(!run.status.success());
    let err = String::from_utf8_lossy(&run.stderr);
    assert!(err.contains("büyüdü"), "gelen: {err}");
}

#[test]
fn negatif_derleme_hatalari_turkce_ve_paniksiz() {
    let dir = temp_dir_for("neg");
    let ak = dir.join("hata.ak");
    std::fs::write(
        &ak,
        "yaş 20 olsun.\nyaş 18'den büyük mi? öyleyse:\n    isim de.\ntamamdır.\n",
    )
    .unwrap();
    let out = Command::new(kadir_bin())
        .args(["denetle", ak.to_str().unwrap()])
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("büyük mü?"), "gelen: {err}");
}

#[test]
fn cli_ir_ve_surum() {
    let out = Command::new(kadir_bin()).arg("--sürüm").output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("kadir "));
}

#[test]
fn uctan_uca_kere_ve_artirma() {
    let (_, run) = compile_and_run(
        "kere",
        "sayı 1 olsun.\n5 kere şunu yap:\n    sayı de.\n    sayıyı 1 artır.\ntamamdır.\n",
    );
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "1\n2\n3\n4\n5\n");

    // 0 kere: hiç çalışmaz
    let (_, run) = compile_and_run(
        "sifir_kere",
        "0 kere şunu yap:\n    \"gizli\" de.\ntamamdır.\n\"bitti\" de.\n",
    );
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "bitti\n");

    // Negatif tekrar: çalışma zamanı hatası
    let (_, run) = compile_and_run(
        "neg_kere",
        "n -3 olsun.\nn kere şunu yap:\n    \"x\" de.\ntamamdır.\n",
    );
    assert!(!run.status.success());
    let err = String::from_utf8_lossy(&run.stderr);
    assert!(
        err.contains("Tekrar sayısı negatif olamaz."),
        "gelen: {err}"
    );
}

#[test]
fn uctan_uca_surece_ve_ic_ice_dongu_kontrolu() {
    let (_, run) = compile_and_run(
        "surece",
        "sayı 1 olsun.\nsayı 5'ten küçük olduğu sürece şunu yap:\n    sayı de.\n    sayıyı 1 artır.\ntamamdır.\n",
    );
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "1\n2\n3\n4\n");

    // İç içe döngülerde sonrakine geç ve döngüden çık yalnız en içtekine uygulanır
    let (_, run) = compile_and_run(
        "ic_ice",
        r#"
dış 1 olsun.
dış 3'ten küçük olduğu sürece şunu yap:
    iç 0 olsun.
    4 kere şunu yap:
        içi 1 artır.
        iç 2'ye eşit mi? öyleyse:
            sonrakine geç.
        tamamdır.
        iç 4'e eşit mi? öyleyse:
            döngüden çık.
        tamamdır.
        "{dış}-{iç}" de.
    tamamdır.
    dışı 1 artır.
tamamdır.
"#,
    );
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "1-1\n1-3\n2-1\n2-3\n");
}

#[test]
fn uctan_uca_metin_yerlestirme_ve_turkce_ek_ile_artirma() {
    let (_, run) = compile_and_run(
        "sablon",
        "isim \"Kadir\" olsun.\nyaş 20 olsun.\npuan, 35 / 10 olsun.\n\"Merhaba {isim}, yaşın {yaş}, puanın {puan}, \\{test\\}.\" de.\n",
    );
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "Merhaba Kadir, yaşın 20, puanın 3,5, {test}.\n"
    );

    let (_, run) = compile_and_run(
        "ek_artir",
        "kitap 10 olsun.\nkitabı 5 artır.\nkitap de.\nbakiye 100 olsun.\nbakiye 30 azalt.\nbakiye de.\n",
    );
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "15\n70\n");
}

#[test]
fn negatif_metin_yerlestirme_tanimsiz_degisken() {
    let dir = temp_dir_for("neg_sablon");
    let ak = dir.join("hata.ak");
    std::fs::write(&ak, "\"Merhaba {bilinmeyen}.\" de.\n").unwrap();
    let out = Command::new(kadir_bin())
        .args(["denetle", ak.to_str().unwrap()])
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("bilinmeyen") && err.contains("bulamadım"),
        "gelen: {err}"
    );
}

#[test]
fn uctan_uca_listeler_ve_cow_deger_semantigi() {
    let (_, run) = compile_and_run(
        "cow_liste",
        r#"
meyveler boş liste olsun.
meyvelere "elma" ekle.
yedek, meyveler olsun.
meyvelere "armut" ekle.
meyvelerin eleman sayısı de.
yedeğin eleman sayısı de.
meyveler[2] de.
"#,
    );
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "2\n1\narmut\n");
}

#[test]
fn uctan_uca_liste_islemleri_siralama_ve_dolasma() {
    let (_, run) = compile_and_run(
        "liste_ops",
        r#"
sayılar [30, 10, 20] olsun.
sayıları sırala.
sayılar de.
sayıları büyükten küçüğe sırala.
sayılar de.
sayıların 2'nci elemanı 99 olsun.
sayıların 1'nci elemanını çıkar.
sayılarda 99 var mı? öyleyse:
    "var" de.
tamamdır.
sayıların her birini s olarak aklında tut:
    s de.
tamamdır.
sayıları boşalt.
sayıların eleman sayısı de.
"#,
    );
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "[10, 20, 30]\n[30, 20, 10]\nvar\n99\n10\n0\n"
    );
}

#[test]
fn uctan_uca_sozlukler_ve_ic_ice_veri_yapilari() {
    let (_, run) = compile_and_run(
        "sozluk",
        r#"
puanlar boş sözlük olsun.
puanlar["Ahmet"] 90 olsun.
puanlar["Mehmet"] 85 olsun.
puanlar["Ayşe"] 100 olsun.
puanlar["Ahmet"] 95 olsun.

yedek, puanlar olsun.
puanlardan "Mehmet" çıkar.

puanlar["Ahmet"] de.
puanların eleman sayısı de.
yedeğin eleman sayısı de.

puanların her birini ad ve not_degeri olarak aklında tut:
    "{ad}={not_degeri}" de.
tamamdır.

matris [[1, 2], [3, 4]] olsun.
matris de.
matris[2][1] de.
"#,
    );
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "95\n2\n3\nAhmet=95\nAyşe=100\n[[1, 2], [3, 4]]\n3\n"
    );

    // Eksik anahtar hatası
    let (_, run) = compile_and_run(
        "sozluk_eksik",
        "puanlar boş sözlük olsun. puanlar[\"Ahmet\"] 90 olsun. puanlar[\"Ali\"] de.\n",
    );
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("anahtarı bulamadım"));
}

fn compile_and_run_stdin(tag: &str, src: &str, input: &str) -> Output {
    use std::io::Write;
    use std::process::Stdio;
    let dir = temp_dir_for(tag);
    let ak = dir.join("prog.ak");
    let exe = dir.join("prog");
    std::fs::write(&ak, src).unwrap();

    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    if !comp.status.success() {
        let _ = std::fs::remove_dir_all(&dir);
        panic!(
            "derleme başarısız:\n{}",
            String::from_utf8_lossy(&comp.stderr)
        );
    }
    let mut child = Command::new(&exe)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    out
}

#[test]
fn uctan_uca_kullanici_girdisi_ve_hatali_giris() {
    let src = r#"
"Adın ne?" diye sor, cevabı isim olarak aklında tut.
"Kaç yaşındasın?" diye sor, cevabı yaş olarak tam sayı biçiminde aklında tut.
"Ortalama?" diye sor, cevabı ort olarak ondalıklı sayı biçiminde aklında tut.
"Merhaba {isim}, sen {yaş} yaşındasın, ort: {ort}." de.
"#;
    let out = compile_and_run_stdin("sor_ok", src, "Kadir\n20\n3,5\n");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("Merhaba Kadir, sen 20 yaşındasın, ort: 3,5."),
        "gelen: {stdout}"
    );

    // Hatalı sayı girişi
    let out = compile_and_run_stdin(
        "sor_bad",
        "\"Kaç yaşındasın?\" diye sor, cevabı yaş olarak tam sayı biçiminde aklında tut.\n",
        "abc\n",
    );
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("yaş için tam sayı bekliyordum ama \"abc\" yazdın."),
        "gelen: {err}"
    );
}

#[test]
fn uctan_uca_isler_monomorphization_ve_ozyineleme() {
    let (_, run) = compile_and_run(
        "isler",
        r#"
topla diye bir iş oluştur:
    birinci ve ikinci sayıları al.
    birinci + ikinci sonucunu geri ver.
tamamdır.

selamla diye bir iş oluştur:
    ad metni al.
    "Selam {ad}" de.
    işten çık.
tamamdır.

faktoriyel diye bir iş oluştur:
    n sayıyı al.
    n 1'den küçük veya n 1'e eşit mi? öyleyse:
        1 sonucunu geri ver.
    tamamdır.
    faktoriyel işini (n - 1) ile yap, sonucu alt olarak aklında tut.
    n * alt sonucunu geri ver.
tamamdır.

ekle_ve_say diye bir iş oluştur:
    l listeyi al.
    l'ye "yeni" ekle.
    l'nin eleman sayısı sonucunu geri ver.
tamamdır.

topla işini 10 ve 20 ile yap, sonucu t1 olarak aklında tut.
t1 de.
topla işini 1.5 ve 2.5 ile yap, sonucu t2 olarak aklında tut.
t2 de.
selamla işini "Kadir" ile yap.
faktoriyel işini 5 ile yap, sonucu f5 olarak aklında tut.
f5 de.

liste ["a"] olsun.
ekle_ve_say işini liste ile yap, sonucu yeni_boyut olarak aklında tut.
yeni_boyut de.
liste'nin eleman sayısı de.
"#,
    );
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "30\n4,0\nSelam Kadir\n120\n2\n1\n"
    );
}

#[test]
fn uctan_uca_hedef_alisveris_ve_native_bellek_sizintisi_yok() {
    // 1. Alışveriş hedef senaryosu + KADIR_LEAK_CHECK=1
    let dir = temp_dir_for("alisveris");
    let ak = dir.join("alisveris.ak");
    let exe = dir.join("alisveris");
    std::fs::write(
        &ak,
        r#"
"Adın ne?" diye sor, cevabı isim olarak aklında tut.

alışveriş boş liste olsun.
alışverişe "Ekmek" ekle.
alışverişe "Süt" ekle.
alışverişe "Yumurta" ekle.

alışverişin her birini ürün olarak aklında tut:
    "{isim}, alman gereken ürün: {ürün}" de.
tamamdır.
"#,
    )
    .unwrap();
    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"Kadir\n").unwrap();
    let out = child.wait_with_output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "çıkış={}, stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Kadir, alman gereken ürün: Ekmek"));
    assert!(stdout.contains("Kadir, alman gereken ürün: Süt"));
    assert!(stdout.contains("Kadir, alman gereken ürün: Yumurta"));

    // 2. Döngüler, iç içe liste/sözlük ve fonksiyonlar için sızıntı denetimi (KADIR_LEAK_CHECK=1)
    let dir2 = temp_dir_for("leak_all");
    let ak2 = dir2.join("leak.ak");
    let exe2 = dir2.join("leak");
    std::fs::write(
        &ak2,
        r#"
listeyi_cogalt diye bir iş oluştur:
    girdi_l listeyi al.
    kopya, girdi_l olsun.
    kopyaya "ek" ekle.
    kopya sonucunu geri ver.
tamamdır.

ana_liste ["başlangıç"] olsun.
50 kere şunu yap:
    listeyi_cogalt işini ana_liste ile yap, sonucu gecici olarak aklında tut.
    gecici de.
tamamdır.

sözlük boş sözlük olsun.
sözlük["a"] [1, 2] olsun.
sözlük["b"] [3, 4] olsun.
sözlükten "a" çıkar.
"#,
    )
    .unwrap();
    let comp2 = Command::new(kadir_bin())
        .args(["derle", ak2.to_str().unwrap(), "-o", exe2.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp2.status.success(),
        "{}",
        String::from_utf8_lossy(&comp2.stderr)
    );
    let out2 = Command::new(&exe2)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir2);
    assert!(
        out2.status.success(),
        "sızıntı tespit edildi! çıkış={}, stderr={}",
        out2.status,
        String::from_utf8_lossy(&out2.stderr)
    );
}

#[test]
fn uctan_uca_hata_yakalama_yayilim_ve_bellek_temizligi() {
    let dir = temp_dir_for("try_catch");
    let ak = dir.join("hata_yakala.ak");
    let exe = dir.join("hata_yakala");
    std::fs::write(
        &ak,
        r#"
patlat diye bir iş oluştur:
    l [1, 2, 3] olsun.
    l[99] sonucunu geri ver.
tamamdır.

sonsuz diye bir iş oluştur:
    n sayıyı al.
    n 0'dan küçük mü? öyleyse:
        0 sonucunu geri ver.
    tamamdır.
    sonsuz işini (n + 1) ile yap, sonucu s olarak aklında tut.
    s sonucunu geri ver.
tamamdır.

# 1. Sıfıra bölme yakalama + içindeki listenin temizlenmesi
şunu dene:
    gecici ["a", "b"] olsun.
    sonuc, 10 // 0 olsun.
    "buraya gelmez" de.
bir hata çıkarsa, hatayı sorun olarak aklında tut:
    "yakalandı1: {sorun}" de.
tamamdır.

# 2. İşten yayılan liste sınırı hatasını yakalama + iç içe dene
şunu dene:
    şunu dene:
        patlat işini yap, sonucu p olarak aklında tut.
    bir hata çıkarsa, hatayı ic_sorun olarak aklında tut:
        "yakalandı2: {ic_sorun}" de.
    tamamdır.
bir hata çıkarsa, hatayı dis_sorun olarak aklında tut:
    "dış: {dis_sorun}" de.
tamamdır.

# 3. Özyineleme derinliği sınırı yakalama (yığın taşması çökmesi yok!)
şunu dene:
    sonsuz işini 1 ile yap, sonucu r olarak aklında tut.
bir hata çıkarsa, hatayı derin_sorun olarak aklında tut:
    "yakalandı3: {derin_sorun}" de.
tamamdır.
"#,
    )
    .unwrap();
    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let out = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "çıkış={}, stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("yakalandı1:") && stdout.contains("Sıfıra bölemem."),
        "stdout={stdout}"
    );
    assert!(
        stdout.contains("yakalandı2:") && stdout.contains("Listede istediğin sırada"),
        "stdout={stdout}"
    );
    assert!(
        stdout.contains("yakalandı3:") && stdout.contains("özyineleme"),
        "stdout={stdout}"
    );
}

#[test]
fn uctan_uca_dosya_ve_klasor_islemleri() {
    let dir = std::env::temp_dir().join("kadir_test_dosya_4b");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ak = dir.join("dosya.ak");
    let exe = dir.join("dosya");
    let alt_dir = dir.join("alt");
    let notlar_txt = alt_dir.join("notlar.txt");
    let yedek_txt = alt_dir.join("yedek.txt");
    let yeni_txt = alt_dir.join("yeni.txt");
    let olmayan_txt = dir.join("olmayan_123.txt");
    std::fs::write(
        &ak,
        format!(
            r#"
"{alt}" klasörünü oluştur.

yazi "Merhaba Şükrü!\n" olsun.
yaziyi "{notlar}" dosyasına yaz.

ek_yazi "İkinci satır.\n" olsun.
ek_yaziyi "{notlar}" dosyasının sonuna ekle.

"{notlar}" dosyasını "{yedek}" konumuna kopyala.
"{yedek}" dosyasının adını "{yeni}" yap.

"{alt}" klasörünün içindekileri listele, sonucu dosyalar olarak aklında tut.
dosyaların eleman sayısı de.
dosyaların her birini d olarak aklında tut:
    "dosya: {{d}}" de.
tamamdır.

"{yeni}" dosyasını oku, içeriğini okunan olarak aklında tut.
"içerik: {{okunan}}" de.

"{yeni}" dosyasını sil.
"{notlar}" dosyasını sil.
"{alt}" klasörünü sil.

şunu dene:
    "{olmayan}" dosyasını oku, içeriğini x olarak aklında tut.
    "buraya gelmez" de.
bir hata çıkarsa, hatayı sorun olarak aklında tut:
    "hata: {{sorun}}" de.
tamamdır.
"#,
            alt = alt_dir.display(),
            notlar = notlar_txt.display(),
            yedek = yedek_txt.display(),
            yeni = yeni_txt.display(),
            olmayan = olmayan_txt.display(),
        ),
    )
    .unwrap();
    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let out = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "çıkış={}, stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("2\n"), "stdout={stdout}");
    assert!(stdout.contains("dosya: notlar.txt"), "stdout={stdout}");
    assert!(stdout.contains("dosya: yeni.txt"), "stdout={stdout}");
    assert!(
        stdout.contains("içerik: Merhaba Şükrü!\nİkinci satır."),
        "stdout={stdout}"
    );
    assert!(
        stdout.contains("hata: ") && stdout.contains("dosyasını"),
        "stdout={stdout}"
    );
}

#[test]
fn uctan_uca_metin_isleme() {
    let dir = std::env::temp_dir().join("kadir_test_metin_4c");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ak = dir.join("metin.ak");
    let exe = dir.join("metin");
    std::fs::write(
        &ak,
        r#"
isim "kadir" olsun.
isim metnini büyük harfe çevir.
isim de.

soyad "IŞIK" olsun.
soyad metnini küçük harfe çevir.
soyad de.

tam, isim + " " + soyad olsun.
tam de.
tam'ın karakter sayısı de.
tam[1] de.
tam'ın 1'inci ile 5'inci karakterleri de.

birlesik "éa" olsun.
birlesik'in karakter sayısı de.
birlesik[1] de.

yazi "  eski dünya  " olsun.
yazi metninin boşluklarını temizle.
yazi içindeki "eski" yerine "yeni" koy.
"son: '{yazi}'" de.

yazi "yeni" ile başlıyor mu? öyleyse:
    "bas:ok" de.
tamamdır.
yazi "dünya" ile bitiyor mu? öyleyse:
    "bit:ok" de.
tamamdır.
yazi içinde "dünya" var mı? öyleyse:
    "var:ok" de.
tamamdır.

csv "a,b,c" olsun.
csv metnini "," ile böl, sonucu parcalar olarak aklında tut.
parcaların eleman sayısı de.
parcalar[2] de.
"#,
    )
    .unwrap();
    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let out = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "çıkış={}, stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("KADİR\n"), "stdout={stdout}");
    assert!(stdout.contains("ışık\n"), "stdout={stdout}");
    assert!(stdout.contains("KADİR ışık\n"), "stdout={stdout}");
    assert!(stdout.contains("10\n"), "stdout={stdout}");
    assert!(stdout.contains("K\n"), "stdout={stdout}");
    assert!(stdout.contains("2\n"), "stdout={stdout}");
    assert!(stdout.contains("son: 'yeni dünya'"), "stdout={stdout}");
    assert!(stdout.contains("bas:ok"), "stdout={stdout}");
    assert!(stdout.contains("bit:ok"), "stdout={stdout}");
    assert!(stdout.contains("var:ok"), "stdout={stdout}");
    assert!(stdout.contains("3\nb\n"), "stdout={stdout}");
}

#[test]
fn uctan_uca_tarih_ve_saat() {
    let dir = std::env::temp_dir().join("kadir_test_zaman_4d");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ak = dir.join("zaman.ak");
    let exe = dir.join("zaman");
    std::fs::write(
        &ak,
        r#"
şu anki tarihi bugun olarak aklında tut.
şu anki saati simdi olarak aklında tut.
şu anki zaman dilimini dilim olarak aklında tut.
"tarih={bugun}|saat={simdi}|dilim={dilim}" de.

bas, şimdiki süre olsun.
t1 "2026-12-20" olsun.
t1'e 15 gün ekle, sonucu t2 olarak aklında tut.
t1 ile t2 arasındaki gün farkını fark olarak aklında tut.
"sonra={t2}|fark={fark}" de.

s1 "22:15:00" olsun.
s1'e 4 saat ekle, sonucu s2 olarak aklında tut.
"saat2={s2}" de.

gecen, şimdiki süre - bas olsun.
gecen en az 0 mı? öyleyse:
    "mono:ok" de.
tamamdır.

şunu dene:
    bozuk "2026-99-99" olsun.
    bozuk'a 1 gün ekle, sonucu x olarak aklında tut.
bir hata çıkarsa, hatayı sorun olarak aklında tut:
    "zaman_hata={sorun}" de.
tamamdır.
"#,
    )
    .unwrap();
    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let out = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "çıkış={}, stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("sonra=2027-01-04|fark=15"),
        "stdout={stdout}"
    );
    assert!(stdout.contains("saat2=02:15:00"), "stdout={stdout}");
    assert!(stdout.contains("mono:ok"), "stdout={stdout}");
    assert!(
        stdout.contains("zaman_hata=") && stdout.contains("YYYY-AA-GG"),
        "stdout={stdout}"
    );
}

#[test]
fn repl_oturumu_degisken_ve_is_koruma() {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new(kadir_bin())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin
            .write_all(
                b"ya\xc5\x9f 20 olsun.\n\
                  ya\xc5\x9f de.\n\
                  ya\xc5\x9f art\xc4\xb1k 21 olsun.\n\
                  ya\xc5\x9f de.\n\
                  ikiye_katla diye bir i\xc5\x9f olu\xc5\x9ftur:\n\
                      n say\xc4\xb1y\xc4\xb1 al.\n\
                      n * 2 sonucunu geri ver.\n\
                  tamamd\xc4\xb1r.\n\
                  ikiye_katla i\xc5\x9fini ya\xc5\x9f ile yap, sonucu c olarak akl\xc4\xb1nda tut.\n\
                  c de.\n\
                  \xc3\xa7\xc4\xb1k.\n",
            )
            .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    // `20` yalnızca bir kez, `21` yalnızca bir kez, `42` yalnızca bir kez yazdırılmalı
    assert_eq!(stdout.matches("20\n").count(), 1, "stdout={stdout}");
    assert_eq!(stdout.matches("21\n").count(), 1, "stdout={stdout}");
    assert_eq!(stdout.matches("42\n").count(), 1, "stdout={stdout}");
}

#[test]
fn proje_araclari_yeni_test_ve_bicimle() {
    let dir = std::env::temp_dir().join("kadir_test_proje_4f");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let proj = dir.join("ornek_app");

    let yeni = Command::new(kadir_bin())
        .current_dir(&dir)
        .args(["yeni", "ornek_app"])
        .output()
        .unwrap();
    assert!(
        yeni.status.success(),
        "{}",
        String::from_utf8_lossy(&yeni.stderr)
    );
    assert!(proj.join("kadir.toml").is_file());
    assert!(proj.join("src/ana.ak").is_file());

    let calistir = Command::new(kadir_bin())
        .current_dir(&proj)
        .args(["çalıştır"])
        .output()
        .unwrap();
    assert!(
        calistir.status.success()
            && String::from_utf8_lossy(&calistir.stdout).contains("ornek_app çalışıyor!"),
        "stdout={}, stderr={}",
        String::from_utf8_lossy(&calistir.stdout),
        String::from_utf8_lossy(&calistir.stderr)
    );

    let test_cmd = Command::new(kadir_bin())
        .current_dir(&proj)
        .args(["test"])
        .output()
        .unwrap();
    assert!(
        test_cmd.status.success()
            && String::from_utf8_lossy(&test_cmd.stdout).contains("1 geçti, 0 kaldı"),
        "stdout={}, stderr={}",
        String::from_utf8_lossy(&test_cmd.stdout),
        String::from_utf8_lossy(&test_cmd.stderr)
    );

    let bozuk_ak = proj.join("src/ana.ak");
    std::fs::write(
        &bozuk_ak,
        "x 1 olsun.\nx 1'e eşit mi? öyleyse:\n\"ok\" de.\ntamamdır.\n",
    )
    .unwrap();
    let bicim = Command::new(kadir_bin())
        .args(["biçimle", bozuk_ak.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        bicim.status.success(),
        "{}",
        String::from_utf8_lossy(&bicim.stderr)
    );
    let formatted = std::fs::read_to_string(&bozuk_ak).unwrap();
    assert!(
        formatted.contains("    \"ok\" de.\n"),
        "formatted={formatted}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn uctan_uca_json_islemleri() {
    let dir = std::env::temp_dir().join("kadir_test_json_5b");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ak = dir.join("json.ak");
    let exe = dir.join("json");
    std::fs::write(
        &ak,
        r#"
ham "\{\"isim\":\"Kadir\",\"yaş\":25,\"adres\":\{\"sehir\":\"Ankara\"},\"notlar\":[10,20],\"bos\":null}" olsun.
ham geçerli JSON mu? öyleyse:
    "gecerli:ok" de.
tamamdır.

ham metnini JSON olarak çöz, sonucu veri olarak aklında tut.
veri["isim"] de.
veri["yaş"] de.
veri["adres"]["sehir"] de.
veri["notlar"][2] de.
veri["bos"] de.

yedek, veri olsun.
veri["yaş"] 26 olsun.
v_yeni, veri["yaş"] olsun.
v_eski, yedek["yaş"] olsun.
"yeni={v_yeni}|eski={v_eski}" de.

veride "isim" var mı? öyleyse:
    "alan:var" de.
tamamdır.

veriden "bos" çıkar.
verinin eleman sayısı de.

dizi boş JSON dizisi olsun.
diziye "elma" ekle.
diziye 42 ekle.
dizinin eleman sayısı de.
dizi[1] de.

veriyi metne çevir, sonucu metin_json olarak aklında tut.
metin_json geçerli JSON mu? öyleyse:
    "donus:ok" de.
tamamdır.

şunu dene:
    "\{bozuk" metnini JSON olarak çöz, sonucu x olarak aklında tut.
bir hata çıkarsa, hatayı sorun olarak aklında tut:
    "json_hata={sorun}" de.
tamamdır.
"#,
    )
    .unwrap();
    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let out = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "çıkış={}, stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("gecerli:ok"), "stdout={stdout}");
    assert!(
        stdout.contains("Kadir\n25\nAnkara\n20\nyok\n"),
        "stdout={stdout}"
    );
    assert!(stdout.contains("yeni=26|eski=25"), "stdout={stdout}");
    assert!(stdout.contains("alan:var"), "stdout={stdout}");
    assert!(stdout.contains("4\n"), "stdout={stdout}");
    assert!(stdout.contains("2\nelma\n"), "stdout={stdout}");
    assert!(stdout.contains("donus:ok"), "stdout={stdout}");
    assert!(
        stdout.contains("json_hata=") && stdout.contains("Geçersiz JSON"),
        "stdout={stdout}"
    );
}

#[test]
fn uctan_uca_http_sunucu_ve_istemci() {
    let dir = std::env::temp_dir().join("kadir_test_http_5cd");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ak = dir.join("web.ak");
    let exe = dir.join("web");
    let tmp_l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = tmp_l.local_addr().unwrap().port();
    drop(tmp_l);
    std::fs::write(
        &ak,
        format!(
            r#"
web sunucusu oluştur.

"/" adresine GET isteği geldiğinde:
    "Merhaba KADİR Web!" yanıtını gönder.
tamamdır.

"/api" adresine POST isteği geldiğinde:
    g, isteğin gövdesi olsun.
    g metnini JSON olarak çöz, sonucu j olarak aklında tut.
    j["ad"] "Kadir-API" olsun.
    201 durumuyla j yanıtını gönder.
tamamdır.

web sunucusunu {port} numaralı kapıda başlat, kapıyı kapi olarak aklında tut.

"http://127.0.0.1:{port}/" adresine GET isteği gönder, yanıtı c1 olarak aklında tut.
c1'in durum kodunu d1 olarak aklında tut.
c1'in içeriğini y1 olarak aklında tut.
"get={{d1}}:{{y1}}" de.

istek_j boş JSON nesnesi olsun.
istek_j["mesaj"] "selam" olsun.
"http://127.0.0.1:{port}/api" adresine istek_j ile POST isteği gönder, yanıtı c2 olarak aklında tut.
c2'nin durum kodunu d2 olarak aklında tut.
c2'nin içeriğini y2 olarak aklında tut.
y2 metnini JSON olarak çöz, sonucu j2 olarak aklında tut.
ad2, j2["ad"] olsun.
msg2, j2["mesaj"] olsun.
"post={{d2}}:{{ad2}}:{{msg2}}" de.

"http://127.0.0.1:{port}/yok" adresine GET isteği gönder, yanıtı c3 olarak aklında tut.
c3'ün durum kodunu d3 olarak aklında tut.
"notfound={{d3}}" de.

web sunucusunu durdur.
"#
        ),
    )
    .unwrap();
    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let out = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "çıkış={}, stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("get=200:Merhaba KADİR Web!"),
        "stdout={stdout}"
    );
    assert!(
        stdout.contains("post=201:Kadir-API:selam"),
        "stdout={stdout}"
    );
    assert!(stdout.contains("notfound=404"), "stdout={stdout}");
}

#[test]
fn uctan_uca_veritabani_sqlite() {
    let dir = std::env::temp_dir().join("kadir_test_db_5f");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ak = dir.join("db.ak");
    let exe = dir.join("db");
    let db_file = dir.join("test.db");
    std::fs::write(
        &ak,
        format!(
            r#"
veritabanına "{db}" dosyası üzerinden bağlan, bağlantıyı db olarak aklında tut.
db üzerinde "CREATE TABLE kisiler (id INTEGER PRIMARY KEY, ad TEXT NOT NULL)" SQL komutunu çalıştır.

p1 ["Kadir'; DROP TABLE kisiler;--"] olsun.
db üzerinde "INSERT INTO kisiler (ad) VALUES (?)" SQL komutunu p1 parametreleriyle çalıştır.

db üzerinde işlemi başlat.
p2 ["GeriAlinacak"] olsun.
db üzerinde "INSERT INTO kisiler (ad) VALUES (?)" SQL komutunu p2 parametreleriyle çalıştır.
db üzerinde işlemi geri al.

db üzerinde "SELECT id, ad FROM kisiler ORDER BY id" SQL sorgusunu sorgula, sonucu satirlar olarak aklında tut.
satirlar'ın eleman sayısı de.
ilk, satirlar[1] olsun.
ad, ilk["ad"] olsun.
"kisi={{ad}}" de.

p3 ["Güncel"] olsun.
db üzerinde "UPDATE kisiler SET ad = ? WHERE id = 1" SQL komutunu p3 parametreleriyle çalıştır.
db üzerinde "SELECT ad FROM kisiler WHERE id = 1" SQL sorgusunu sorgula, sonucu s2 olarak aklında tut.
s2[1]["ad"] de.

db üzerinde "DELETE FROM kisiler WHERE id = 1" SQL komutunu çalıştır.
db üzerinde "SELECT id FROM kisiler" SQL sorgusunu sorgula, sonucu s3 olarak aklında tut.
s3'ün eleman sayısı de.

db veritabanını kapat.
"#,
            db = db_file.display(),
        ),
    )
    .unwrap();
    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let out = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "çıkış={}, stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("1\nkisi=Kadir'; DROP TABLE kisiler;--\n"),
        "stdout={stdout}"
    );
    assert!(stdout.contains("Güncel\n0\n"), "stdout={stdout}");
}

#[test]
fn uctan_uca_webassembly_hedefi() {
    let dir = std::env::temp_dir().join("kadir_test_wasm_5g");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ak = dir.join("merhaba.ak");
    let wasm_out = dir.join("merhaba.wasm");
    std::fs::write(
        &ak,
        r#"
"Merhaba KADİR!" de.
x 10 olsun.
x 5'ten büyük mü? öyleyse:
    x de.
tamamdır.
"#,
    )
    .unwrap();
    let comp = Command::new(kadir_bin())
        .args([
            "derle",
            ak.to_str().unwrap(),
            "--hedef",
            "wasm",
            "-o",
            wasm_out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );
    let wasm_bytes = std::fs::read(&wasm_out).unwrap();
    assert!(wasm_bytes.starts_with(b"\0asm"));
    assert!(dir.join("merhaba.js").is_file());
    assert!(dir.join("merhaba.html").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn uctan_uca_gui_masaustu_ve_yasam_dongusu() {
    let dir = std::env::temp_dir().join("kadir_test_gui_6cf");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ak = dir.join("notlar.ak");
    let exe = dir.join("notlar");
    let not_txt = dir.join("notlar.txt");
    std::fs::write(
        &ak,
        format!(
            r#"
bir mobil uygulama oluştur:
    uygulamanın adını "Kadir Notlar" yap.
    başlığı "Notlarım" olsun.
    genişliği 420 olsun.
    yüksekliği 760 olsun.
    "Merhaba!" yazısı ekle.
    "not" metin alanı oluştur, ipucu "Notunu buraya yaz..." olsun.
    "Kaydet" düğmesi ekle.
    "Kaydet" düğmesine tıklandığında:
        yazi, "not" metin alanındaki yazı olsun.
        yaziyi "{not_path}" dosyasının sonuna ekle.
        "Notun kaydedildi!" mesajını göster.
    tamamdır.
    uygulama açıldığında:
        "yasam:acildi" de.
    tamamdır.
    uygulama arka plana geçtiğinde:
        "yasam:arkaplan" de.
    tamamdır.
    uygulama tekrar açıldığında:
        "yasam:gerigeldi" de.
    tamamdır.
    uygulama kapatıldığında:
        "yasam:kapandi" de.
    tamamdır.
    uygulamayı başlat.
tamamdır.
"#,
            not_path = not_txt.display(),
        ),
    )
    .unwrap();
    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let out = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .env("KADIR_GUI_HEADLESS", "1")
        .env("KADIR_GUI_METIN", "İlk KADİR notum")
        .env("KADIR_GUI_TIKLA", "Kaydet")
        .env("KADIR_GUI_YASAM_TEST", "1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "çıkış={}, stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("yasam:acildi"), "stdout={stdout}");
    assert!(
        stdout.contains("[MESAJ] Notun kaydedildi!"),
        "stdout={stdout}"
    );
    assert!(stdout.contains("yasam:arkaplan"), "stdout={stdout}");
    assert!(stdout.contains("yasam:gerigeldi"), "stdout={stdout}");
    assert!(stdout.contains("yasam:kapandi"), "stdout={stdout}");
    let saved = std::fs::read_to_string(&not_txt).unwrap();
    assert_eq!(saved, "İlk KADİR notum");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn proje_sablonlari_masaustu_android_ios_ve_paketle() {
    let dir = std::env::temp_dir().join("kadir_test_sablon_6deg");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // 1. Masaüstü şablonu + yerel paketleme
    let m_cmd = Command::new(kadir_bin())
        .current_dir(&dir)
        .args(["yeni", "masaustu", "masa_app"])
        .output()
        .unwrap();
    assert!(
        m_cmd.status.success(),
        "{}",
        String::from_utf8_lossy(&m_cmd.stderr)
    );
    let m_dir = dir.join("masa_app");
    assert!(m_dir.join("kadir.toml").is_file());
    assert!(m_dir.join("varliklar").is_dir());

    // 2. Android şablonu + ARM64 ELF nesne üretimi (`kadir paketle`)
    let a_cmd = Command::new(kadir_bin())
        .current_dir(&dir)
        .args(["yeni", "android", "not_android"])
        .output()
        .unwrap();
    assert!(
        a_cmd.status.success(),
        "{}",
        String::from_utf8_lossy(&a_cmd.stderr)
    );
    let a_dir = dir.join("not_android");
    assert!(
        a_dir
            .join("android/app/src/main/AndroidManifest.xml")
            .is_file()
    );
    assert!(
        a_dir
            .join("android/app/src/main/kotlin/org/kadir/MainActivity.kt")
            .is_file()
    );
    let a_pkg = Command::new(kadir_bin())
        .current_dir(&a_dir)
        .args(["paketle"])
        .output()
        .unwrap();
    assert!(
        a_pkg.status.success(),
        "{}",
        String::from_utf8_lossy(&a_pkg.stderr)
    );
    let android_obj =
        std::fs::read(a_dir.join("android/app/src/main/jniLibs/arm64-v8a/libkadir_app.o")).unwrap();
    assert!(android_obj.starts_with(b"\x7fELF"));

    // 3. iOS şablonu + ARM64 Mach-O nesne üretimi (`kadir paketle`)
    let i_cmd = Command::new(kadir_bin())
        .current_dir(&dir)
        .args(["yeni", "ios", "not_ios"])
        .output()
        .unwrap();
    assert!(
        i_cmd.status.success(),
        "{}",
        String::from_utf8_lossy(&i_cmd.stderr)
    );
    let i_dir = dir.join("not_ios");
    assert!(i_dir.join("ios/Info.plist").is_file());
    assert!(i_dir.join("ios/KadirApp.swift").is_file());
    assert!(i_dir.join("scripts/ios_dogrula.sh").is_file());
    let i_pkg = Command::new(kadir_bin())
        .current_dir(&i_dir)
        .args(["paketle"])
        .output()
        .unwrap();
    assert!(
        i_pkg.status.success(),
        "{}",
        String::from_utf8_lossy(&i_pkg.stderr)
    );
    assert!(i_dir.join("ios/libkadir_app.o").is_file());

    // 4. Windows COFF nesne üretimi
    let win_obj = dir.join("masa.obj");
    let w_cmd = Command::new(kadir_bin())
        .args([
            "derle",
            m_dir.join("src/ana.ak").to_str().unwrap(),
            "--hedef",
            "windows",
            "-o",
            win_obj.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        w_cmd.status.success(),
        "{}",
        String::from_utf8_lossy(&w_cmd.stderr)
    );
    assert!(win_obj.is_file());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn uctan_uca_oyun_motoru_2d_carpisma_ve_ses() {
    let dir = std::env::temp_dir().join("kadir_test_oyun_7");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ak = dir.join("oyun.ak");
    let exe = dir.join("oyun");
    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/oyun_ilk.ak"),
    )
    .unwrap();
    std::fs::write(&ak, src).unwrap();

    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let out = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .env("KADIR_OYUN_HEADLESS", "1")
        .env("KADIR_OYUN_KARE", "40")
        .env("KADIR_OYUN_TUS", "sağ ok")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "çıkış={}, stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Puan toplandı!"), "stdout={stdout}");
}

#[test]
fn uctan_uca_kayitlar_ic_ice_cow_ve_esitlik() {
    let dir = std::env::temp_dir().join("kadir_test_kayit_8d");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ak = dir.join("kayit.ak");
    let exe = dir.join("kayit");
    std::fs::write(
        &ak,
        r#"
adres diye bir tür tanımla:
    şehir metin türünde olsun.
    ilçe metin türünde olsun.
tamamdır.

kişi diye bir tür tanımla:
    ad metin türünde olsun.
    yaş tam sayı türünde olsun.
    adres adres türünde olsun.
tamamdır.

yas_artir diye bir iş oluştur:
    k_girdi sayıyı al.
    k_girdi'in yaşı artık k_girdi'in yaşı + 1 olsun.
    k_girdi sonucunu geri ver.
tamamdır.

kişi1 diye bir kişi oluştur:
    adı "Kadir" olsun.
    yaşı 25 olsun.
    adresi diye bir adres oluştur:
        şehri "İstanbul" olsun.
        ilçesi "Kadıköy" olsun.
    tamamdır.
tamamdır.

kişi2, kişi1 olsun.
kişi1'in yaşı artık 30 olsun.
kişi1'in adresinin ilçesi artık "Beşiktaş" olsun.

kişi1'in adını de.
kişi1'in yaşını de.
kişi2'nin yaşını de.
kişi1'in adresinin ilçesini de.
kişi2'nin adresinin ilçesini de.

kişi3 diye bir kişi oluştur:
    adı "Kadir" olsun.
    yaşı 25 olsun.
    adresi diye bir adres oluştur:
        şehri "İstanbul" olsun.
        ilçesi "Kadıköy" olsun.
    tamamdır.
tamamdır.

kişi2 kişi3'e eşit mi? öyleyse:
    "esit:evet" de.
tamamdır.

kişi1 kişi2'den farklı mı? öyleyse:
    "farkli:evet" de.
tamamdır.

yas_artir işini kişi2 ile yap, sonucu kişi4 olarak aklında tut.
kişi4'ün yaşını de.
kişi2'nin yaşını de.

liste_k boş liste olsun.
liste_k'ya kişi1 ekle.
liste_k'ya kişi2 ekle.
liste_k'nın eleman sayısı de.

rehber boş sözlük olsun.
rehber["birinci"] kişi1 olsun.
rehber["birinci"]'nin veya doğrudan:
alınan, rehber["birinci"] olsun.
alınan'ın adını de.

şunu dene:
    geçici diye bir kişi oluştur:
        adı "Geçici" olsun.
        yaşı 10 olsun.
        adresi diye bir adres oluştur:
            şehri "İzmir" olsun.
            ilçesi "Konak" olsun.
        tamamdır.
    tamamdır.
    x, 10 / 0 olsun.
bir hata çıkarsa, hatayı sorun olarak aklında tut:
    "hata_temiz" de.
tamamdır.
"#,
    )
    .unwrap();
    // Not: yorum satırı olmayan `rehber["birinci"]'nin` satırını temiz tutalım!
    let src = std::fs::read_to_string(&ak)
        .unwrap()
        .replace("rehber[\"birinci\"]'nin veya doğrudan:\n", "");
    std::fs::write(&ak, src).unwrap();

    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let out = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "çıkış={}, stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines,
        vec![
            "Kadir",
            "30",
            "25",
            "Beşiktaş",
            "Kadıköy",
            "esit:evet",
            "farkli:evet",
            "26",
            "25",
            "2",
            "Kadir",
            "hata_temiz",
        ],
        "stdout={stdout}"
    );
}

#[test]
fn uctan_uca_cok_dosyali_moduller_ve_negatif_durumlar() {
    let dir = std::env::temp_dir().join("kadir_test_modul_8f");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("araçlar")).unwrap();

    std::fs::write(
        dir.join("kişiler.ak"),
        r#"
kişi diye bir tür tanımla:
    ad metin türünde olsun.
    yaş tam sayı türünde olsun.
tamamdır.
kişi türünü dışarıya aç.
"#,
    )
    .unwrap();

    std::fs::write(
        dir.join("araçlar/matematik.ak"),
        r#"
topla diye bir iş oluştur:
    birinci ve ikinci sayıları al.
    birinci + ikinci sonucunu geri ver.
tamamdır.
gizli diye bir iş oluştur:
    1 sonucunu geri ver.
tamamdır.
topla işini dışarıya aç.
"#,
    )
    .unwrap();

    let ana = dir.join("ana.ak");
    let exe = dir.join("program");
    std::fs::write(
        &ana,
        r#"
kişiler kütüphanesini kullan.
araçlar/matematik kütüphanesini kullan.

kadir diye kişiler kütüphanesindeki kişi oluştur:
    adı "Kadir" olsun.
    yaşı 25 olsun.
tamamdır.

kadir'in adını de.
kadir'in yaşını de.

matematik kütüphanesindeki topla işini 10 ve 20 ile yap, sonucu toplam olarak aklında tut.
toplam de.
"#,
    )
    .unwrap();

    let comp = Command::new(kadir_bin())
        .args(["derle", ana.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let out = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "çıkış={}, stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        vec!["Kadir", "25", "30"]
    );

    // Özel işe erişim hatası
    let gizli_ana = dir.join("gizli_ana.ak");
    std::fs::write(
        &gizli_ana,
        "araçlar/matematik kütüphanesini kullan.\nmatematik kütüphanesindeki gizli işini yap.\n",
    )
    .unwrap();
    let g_res = Command::new(kadir_bin())
        .args(["denetle", gizli_ana.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!g_res.status.success());
    let g_err = String::from_utf8_lossy(&g_res.stderr);
    assert!(g_err.contains("dışarıya açılmamış"), "stderr={g_err}");

    // Döngüsel bağımlılık (a -> b -> a)
    std::fs::write(dir.join("a.ak"), "b kütüphanesini kullan.\n").unwrap();
    std::fs::write(dir.join("b.ak"), "a kütüphanesini kullan.\n").unwrap();
    let cyc_res = Command::new(kadir_bin())
        .args(["denetle", dir.join("a.ak").to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!cyc_res.status.success());
    let cyc_err = String::from_utf8_lossy(&cyc_res.stderr);
    assert!(
        cyc_err.contains("Döngüsel modül bağımlılığı"),
        "stderr={cyc_err}"
    );

    // Güvenlik: proje klasörü dışına taşma (..)
    let sec_ana = dir.join("sec.ak");
    std::fs::write(
        &sec_ana,
        "\"../disari\" kütüphanesini disari olarak kullan.\n",
    )
    .unwrap();
    let sec_res = Command::new(kadir_bin())
        .args(["denetle", sec_ana.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!sec_res.status.success());
    let sec_err = String::from_utf8_lossy(&sec_res.stderr);
    assert!(sec_err.contains("Güvenlik hatası"), "stderr={sec_err}");

    // İsim çakışması (x/ortak ve y/ortak)
    std::fs::create_dir_all(dir.join("x")).unwrap();
    std::fs::create_dir_all(dir.join("y")).unwrap();
    std::fs::write(dir.join("x/ortak.ak"), "\"x\" de.\n").unwrap();
    std::fs::write(dir.join("y/ortak.ak"), "\"y\" de.\n").unwrap();
    let col_ana = dir.join("col.ak");
    std::fs::write(
        &col_ana,
        "x/ortak kütüphanesini kullan.\ny/ortak kütüphanesini kullan.\n",
    )
    .unwrap();
    let col_res = Command::new(kadir_bin())
        .args(["denetle", col_ana.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!col_res.status.success());
    let col_err = String::from_utf8_lossy(&col_res.stderr);
    assert!(col_err.contains("Modül adı çakışması"), "stderr={col_err}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cli_paket_dogrula_manifest_ve_kilit() {
    let dir = std::env::temp_dir().join("kadir_test_9b_paket_dogrula");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/ana.ak"), "\"merhaba\" de.\n").unwrap();
    std::fs::write(
        dir.join("kadir.toml"),
        r#"[paket]
ad = "ornek-paket"
kimlik = "org.kadir.ornek"
surum = "1.0.0"
tur = "kutuphane"
lisans = "MIT"
giris = "src/ana.ak"
"#,
    )
    .unwrap();

    let out = Command::new(kadir_bin())
        .args(["paket", "dogrula", dir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("Doğrulandı: ornek-paket 1.0.0"),
        "stdout={stdout}"
    );

    // Uyumsuz kilit dosyasında hata vermeli
    std::fs::write(
        dir.join("kadir.lock"),
        "kilit_surumu = 1\nmanifest_sha256 = \"0000000000000000000000000000000000000000000000000000000000000000\"\n",
    )
    .unwrap();
    let bad = Command::new(kadir_bin())
        .args(["paket", "dogrula", dir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!bad.status.success());
    let stderr = String::from_utf8_lossy(&bad.stderr);
    assert!(stderr.contains("K0427"), "stderr={stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn uctan_uca_sabit_degisken_ve_cow_alias() {
    let dir = std::env::temp_dir().join("kadir_test_12a_sabit_cow");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ak = dir.join("sabit_cow.ak");
    let exe = dir.join("sabit_cow");

    std::fs::write(
        &ak,
        r#"
sabit pi 3.14 olsun.
değişken yaş 25 olsun.
artık yaş 26 olsun.
yaş artık 27 olsun.
sabit iki_kat yaş * 2 olsun.

# Eski sözdizimi geriye dönük uyumlu (değiştirilebilir)
eski 10 olsun.
eskiyi 5 artır.

# Çalışma zamanında oluşan liste ve COW alias izolasyonu
meyveler boş liste olsun.
meyvelere "elma" ekle.
meyvelere "armut" ekle.

sabit sabit_liste meyveler olsun.
meyvelere "muz" ekle.

değişken alias_liste sabit_liste olsun.
alias_listeye "kiraz" ekle.

# İç içe kayıt + COW alias koruması
adres diye bir tür tanımla:
    ilçe metin türünde olsun.
tamamdır.

kişi diye bir tür tanımla:
    ad metin türünde olsun.
    adres adres türünde olsun.
tamamdır.

temel_kisi diye bir kişi oluştur:
    adı "Kadir" olsun.
    adresi diye bir adres oluştur:
        ilçesi "Beşiktaş" olsun.
    tamamdır.
tamamdır.

sabit sabit_kisi temel_kisi olsun.
değişken degisken_kisi sabit_kisi olsun.
degisken_kisi'nin adresinin ilçesi artık "Kadıköy" olsun.

# Çalışma zamanında oluşan sözlük ve COW alias izolasyonu
temel_sozluk boş sözlük olsun.
temel_sozluk["elma"] 10 olsun.
temel_sozluk["armut"] 20 olsun.

sabit sabit_sozluk temel_sozluk olsun.
temel_sozluk["muz"] 30 olsun.

değişken alias_sozluk sabit_sozluk olsun.
alias_sozluk["elma"] 99 olsun.
alias_sozluk["kiraz"] 40 olsun.
alias_sozluk'tan "armut" çıkar.

pi de.
yaş de.
iki_kat de.
eski de.
sabit_liste'nin eleman sayısı de.
alias_liste'nin eleman sayısı de.
sabit_kisi'nin adresinin ilçesini de.
degisken_kisi'nin adresinin ilçesini de.
sabit_sozluk'un eleman sayısı de.
sabit_sozluk["elma"] de.
sabit_sozluk["armut"] de.
alias_sozluk'un eleman sayısı de.
alias_sozluk["elma"] de.
"#,
    )
    .unwrap();

    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let run = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout);
    assert_eq!(
        out.trim(),
        "3,14\n27\n54\n15\n2\n3\nBeşiktaş\nKadıköy\n2\n10\n20\n2\n99"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn uctan_uca_enum_adt_kayit_modul_ve_cow() {
    let dir = std::env::temp_dir().join(format!(
        "kadir_enum_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();

    let mod_ak = dir.join("sekiller.ak");
    std::fs::write(
        &mod_ak,
        r#"
durum Renk:
    Kırmızı
    Rgb(r: tam sayı, g: tam sayı, b: tam sayı)
tamamdır.
Renk türünü dışarıya aç.

durum Şekil:
    Nokta
    Daire(yarıçap: ondalıklı sayı)
    Dikdörtgen(genişlik: ondalıklı sayı, yükseklik: ondalıklı sayı)
    Renkli(renk: Renk, etiket: metin)
tamamdır.
Şekil türünü dışarıya aç.
"#,
    )
    .unwrap();

    let ana_ak = dir.join("ana.ak");
    let exe = dir.join("ana_exe");
    std::fs::write(
        &ana_ak,
        r#"
sekiller kütüphanesini sk olarak kullan.

kutu diye bir tür tanımla:
    ad metin türünde olsun.
    şekil sk kütüphanesindeki Şekil türünde olsun.
tamamdır.

yansıt diye bir iş oluştur: s sayıyı al.
    s sonucunu geri ver.
tamamdır.

s1 sk::Şekil::Daire(yarıçap: 2.5) olsun.
s2 sk::Şekil::Dikdörtgen(3.0, 4.0) olsun.
s3 sk::Şekil::Nokta olsun.
s4 diye bir sk kütüphanesindeki Şekil'in Renkli durumunu oluştur:
    renk'i sk::Renk::Rgb(r: 10, g: 20, b: 30) olsun.
    etiket'i "güneş" olsun.
tamamdır.
s5 diye bir sk kütüphanesindeki Şekil'in Nokta durumunu oluştur.

k1 diye bir kutu oluştur:
    adı "kutu1" olsun.
    şekili s4 olsun.
tamamdır.

yansıt işini s4 ile yap, sonucu kopya_tmp olarak aklında tut.
sabit kopya kopya_tmp olsun.

liste [s1, s2, s3] olsun.
soz boş sözlük olsun.
soz["ilk"] s4 olsun.

s3 s5'e eşit mi? öyleyse: "doğru" de. değilse: "yanlış" de. tamamdır.
s1 s2'ye eşit mi? öyleyse: "doğru" de. değilse: "yanlış" de. tamamdır.
s4 kopya'ya eşit mi? öyleyse: "doğru" de. değilse: "yanlış" de. tamamdır.
s1 s3'ten farklı mı? öyleyse: "doğru" de. değilse: "yanlış" de. tamamdır.
k1'in şekili s4'e eşit mi? öyleyse: "doğru" de. değilse: "yanlış" de. tamamdır.
liste'nin eleman sayısı de.
soz'un eleman sayısı de.
"#,
    )
    .unwrap();

    let comp = Command::new(kadir_bin())
        .args([
            "derle",
            ana_ak.to_str().unwrap(),
            "-o",
            exe.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let run = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout);
    assert_eq!(out.trim(), "doğru\nyanlış\ndoğru\ndoğru\ndoğru\n3\n1");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn uctan_uca_esle_desen_esleme_ve_cow() {
    let dir = std::env::temp_dir().join(format!(
        "kadir_esle_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();

    let mod_ak = dir.join("tipler.ak");
    std::fs::write(
        &mod_ak,
        r#"
durum Renk:
    Kırmızı
    Rgb(r: tam sayı, g: tam sayı, b: tam sayı)
tamamdır.
Renk türünü dışarıya aç.

durum Paket:
    Sıfır
    Sayılı(değer: tam sayı)
    Listeli(ad: metin, öğeler: tam sayı listesi)
    Renkli(renk: Renk, etiket: metin)
tamamdır.
Paket türünü dışarıya aç.
"#,
    )
    .unwrap();

    let ana_ak = dir.join("ana.ak");
    let exe = dir.join("ana_exe");
    std::fs::write(
        &ana_ak,
        r#"
tipler kütüphanesini tp olarak kullan.

puan_hesapla diye bir iş oluştur: p sayıyı al.
    p eşle:
        tp::Paket::Sıfır =>
            0 sonucunu geri ver.
        tp::Paket::Sayılı(d) =>
            d * 2 sonucunu geri ver.
        tp::Paket::Listeli(ad: a, öğeler: l) =>
            l'ye 99 ekle.
            l'nin eleman sayısı sonucunu geri ver.
        tp::Paket::Renkli(tp::Renk::Kırmızı, etiket) =>
            100 sonucunu geri ver.
        tp::Paket::Renkli(tp::Renk::Rgb(k, y, m), _) =>
            k + y + m sonucunu geri ver.
    tamamdır.
    -1 sonucunu geri ver.
tamamdır.

orijinal_liste [1, 2, 3] olsun.
p1 tp::Paket::Sıfır olsun.
p2 tp::Paket::Sayılı(21) olsun.
p3 tp::Paket::Listeli(ad: "sayılar", öğeler: orijinal_liste) olsun.
p4 tp::Paket::Renkli(tp::Renk::Kırmızı, "k") olsun.
p5 tp::Paket::Renkli(tp::Renk::Rgb(10, 20, 30), "rgb") olsun.

puan_hesapla işini p1 ile yap, sonucu s1 olarak aklında tut.
puan_hesapla işini p2 ile yap, sonucu s2 olarak aklında tut.
puan_hesapla işini p3 ile yap, sonucu s3 olarak aklında tut.
puan_hesapla işini p4 ile yap, sonucu s4 olarak aklında tut.
puan_hesapla işini p5 ile yap, sonucu s5 olarak aklında tut.

s1 de.
s2 de.
s3 de.
s4 de.
s5 de.

# COW koruması: puan_hesapla içinde l'ye 99 eklenmesi p3 içindeki listeyi değiştirmemeli
p3 eşle:
    tp::Paket::Listeli(ad, öğeler) =>
        öğeler'in eleman sayısı de.
    _ =>
        0 de.
tamamdır.

# Döngü + eşle + hata yakalama
paketler [p1, p2] olsun.
paketler'in her birini pkt olarak aklında tut:
    pkt eşle:
        tp::Paket::Sıfır =>
            "boş" de.
        tp::Paket::Sayılı(n) =>
            şunu dene:
                sonuc 100 // (n - 21) olsun.
                sonuc de.
            bir hata çıkarsa, hatayı h olarak aklında tut:
                "yakalandı" de.
            tamamdır.
        _ =>
            "diğer" de.
    tamamdır.
tamamdır.
"#,
    )
    .unwrap();

    let comp = Command::new(kadir_bin())
        .args([
            "derle",
            ana_ak.to_str().unwrap(),
            "-o",
            exe.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let run = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout);
    assert_eq!(out.trim(), "0\n42\n4\n100\n60\n3\nboş\nyakalandı");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn uctan_uca_secenek_ve_sonuc_elf() {
    let dir = std::env::temp_dir().join(format!(
        "kadir_secenek_sonuc_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();

    let ak = dir.join("ana.ak");
    let exe = dir.join("ana_exe");
    std::fs::write(
        &ak,
        r#"
güvenli_böl diye bir iş oluştur: a ve b sayıları al.
    b 0'a eşit mi? öyleyse:
        Sonuç[tam sayı, metin]::Başarısız("sıfıra bölünemez") sonucunu geri ver.
    tamamdır.
    Sonuç[tam sayı, metin]::Başarılı(a // b) sonucunu geri ver.
tamamdır.

ikiye_katla_secenek diye bir iş oluştur: s sayıyı al.
    s eşle:
        Seçenek::Var(v) =>
            Seçenek::Var(v * 2) sonucunu geri ver.
        Seçenek::Yok =>
            Seçenek[tam sayı]::Yok sonucunu geri ver.
    tamamdır.
    Seçenek[tam sayı]::Yok sonucunu geri ver.
tamamdır.

s1 Seçenek::Var(21) olsun.
s2 Seçenek[tam sayı]::Yok olsun.

ikiye_katla_secenek işini s1 ile yap, sonucu d1 olarak aklında tut.
ikiye_katla_secenek işini s2 ile yap, sonucu d2 olarak aklında tut.

d1 eşle:
    Seçenek::Var(x) =>
        x de.
    Seçenek::Yok =>
        -1 de.
tamamdır.

d2 eşle:
    Seçenek::Var(x) =>
        x de.
    Seçenek::Yok =>
        -1 de.
tamamdır.

güvenli_böl işini 20 ve 4 ile yap, sonucu r1 olarak aklında tut.
güvenli_böl işini 20 ve 0 ile yap, sonucu r2 olarak aklında tut.

sonuçlar [r1, r2] olsun.
sonuçlar'ın her birini r olarak aklında tut:
    r eşle:
        Sonuç::Başarılı(v) =>
            v de.
        Sonuç::Başarısız(h) =>
            h de.
    tamamdır.
tamamdır.
"#,
    )
    .unwrap();

    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let run = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout);
    assert_eq!(out.trim(), "42\n-1\n5\nsıfıra bölünemez");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn uctan_uca_ic_ice_parametrik_adt_ve_kayit() {
    let dir = std::env::temp_dir().join(format!(
        "kadir_ic_ice_12d_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();

    let ak = dir.join("ana.ak");
    let exe = dir.join("ana_exe");
    std::fs::write(
        &ak,
        r#"
kayıt_kutu diye bir tür tanımla:
    değer Seçenek[Seçenek[tam sayı]] türünde olsun.
    durum_sonucu Sonuç[Seçenek[tam sayı], metin] türünde olsun.
tamamdır.

ic1 Seçenek::Var(Seçenek::Var(77)) olsun.
ic2 Seçenek[Seçenek[tam sayı]]::Var(Seçenek[tam sayı]::Yok) olsun.
ic3 Seçenek[Seçenek[tam sayı]]::Yok olsun.

son1 Sonuç[Seçenek[tam sayı], metin]::Başarılı(Seçenek::Var(15)) olsun.
son2 Sonuç[Seçenek[tam sayı], metin]::Başarısız("yetersiz") olsun.

k1 diye bir kayıt_kutu oluştur:
    değer'i ic1 olsun.
    durum_sonucu'nu son1 olsun.
tamamdır.

# Farklı tür parametreleriyle ayrı monomorphization (Seçenek[metin])
metin_secenek Seçenek::Var("merhaba") olsun.
metin_secenek eşle:
    Seçenek::Var(m) =>
        m de.
    Seçenek::Yok =>
        "boş" de.
tamamdır.

elemanlar [ic1, ic2, ic3] olsun.
elemanlar'ın her birini eleman olarak aklında tut:
    eleman eşle:
        Seçenek::Var(Seçenek::Var(n)) =>
            n de.
        Seçenek::Var(Seçenek::Yok) =>
            0 de.
        Seçenek::Yok =>
            -1 de.
    tamamdır.
tamamdır.

k1'in durum_sonucu eşle:
    Sonuç::Başarılı(Seçenek::Var(v)) =>
        v de.
    Sonuç::Başarılı(Seçenek::Yok) =>
        0 de.
    Sonuç::Başarısız(h) =>
        h de.
tamamdır.

son2 eşle:
    Sonuç::Başarılı(_) =>
        "ok" de.
    Sonuç::Başarısız(h) =>
        h de.
tamamdır.
"#,
    )
    .unwrap();

    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let run = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout);
    assert_eq!(out.trim(), "merhaba\n77\n0\n-1\n15\nyetersiz");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn asama12e_kapama_ve_yuksek_dereceli_isler_native_ve_sizinti_yok() {
    let dir = std::env::temp_dir().join("kadir_12e_native_test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ak = dir.join("kapama_test.ak");
    let exe = dir.join("kapama_test");

    std::fs::write(
        &ak,
        r#"
topla diye bir iş oluştur: a ve b sayıları al.
    a + b sonucunu geri ver.
tamamdır.

cift_mi diye bir iş oluştur: x sayıyı al.
    x % 2 0'a eşit sonucunu geri ver.
tamamdır.

uygula diye bir iş oluştur: f ve değer değerleri al.
    f işini değer ile yap, sonucu s olarak aklında tut.
    s sonucunu geri ver.
tamamdır.

ekleyici_yap diye bir iş oluştur: taban sayıyı al.
    bir iş olarak x tam sayı alıp x + taban sonucunu veren iş sonucunu geri ver.
tamamdır.

Kutu diye bir tür tanımla:
    etiket metin türünde olsun.
    değer tam sayı türünde olsun.
tamamdır.

durum Sonucum:
    Dolu(değer: tam sayı)
    BosHal
tamamdır.

değişken dış_sayı 10 olsun.
kayıt_örnek diye bir Kutu oluştur:
    etiket "kutu" olsun.
    değer 5 olsun.
tamamdır.
durum_örnek Sonucum::Dolu(7) olsun.
metin_örnek "selam" olsun.

yakalayan bir iş olarak x tam sayı alıp:
    durum_ek 0 olsun.
    durum_örnek eşle:
        Sonucum::Dolu(v) =>
            durum_ek artık v olsun.
        Sonucum::BosHal =>
            durum_ek artık 0 olsun.
    tamamdır.
    dış_sayı + kayıt_örnek'in değeri + durum_ek + x sonucunu geri ver.
tamamdır.

dış_sayı artık 999 olsun.

yakalayan işini 3 ile yap, sonucu y_sonuc olarak aklında tut.
y_sonuc de.

iki_katı (x tam sayı alıp x * 2) olsun.
uygula işini iki_katı ve 9 ile yap, sonucu u_sonuc olarak aklında tut.
u_sonuc de.

ekleyici_yap işini 100 ile yap, sonucu ekle100 olarak aklında tut.
ekle100 işini 23 ile yap, sonucu e_sonuc olarak aklında tut.
e_sonuc de.

sayılar [1, 2, 3, 4, 5, 6] olsun.
sayılar'ı cift_mi işi ile süz, sonucu çiftler olarak aklında tut.
çiftler'i (n alıp n * 10) ile dönüştür, sonucu onluklar olarak aklında tut.
onluklar'ı 0 başlangıcıyla topla işi ile katla, sonucu toplam olarak aklında tut.
toplam de.
sayılar'ın eleman sayısı de.

selamlayıcı bir iş olarak isim metin alıp:
    "{metin_örnek} {isim}" de.
tamamdır.
selamlayıcı işini "Kadir" ile yap.

f1 (x tam sayı alıp x + 1) olsun.
f2 (x tam sayı alıp x + 2) olsun.
kapanimlar [f1, f2] olsun.
kopya kapanimlar olsun.
kopya'ya (x tam sayı alıp x + 3) ekle.

liste_calistir bir iş olarak x tam sayı alıp:
    topla_adim 0 olsun.
    i 1 olsun.
    sınır kapanimlar'ın eleman sayısı olsun.
    i sınır'dan küçük veya i sınır'a eşit olduğu sürece şunu yap:
        fn_item kapanimlar[i] olsun.
        fn_item işini x ile yap, sonucu r olarak aklında tut.
        topla_adim artık topla_adim + r olsun.
        i'yi 1 artır.
    tamamdır.
    topla_adim sonucunu geri ver.
tamamdır.

liste_calistir işini 10 ile yap, sonucu dag_sonuc olarak aklında tut.
dag_sonuc de.
kopya'nın eleman sayısı de.

şunu dene:
    sayılar'ı (x alıp 100 / (x - 2)) ile dönüştür, sonucu hatali olarak aklında tut.
bir hata çıkarsa, hatayı sorun olarak aklında tut:
    "yakalandı" de.
tamamdır.
"bitti" de.
"#,
    )
    .unwrap();

    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let run = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout);
    assert_eq!(
        out.trim(),
        "25\n18\n123\n120\n6\nselam Kadir\n23\n3\nyakalandı\nbitti"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn asama12e_polimorfik_is_referansi_ve_derinlik_siniri() {
    let dir = std::env::temp_dir().join("kadir_12e_poly_depth_test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ak = dir.join("poly_depth.ak");
    let exe = dir.join("poly_depth");

    std::fs::write(
        &ak,
        r#"
topla diye bir iş oluştur: a ve b sayıları al.
    a + b sonucunu geri ver.
tamamdır.

ikili_yap diye bir iş oluştur: f, x ve y değerleri al.
    f işini x ve y ile yap, sonucu s olarak aklında tut.
    s sonucunu geri ver.
tamamdır.

tam_sayılar [1, 2, 3, 4] olsun.
tam_sayılar'ı 0 başlangıcıyla topla işi ile katla, sonucu t_top olarak aklında tut.
t_top de.

ondalik_sayılar [1.5, 2.5, 3.0] olsun.
ondalik_sayılar'ı 0.0 başlangıcıyla topla işi ile katla, sonucu o_top olarak aklında tut.
o_top de.

ikili_yap işini (x tam sayı ve y tam sayı alıp x * y) ve 6 ve 7 ile yap, sonucu carpim olarak aklında tut.
carpim de.
"#,
    )
    .unwrap();

    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let run = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout);
    assert_eq!(out.trim(), "10\n7,0\n42");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn asama12f_a_genel_kayit_enum_ve_oz_yinelemeli_bagli_liste() {
    let dir = std::env::temp_dir().join("kadir_12f_a_native_test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ak = dir.join("genel_turler.ak");
    let exe = dir.join("genel_turler");

    std::fs::write(
        &ak,
        r#"
Kutu[T] diye bir tür tanımla:
    değer T türünde olsun.
    etiket metin türünde olsun.
tamamdır.

Çift[A, B] diye bir tür tanımla:
    ilk A türünde olsun.
    ikinci B türünde olsun.
tamamdır.

DiziKutusu[eleman] diye bir tür tanımla:
    öğeler Liste[eleman] türünde olsun.
    varsayılan Seçenek[eleman] türünde olsun.
tamamdır.

durum SonucKutusu[T, H]:
    Dolu(değer: T)
    Hatalı(mesaj: H)
    BosHal
tamamdır.

durum BağlıListe[T]:
    ListeBos
    Dugum(deger: T, sonraki: BağlıListe[T])
tamamdır.

durum CiftAgac[T]:
    Yaprak
    Dal(deger: T, diger: TekAgac[T])
tamamdır.

durum TekAgac[T]:
    Son
    Adim(deger: T, alt: CiftAgac[T])
tamamdır.

k_tam diye bir Kutu[tam sayı] oluştur:
    değer 42 olsun.
    etiket "tam" olsun.
tamamdır.
k_tam'ın değeri de.

k_metin diye bir Kutu[metin] oluştur:
    değer "merhaba" olsun.
    etiket "yazı" olsun.
tamamdır.
k_metin'in değeri de.

k_cikarim diye bir Kutu oluştur:
    değer 77 olsun.
    etiket "otomatik" olsun.
tamamdır.
k_cikarim'ın değeri de.

k_ic diye bir Kutu[Kutu[metin]] oluştur:
    değer k_metin olsun.
    etiket "iç" olsun.
tamamdır.
k_ic'in değeri'nin değeri de.

cift1 diye bir Çift[tam sayı, metin] oluştur:
    ilk 9 olsun.
    ikinci "dokuz" olsun.
tamamdır.
cift1'in ikinci de.

dk1 diye bir DiziKutusu[Seçenek[tam sayı]] oluştur:
    öğeler [Seçenek[tam sayı]::Var(100)] olsun.
    varsayılan Seçenek[Seçenek[tam sayı]]::Yok olsun.
tamamdır.
dk_ogeler dk1'in öğeler olsun.
dk_ogeler'in eleman sayısı de.

sk1 SonucKutusu[tam sayı, metin]::Dolu(55) olsun.
sk1 eşle:
    SonucKutusu::Dolu(d) =>
        d de.
    SonucKutusu::Hatalı(m) =>
        m de.
    SonucKutusu::BosHal =>
        0 de.
tamamdır.

bl BağlıListe[tam sayı]::Dugum(10, BağlıListe[tam sayı]::Dugum(20, BağlıListe[tam sayı]::ListeBos)) olsun.
bl eşle:
    BağlıListe::Dugum(ilk_v, kuyruk) =>
        ilk_v de.
        kuyruk eşle:
            BağlıListe::Dugum(ikinci_v, _) =>
                ikinci_v de.
            BağlıListe::ListeBos =>
                0 de.
        tamamdır.
    BağlıListe::ListeBos =>
        0 de.
tamamdır.

ca CiftAgac[tam sayı]::Dal(33, TekAgac[tam sayı]::Adim(44, CiftAgac[tam sayı]::Yaprak)) olsun.
ca eşle:
    CiftAgac::Dal(v, _) =>
        v de.
    CiftAgac::Yaprak =>
        0 de.
tamamdır.

lk1 diye bir Kutu[Liste[tam sayı]] oluştur:
    değer [1, 2, 3] olsun.
    etiket "liste" olsun.
tamamdır.
lk2 lk1 olsun.
lk2_l lk2'nin değeri olsun.
lk2_l'ye 4 ekle.
lk2'nin değeri artık lk2_l olsun.
lk1_l lk1'in değeri olsun.
lk1_l'nin eleman sayısı de.
lk2_l2 lk2'nin değeri olsun.
lk2_l2'nin eleman sayısı de.
"#,
    )
    .unwrap();

    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let run = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout);
    assert_eq!(
        out.trim(),
        "42\nmerhaba\n77\nmerhaba\ndokuz\n1\n55\n10\n20\n33\n3\n4"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn asama12f_b_genel_isler_native_ve_sizinti_yok() {
    let dir = std::env::temp_dir().join("kadir_12f_b_native_test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ak = dir.join("genel_isler.ak");
    let exe = dir.join("genel_isler");

    std::fs::write(
        &ak,
        r#"
Kutu[T] diye bir tür tanımla:
    değer T türünde olsun.
    etiket metin türünde olsun.
tamamdır.

Çift[A, B] diye bir tür tanımla:
    ilk A türünde olsun.
    ikinci B türünde olsun.
tamamdır.

durum BağlıListe[T]:
    ListeBos
    Dugum(deger: T, sonraki: BağlıListe[T])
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

çiftle[A, B] diye bir iş oluştur:
    a A değeri ve b B değeri al.
    c diye bir Çift[A, B] oluştur:
        ilk a olsun.
        ikinci b olsun.
    tamamdır.
    c sonucunu geri ver.
tamamdır.

bos_secenek[T] diye bir iş oluştur:
    Seçenek[T]::Yok sonucunu geri ver.
tamamdır.

sonuc_sar[T] diye bir iş oluştur:
    x T değeri al.
    Sonuç[T, metin]::Başarılı(x) sonucunu geri ver.
tamamdır.

cift_kutula[T] diye bir iş oluştur:
    x T değeri al.
    kutula işini x ile yap, sonucu ic olarak aklında tut.
    kutula işini ic ile yap, sonucu dis olarak aklında tut.
    dis sonucunu geri ver.
tamamdır.

liste_uzunluk[T] diye bir iş oluştur:
    bl BağlıListe[T] değeri al.
    bl eşle:
        BağlıListe::ListeBos =>
            0 sonucunu geri ver.
        BağlıListe::Dugum(_, kuyruk) =>
            liste_uzunluk işini kuyruk ile yap, sonucu alt olarak aklında tut.
            1 + alt sonucunu geri ver.
    tamamdır.
tamamdır.

uygula_genel[T, U] diye bir iş oluştur:
    f (T -> U) değeri ve x T değeri al.
    f işini x ile yap, sonucu s olarak aklında tut.
    s sonucunu geri ver.
tamamdır.

kapama_uret[T] diye bir iş oluştur:
    sabit_deger T değeri al.
    bir iş olarak y tam sayı alıp sabit_deger sonucunu veren iş sonucunu geri ver.
tamamdır.

kutula işini 42 ile yap, sonucu k_tam olarak aklında tut.
k_tam'ın değeri de.

kutula işini "merhaba" ile yap, sonucu k_metin olarak aklında tut.
k_metin'in değeri de.

aynı_mı işini 10 ve 10 ile yap, sonucu e1 olarak aklında tut.
e1 de.
aynı_mı işini "a" ve "b" ile yap, sonucu e2 olarak aklında tut.
e2 de.

orijinal [1, 2, 3] olsun.
kopyala_liste işini orijinal ile yap, sonucu kopya olarak aklında tut.
kopya'ya 4 ekle.
orijinal'in eleman sayısı de.
kopya'nın eleman sayısı de.

kutudan_seceneğe işini k_tam ile yap, sonucu sec1 olarak aklında tut.
sec1 eşle:
    Seçenek::Var(v) =>
        v de.
    Seçenek::Yok =>
        0 de.
tamamdır.

bos_secenek[tam sayı] işini yap, sonucu sec2 olarak aklında tut.
sec2 eşle:
    Seçenek::Var(v) =>
        v de.
    Seçenek::Yok =>
        -1 de.
tamamdır.

sonuc_sar işini 88 ile yap, sonucu sr1 olarak aklında tut.
sr1 eşle:
    Sonuç::Başarılı(v) =>
        v de.
    Sonuç::Başarısız(h) =>
        h de.
tamamdır.

çiftle işini 7 ve "yedi" ile yap, sonucu cf1 olarak aklında tut.
cf1'in ikinci de.

cift_kutula işini 55 ile yap, sonucu ck1 olarak aklında tut.
ck1'in değeri'nin değeri de.

bl BağlıListe[tam sayı]::Dugum(1, BağlıListe[tam sayı]::Dugum(2, BağlıListe[tam sayı]::Dugum(3, BağlıListe[tam sayı]::ListeBos))) olsun.
liste_uzunluk işini bl ile yap, sonucu bl_uz olarak aklında tut.
bl_uz de.

uygula_genel işini (n tam sayı alıp n * 3) ve 11 ile yap, sonucu ug1 olarak aklında tut.
ug1 de.

f_kutu kutula[tam sayı] işi olsun.
f_kutu işini 91 ile yap, sonucu fk_res olarak aklında tut.
fk_res'in değeri de.

sayilar [5, 6] olsun.
sayilar'ı kutula işi ile dönüştür, sonucu kutular olarak aklında tut.
k_ilk kutular[1] olsun.
k_ilk'in değeri de.

kapama_uret işini "kalıcı" ile yap, sonucu kap1 olarak aklında tut.
kap1 işini 0 ile yap, sonucu kap_res olarak aklında tut.
kap_res de.

şunu dene:
    k_hata kutula[tam sayı] işi olsun.
    bölüm 10 / 0 olsun.
bir hata çıkarsa, hatayı sorun olarak aklında tut:
    "temiz" de.
tamamdır.
"bitti" de.
"#,
    )
    .unwrap();

    let comp = Command::new(kadir_bin())
        .args(["derle", ak.to_str().unwrap(), "-o", exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "{}",
        String::from_utf8_lossy(&comp.stderr)
    );

    let run = Command::new(&exe)
        .env("KADIR_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout);
    assert_eq!(
        out.trim(),
        "42\nmerhaba\ndoğru\nyanlış\n3\n4\n42\n-1\n88\nyedi\n55\n3\n33\n91\n5\nkalıcı\ntemiz\nbitti"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
