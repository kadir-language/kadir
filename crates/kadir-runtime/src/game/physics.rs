//! Aşama 7F: 2D Çarpışma ve Sabit Zaman Adımlı Fizik.

/// İki eksen hizalı dikdörtgenin (x, y, w, h) çarpışıp çarpışmadığını döndürür.
#[unsafe(no_mangle)]
pub extern "C" fn kadir_oyun_dikdortgen_carpisma(
    x1: f64,
    y1: f64,
    w1: f64,
    h1: f64,
    x2: f64,
    y2: f64,
    w2: f64,
    h2: f64,
) -> u8 {
    let hit = x1 < x2 + w2 && x1 + w1 > x2 && y1 < y2 + h2 && y1 + h1 > y2;
    u8::from(hit)
}

/// İki dairenin (merkez x, y, yarıçap r) çarpışıp çarpışmadığını döndürür.
#[unsafe(no_mangle)]
pub extern "C" fn kadir_oyun_daire_carpisma(
    x1: f64,
    y1: f64,
    r1: f64,
    x2: f64,
    y2: f64,
    r2: f64,
) -> u8 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let r_sum = r1 + r2;
    u8::from(dx * dx + dy * dy <= r_sum * r_sum)
}

/// İki nokta arasındaki Öklid mesafesi.
#[unsafe(no_mangle)]
pub extern "C" fn kadir_oyun_mesafe(x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt()
}
