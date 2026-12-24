# KADİR Gramer Belgesi 0.1 (TASARIM)

## 1. Temel yaklaşım: Türkçe fiil sonda (SOV) olduğundan **cümle-önce, fiil-ile-sınıflandır**
Türkçede yüklem cümlenin sonundadır. Bu, ayrıştırmayı kolaylaştırır:
1. **Cümle bölme:** Lexer sözcük akışını `.`, `:`, `?` sınırlarında cümlelere ayırır (`3.5` ve `"..."` içindeki noktalar sınır değildir).
2. **Başlık sınıflandırma:** Cümlenin **son (ve gerekirse sondan ikinci) sabit sözcüğü** (`olsun`, `de`, `ekle`, `çıkar`, `artır`, `yap`, `oku`, `sor`, `yaz`, `mü/mi/mı/mu`, `öyleyse`, …) hangi kalıp ailesi olduğunu söyler.
3. **Kalıp ayrıştırma:** Seçilen kalıp, argümanlarını sol-önce özyinelemeli iniş ile ayrıştırır.
Bu sayede ayrıştırıcı **LL(1)'e yakın**, geri izleme gerektirmez, her kalıp için özel hata mesajı verebilir.

**Neden LALRPOP/Chumsky değil:** bkz. DECISIONS D-05. Kısaca: kalıp ailesi sözcük-bağlamlıdır ve hata mesajı kalıba özeldir; elle yazılmış özyinelemeli iniş + kalıp tablosu hem bağımlılıksız hem en iyi hata kalitesini verir. LALRPOP **araç olarak** Aşama 1'de grameri çakışma denetimi için ayrı bir test aracı olarak kullanılabilir (üretimde değil) — opsiyonel.

## 2. Sözcük birimleri (token)
| Tür | Biçim | Not |
|---|---|---|
| `Sözcük` | harf `(harf|rakam|_)*` | Türkçe harfler dâhil; NFC. Çözümleme aşamasında anahtar sözcük/ad/ekli ad olabilir |
| `KesmeliSözcük` | `Sözcük ' ek` (ör. `Ankara'dan`) | `'` ve `’` (U+2019) eşdeğer |
| `Sayı` | `rakam+` · `rakam+ . rakam+` | |
| `KesmeliSayı` | `Sayı ' ek` (ör. `18'den`, `2'nci`) | |
| `Metin` | `" … "`, kaçış `\n \t \r \" \\ \{`, içinde `{ad}` yerleştirme | satır sonu içerebilir (çok satırlı metin) |
| Noktalama | `. , : ? ( ) [ ]` ve `+ - * / // % ` | |
| Yorum | `# … satır sonu` | |
Her token `[başlangıç,bitiş)` bayt ofseti + satır/sütun taşır (sütun = grafem değil *kod noktası* sayısı, hata gösteriminde sekme 1 sütun). Geçersiz karakter → `Hata` token'ı (lexer durmaz; çoklu hata raporlanır).

## 3. Ayrılmış sözcükler (sert) — değişken adı olamaz
`olsun artık de tamamdır öyleyse yoksa değilse ve veya değil doğru yanlış yok boş`
Fiiller: `ekle çıkar artır azalt sırala boşalt ara oku yaz sor yap dene geri ver çık geç`
Soru ekleri: `mi mı mu mü`
**Yumuşak (bağlamsal) sözcükler** (yalnızca kalıpta beklendikleri yerde anlam kazanır, değişken adı olabilir): `kere sürece her birini aklında tut olarak biçiminde sayı metin liste sözlük tam ondalıklı eleman sayısı içeriğini şunu iş dosyasını dosyasına …`
> Önemli: Kılavuzda `sayı` bir **değişken adı** olarak kullanılıyor (`sayı 10'dan küçük …`). Bu yüzden `sayı`, `liste`, `metin` sert anahtar sözcük **olamaz**.
Her gerçek çakışma, ayrılmış kelimeyi değişken adı yapmaya çalışınca Türkçe hata verir: "`de` kelimesi KADİR'de özel bir anlam taşıyor; değişken adı olarak kullanamazsın."

## 4. Cümle kalıpları (EBNF, özet; `[]` isteğe bağlı, `()*` tekrar, `|` seçenek)
```ebnf
program     = { deyim } ;
deyim       = basit "." | blok ;
(* ---- basit cümleler: fiil sonda, ayırt edici son sözcük ---- *)
basit       = tanım | yazdır | artırma | liste_işi | sözlük_işi | dosya_işi
            | girdi | iş_çağrısı | çıkış_işi ;
tanım       = [ "sabit" | "değişken" ] AD [","] ifade "olsun" (* yeni bağ *)
            | AD [","] "artık" ifade "olsun"                (* güncelleme *)
            | "artık" AD [","] ifade "olsun"                (* güncelleme *)
            | erişim [","] ifade "olsun" ;                  (* l[2], d["a"], l'in 2'nci elemanı *)
yazdır      = ifade "de" ;
artırma     = AD_BELIRTME ifade? ("artır" | "azalt") ;                (* ifade zorunlu: semantik hata *)
sonucu_tut  = "," ("sonucu"|"cevabı"|"içeriğini"|"sırasını") AD "olarak" [biçim] "aklında" "tut" ;
(* ---- bloklar ---- *)
blok        = koşul_bloğu | tekrar_bloğu | dene_bloğu | iş_tanımı | kayıt_tanımı | durum_tanımı | eşle_bloğu ;
durum_tanımı= "durum" AD ["tanımla"] ":" { VARYANT [ "(" alan {"," alan} ")" ] } "tamamdır" "." ;
durum_üret  = AD [","] ["diye" "bir"] [AD "kütüphanesindeki"] AD_İLGİ VARYANT ("durumunu"|"durumu") "oluştur" (":" { alan_ataması } "tamamdır" "." | ".") ;
eşle_bloğu  = ifade "eşle" ":" { desen "=>" { deyim } } "tamamdır" "." ;
desen       = "_" | AD | [AD "::"] AD "::" VARYANT [ "(" desen_alan {"," desen_alan} ")" ] ;
desen_alan  = [AD ":"] desen ;
koşul_bloğu = koşul_soru "öyleyse" ":" { deyim }
              { "yoksa" koşul_soru "öyleyse" ":" { deyim } }
              [ "değilse" ":" { deyim } ] "tamamdır" "." ;
koşul_soru  = koşul "?" ;
koşul       = ve_koşul { "veya" ve_koşul } ;
ve_koşul    = yan_tümce { "ve" yan_tümce } ;
yan_tümce   = ifade ek_alan yüklem [ "değil" ] ... | "(" koşul ")" ;   (* soru eki en sonda, tek *)
tekrar_bloğu= ifade "kere" "şunu" "yap" ":" { deyim } "tamamdır" "."
            | koşul_sıfat "sürece" "şunu" "yap" ":" { deyim } "tamamdır" "."
            | ek_alan_ad "her" "birini" AD ["ve" AD] "olarak" "aklında" "tut" ":" { deyim } "tamamdır" "." ;
(* ---- ifadeler: yalnızca sembolik aritmetik ---- *)
ifade       = toplam ; toplam = çarpım { ("+"|"-") çarpım } ;
çarpım      = tekli { ("*"|"/"|"//"|"%") tekli } ;
tekli       = ["-"] atom ;
atom        = SAYI | METİN | "doğru" | "yanlış" | "yok" | AD | "(" ifade ")"
            | erişim | "[" [ifade {"," ifade}] "]" | "boş" ("liste"|"sözlük")
            | AD_İLGİ "eleman" "sayısı" | iş_ifadesi ;
```
Tam ve güncel gramer Aşama 1'de `kadir-syntax` içinde kod olarak yaşar; bu belge normatif **anlam** tanımıdır. Dil Kılavuzu'ndaki her kalıp için `tests/parser/` altında **kabul** ve **ret** örneği zorunludur.

## 5. Çakışma ve belirsizlik analizi (bilinçli olarak aranan)
| # | Çakışma | Çözüm |
|---|---|---|
| G1 | `.` cümle sonu ↔ ondalık ↔ `2.` sıra sayısı | Ondalıkta iki yanda rakam şart. Sıra sayısı `2'nci`. `3. ` yazılırsa hata + öneri |
| G2 | `,` hem `AD, ifade olsun` hem liste/argüman ayıracı | `AD ,` yalnızca **cümlenin ilk sözcüğünden sonra** tanım virgülüdür; listede yalnız `[…]` içinde ayıraçtır |
| G3 | `ve` mantıksal ↔ argüman listesi | Koşul bağlamında mantıksal; argüman listesinde sıralama bağlacı. Koşul argümanı parantezli olmalı |
| G4 | `de` (yazdır) ↔ ek `-de` | `de` ayrı bir sözcüktür; ek asla boşlukla ayrılmaz. Bir **değişken adı** `de` olamaz |
| G5 | `AD ifade olsun` içinde `ifade` AD ile başlar (`a b olsun`) | İlk sözcük her zaman hedeftir; kalan **tam bir ifade** olmalıdır |
| G6 | `mü` bir sözcük ↔ değişken adı | `mi/mı/mu/mü` ayrılmış |
| G7 | `yaşı artır` ↔ değişken adı `yaşı` | Morfoloji (belirsizse hata) |
| G8 | `değil` ↔ `değilse` | Ayrı sözcük, ayrı ayrılmış |
| G9 | İç içe koşulda `tamamdır.` hangi bloğu kapatır? | Her blok açan cümle (`öyleyse:`, `yap:`, `tut:`, `oluştur:`, `dene:`) tam bir `tamamdır.` ister; en içten dışa eşleşir. **Boşta `değilse:` yoktur**: bir `değilse`, en yakın açık koşul bloğuna aittir |
| G10 | `yoksa X öyleyse` ↔ `yoksa` + iç içe yeni koşul | `yoksa` her zaman aynı zincirin kolu; iç içe koşul için kolun gövdesinde yeni `…mü? öyleyse:` yaz |

## 6. Fiil biçimleri (kapalı küme)
Yalnızca belirtilen kalıp biçimleri: emir kipi (`ekle`, `çıkar`, `artır`, `de`), 3.tekil istek (`olsun`, `dönsün` ⏳), `-DIK sürece` (`olduğu sürece`), `diye sor`, `-ince`/`-ken` yok. `ekler misin`, `ekleyelim`, `eklesin` **reddedilir**: "Bu biçimi tanımıyorum; `ekle` yazman yeterli."

## 7. Hata kurtarma
Cümle sınırlarında senkronize: bir cümlede hata bulunursa sonraki `.`/`tamamdır.`'a kadar atlanır, böylece **bir çalıştırmada birden çok hata** raporlanır. Çökme/panik yok; fuzz testi Aşama 1 kabul ölçütü.

## 8. Aşama 12E — Closure ve Yüksek Dereceli İş Kalıpları
- **Tek satırlı closure:** `bir iş olarak PARAM_LISTESI alıp İFADE sonucunu veren iş`
- **Kısa koleksiyon closure'ı:** `(PARAM_LISTESI alıp İFADE)` (gruplanmış koşul parantezinden depth-1 `alıp` ile ayrılır)
- **Çok satırlı closure:** `[sabit|değişken] AD [artık] bir iş olarak PARAM_LISTESI alıp: ... tamamdır.`
- **İsimli iş referansı:** `AD işi`
- **İş türü notasyonu (kayıt alanı / closure parametresi):** `(T1, T2 -> R)` veya `(T1 -> yok)`
- **Eager koleksiyon işlemleri:**
  - `L'yi PRED ile süz, sonucu OUT olarak aklında tut.`
  - `L'yi MAPPER ile dönüştür, sonucu OUT olarak aklında tut.`
  - `L'yi INIT başlangıcıyla FOLDER ile katla, sonucu OUT olarak aklında tut.`

## 9. Aşama 12F-A & 12F-B — Kullanıcı Tanımlı Genel Türler ve Genel İşler
- **Parametrik kayıt:** `AD[T, H] diye bir tür tanımla: ... tamamdır.` (`AD diye bir Kutu[tam sayı] oluştur:` veya çıkarımlı `AD diye bir Kutu oluştur:`)
- **Parametrik enum:** `durum AD[T, H]: ... tamamdır.`
- **Genel iş:** `AD[T, H] diye bir iş oluştur: x T değeri al. ... tamamdır.` (`girdi T listesi al.`, `f (T -> U) değeri al.`)
- **Genel iş çağrısı & referansı:** `AD[tam sayı] işini ... yap.` veya çıkarımlı `AD işini ... yap.`, birinci sınıf `AD[tam sayı] işi`.
