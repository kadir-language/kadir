# KADİR Asenkron Çalışma ve Eşzamanlılık Mimarisi (Aşama 5A)

## 1. Sorun Tanımı
Aşama 1–4 boyunca KADİR programları tek iş parçacıklı ve senkron çalışıyordu. Aşama 5 ile birlikte:
- HTTP istemcisi (`reqwest`), HTTP sunucusu (`axum` + `hyper`), WebSocket (`tokio-tungstenite`) ve veritabanı (`sqlx`) işlemleri eşzamanlı ve bloklamayan ağ G/Ç gerektirir.
- Kullanıcıya `async`, `await`, `Future` gibi Rust kavramları gösterilmez; kullanıcı doğal Türkçe cümleler yazar.

## 2. Seçilen Model: Tokio Reactor + Görev Başına İzole Yürütme
1. **Tek Paylaşımlı Tokio Runtime (`OnceLock<tokio::runtime::Runtime>`):**
   - `rt-multi-thread` + `time` + `net` + `sync` + `fs` özellikleri ile başlatılır.
   - HTTP sunucusu, WebSocket ve veritabanı havuzu bu reaktör üzerinde çalışır.
2. **İstek ve Bağlantı İşleyicileri:**
   - Gelen her HTTP isteği veya WebSocket bağlantısı Tokio reaktörü tarafından asenkron olarak kabul edilir (zaman aşımı, gövde boyutu sınırı, bağlantı sayısı sınırı, kontrollü kapanma `CancellationToken`/`watch` ile).
   - İstek/mesaj işleyicisi olarak derlenmiş Cranelift işlevi `tokio::task::spawn_blocking` üzerinde çalıştırılır; böylece Tokio ağ iş parçacıkları asla bloke edilmez.
   - Bir işleyici içinde yapılan ağ/veritabanı çağrıları `tokio::task::block_in_place(|| rt.block_on(...))` ile Tokio reaktörünü beklerken diğer görevler çalışmaya devam eder.
3. **Hata Yönetimi Güvenliği (`TLS` vs Asenkron Sınır):**
   - Asenkron `async fn` sınırları içinde **asla** `thread_local!` (`AKTIF_HATA`) kullanılmaz; tüm `async` işlemler `Result<T, String>` döndürür.
   - Hata yalnızca `block_on` / `block_in_place` dönüşünde, çağıran senkron Cranelift iş parçacığının `AKTIF_HATA` yuvasına yazılır.
   - Her `spawn_blocking` işleyici başlangıcında o iş parçacığının `AKTIF_HATA` ve `CAGRI_DERINLIGI` değerleri sıfırlanır.
4. **RC + COW Bellek Güvenliği (Görevler Arası Paylaşım):**
   - Mevcut atomik olmayan `Rc` tabanlı `KadirMetin`, `KadirListe` ve `KadirSozluk` nesneleri **görevler/iş parçacıkları arasında paylaşılmaz** (`!Send`).
   - Görevler arası taşınması gereken kaynaklar (HTTP yanıtı, JSON tutamacı, WebSocket bağlantısı, veritabanı havuzu) `Arc` + `u64` tutamaç tablosu (`Mutex<HashMap<u64, ...>>`) üzerinden yönetilir.
5. **Dosya G/Ç ve Bloklama Koruması:**
   - `dosya.rs` içindeki dosya işlemleri, aktif bir Tokio reaktörü içinden çağrıldığında `tokio::task::block_in_place` ile çalıştırılarak ağ iş parçacıklarının kilitlenmesi önlenir.
6. **Bağımlılık ve Özellik Kapıları:**
   - Ağ, JSON, HTTP, WebSocket, Veritabanı ve Wasm bağımlılıkları isteğe bağlı Cargo özellikleri (`json`, `web`, `db`) ile ayrılır; sade bir `"Merhaba" de.` programı gereksiz ağ kütüphanelerini bağlamak zorunda kalmaz.
