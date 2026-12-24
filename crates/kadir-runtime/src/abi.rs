//! Derleyici ile Runtime arasındaki kararlı sözleşme (ABI).

/// Derleyici ile Runtime'ın uyumlu olduğunu doğrulamak için.
pub const ABI_SURUMU: u32 = 1;

/// Ölümsüz (hiç serbest bırakılmayan) nesneler için sayaç değeri: derleme zamanı sabit metinler.
pub const RC_OLUMSUZ: u32 = u32::MAX;
/// `KadirMetin::tur` değeri.
pub const TUR_METIN: u32 = 1;
pub const TUR_LISTE: u32 = 2;
pub const TUR_SOZLUK: u32 = 3;
pub const TUR_JSON: u32 = 4;
pub const TUR_HTTP_CEVAP: u32 = 5;
pub const TUR_KAYIT: u32 = 6;
pub const TUR_DURUM: u32 = 7;
pub const TUR_KAPAMA: u32 = 8;

pub const ELEM_TAM: u8 = 0;
pub const ELEM_ONDALIK: u8 = 1;
pub const ELEM_MANTIK: u8 = 2;
pub const ELEM_HEAP: u8 = 3;

pub const KOD_SIFIRA_BOLME: i32 = 1;
pub const KOD_TASMA: i32 = 2;
pub const KOD_NEGATIF_TEKRAR: i32 = 3;
pub const KOD_SIRA_YOK: i32 = 4;
pub const KOD_ELEMAN_YOK: i32 = 5;
pub const KOD_ANAHTAR_YOK: i32 = 6;
pub const KOD_GIRDI_SONU: i32 = 7;
pub const KOD_GECERSIZ_UTF8: i32 = 8;
pub const KOD_GECERSIZ_SAYI: i32 = 9;
pub const KOD_YIGIN_TASMASI: i32 = 10;
pub const KOD_DOSYA: i32 = 11;

/// Tüm heap nesnelerinin ortak başlığı.
#[repr(C)]
pub struct KadirBaslik {
    pub rc: u32,
    pub tur: u32,
}

/// Opak metin tutamacının bellek düzeni. Derleyici sabit metinler için bu düzeni **statik veri**
/// olarak üretir; ileride yığın metinleri aynı başlıkla başlar (docs/RUNTIME.md §2).
#[repr(C)]
pub struct KadirMetin {
    pub rc: u32,
    pub tur: u32,
    /// UTF-8 bayt sayısı (grafem sayısı DEĞİL).
    pub uzunluk: u64,
    pub veri: *const u8,
}

pub fn hata_mesaji(kod: i32) -> &'static str {
    match kod {
        KOD_SIFIRA_BOLME => "Sıfıra bölemem.",
        KOD_TASMA => {
            "Sayı çok büyüdü; tam sayılar 64 bit işaretli aralığa (en fazla 9223372036854775807) sığmalı."
        }
        KOD_NEGATIF_TEKRAR => "Tekrar sayısı negatif olamaz.",
        KOD_SIRA_YOK => "Listede istediğin sırada bir eleman yok.",
        KOD_ELEMAN_YOK => "Listede çıkarmak istediğin elemanı bulamadım.",
        KOD_ANAHTAR_YOK => "Sözlükte istediğin anahtarı bulamadım.",
        KOD_GIRDI_SONU => "Kullanıcı girdisi bekleniyordu ama girdi sona erdi.",
        KOD_GECERSIZ_UTF8 => "Girdi geçerli UTF-8 metni değil.",
        KOD_GECERSIZ_SAYI => "Geçerli bir sayı girilmedi.",
        KOD_YIGIN_TASMASI => "Çok fazla iç içe iş çağrısı yapıldı; sonsuz özyineleme olabilir.",
        KOD_DOSYA => "Dosya veya klasör işlemi başarısız oldu.",
        _ => "bilinmeyen bir hata oluştu.",
    }
}
