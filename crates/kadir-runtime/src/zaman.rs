//! Tarih, saat, zaman dilimi ve monotonik süre ölçümü.
//! Sistem saati (`SystemTime`) ile monotonik süre (`Instant`) birbirinden ayrılır.

use crate::abi::KadirMetin;
use crate::{hata_kur_mesaj, metin_slice, metin_yeni_rust};
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

static MONOTONIK_BASLANGIC: OnceLock<Instant> = OnceLock::new();

/// Program başlangıcından beri geçen monotonik milisaniye.
#[unsafe(no_mangle)]
pub extern "C" fn kadir_sure_ms() -> i64 {
    let bas = MONOTONIK_BASLANGIC.get_or_init(Instant::now);
    bas.elapsed().as_millis() as i64
}

fn yerel_ofset_sn(utc_sn: i64) -> i64 {
    #[cfg(unix)]
    {
        #[repr(C)]
        struct Tm {
            tm_sec: i32,
            tm_min: i32,
            tm_hour: i32,
            tm_mday: i32,
            tm_mon: i32,
            tm_year: i32,
            tm_wday: i32,
            tm_yday: i32,
            tm_isdst: i32,
            tm_gmtoff: i64,
            tm_zone: *const std::ffi::c_char,
        }
        unsafe extern "C" {
            fn localtime_r(timep: *const i64, result: *mut Tm) -> *mut Tm;
        }
        let mut tm = Tm {
            tm_sec: 0,
            tm_min: 0,
            tm_hour: 0,
            tm_mday: 0,
            tm_mon: 0,
            tm_year: 0,
            tm_wday: 0,
            tm_yday: 0,
            tm_isdst: 0,
            tm_gmtoff: 0,
            tm_zone: std::ptr::null(),
        };
        // SAFETY: `utc_sn` ve `tm` geçerli yığın değişkenleridir.
        let res = unsafe { localtime_r(&utc_sn, &mut tm) };
        if !res.is_null() {
            return tm.tm_gmtoff;
        }
    }
    0
}

/// Howard Hinnant civil_from_days: Unix epoch (1970-01-01 = 0) gün sayısından (yıl, ay, gün).
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + i64::from(m <= 2);
    (y, m as u32, d as u32)
}

/// Howard Hinnant days_from_civil: (yıl, ay, gün) -> Unix epoch gün sayısı.
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let d = d as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

fn ay_gun_sayisi(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn tarih_ayristir(s: &str) -> Option<(i64, u32, u32)> {
    let mut parts = s.trim().split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&m) || d < 1 || d > ay_gun_sayisi(y, m) {
        return None;
    }
    Some((y, m, d))
}

fn saat_ayristir(s: &str) -> Option<(u32, u32, u32)> {
    let mut parts = s.trim().split(':');
    let h: u32 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let sec: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || h >= 24 || m >= 60 || sec >= 60 {
        return None;
    }
    Some((h, m, sec))
}

fn simdiki_yerel_sn() -> (i64, i64) {
    let utc_sn = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let ofset = yerel_ofset_sn(utc_sn);
    (utc_sn + ofset, ofset)
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_su_anki_tarih() -> *mut KadirMetin {
    let (yerel, _) = simdiki_yerel_sn();
    let gunler = yerel.div_euclid(86_400);
    let (y, m, d) = civil_from_days(gunler);
    metin_yeni_rust(&format!("{y:04}-{m:02}-{d:02}"))
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_su_anki_saat() -> *mut KadirMetin {
    let (yerel, _) = simdiki_yerel_sn();
    let gun_sn = yerel.rem_euclid(86_400);
    let h = gun_sn / 3600;
    let m = (gun_sn % 3600) / 60;
    let s = gun_sn % 60;
    metin_yeni_rust(&format!("{h:02}:{m:02}:{s:02}"))
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_zaman_dilimi() -> *mut KadirMetin {
    let (_, ofset) = simdiki_yerel_sn();
    let sign = if ofset >= 0 { '+' } else { '-' };
    let abs = ofset.abs();
    let h = abs / 3600;
    let m = (abs % 3600) / 60;
    metin_yeni_rust(&format!("{sign}{h:02}:{m:02}"))
}

/// # Safety
/// `tarih` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_tarihe_gun_ekle(
    tarih: *const KadirMetin,
    gun: i64,
    satir: u32,
) -> *mut KadirMetin {
    // SAFETY: `tarih` geçerlidir.
    let s = unsafe { metin_slice(tarih) };
    let Some((y, m, d)) = tarih_ayristir(s) else {
        hata_kur_mesaj(
            satir,
            format!("`{s}` geçerli bir tarih değil; YYYY-AA-GG biçiminde olmalı."),
        );
        return std::ptr::null_mut();
    };
    let yeni_gun = days_from_civil(y, m, d) + gun;
    let (ny, nm, nd) = civil_from_days(yeni_gun);
    metin_yeni_rust(&format!("{ny:04}-{nm:02}-{nd:02}"))
}

/// # Safety
/// `t1` ve `t2` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_tarih_farki_gun(
    t1: *const KadirMetin,
    t2: *const KadirMetin,
    satir: u32,
) -> i64 {
    // SAFETY: `t1` ve `t2` geçerlidir.
    let s1 = unsafe { metin_slice(t1) };
    let s2 = unsafe { metin_slice(t2) };
    let Some((y1, m1, d1)) = tarih_ayristir(s1) else {
        hata_kur_mesaj(
            satir,
            format!("`{s1}` geçerli bir tarih değil; YYYY-AA-GG biçiminde olmalı."),
        );
        return 0;
    };
    let Some((y2, m2, d2)) = tarih_ayristir(s2) else {
        hata_kur_mesaj(
            satir,
            format!("`{s2}` geçerli bir tarih değil; YYYY-AA-GG biçiminde olmalı."),
        );
        return 0;
    };
    days_from_civil(y2, m2, d2) - days_from_civil(y1, m1, d1)
}

/// # Safety
/// `saat` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_saate_saat_ekle(
    saat: *const KadirMetin,
    ek_saat: i64,
    satir: u32,
) -> *mut KadirMetin {
    // SAFETY: `saat` geçerlidir.
    let s = unsafe { metin_slice(saat) };
    let Some((h, m, sec)) = saat_ayristir(s) else {
        hata_kur_mesaj(
            satir,
            format!("`{s}` geçerli bir saat değil; SS:DD:SS biçiminde olmalı."),
        );
        return std::ptr::null_mut();
    };
    let nh = (i64::from(h) + ek_saat).rem_euclid(24);
    metin_yeni_rust(&format!("{nh:02}:{m:02}:{sec:02}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tarih_hesaplari_dogru() {
        let _g = crate::rc_cow_tests::TEST_LOCK.lock().unwrap();
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(
            civil_from_days(days_from_civil(2026, 12, 22)),
            (2026, 12, 22)
        );

        let t1 = metin_yeni_rust("2026-12-20");
        let t2 = metin_yeni_rust("2026-12-25");
        unsafe {
            assert_eq!(kadir_tarih_farki_gun(t1, t2, 1), 5);
            let t3 = kadir_tarihe_gun_ekle(t1, 15, 1);
            assert_eq!(metin_slice(t3), "2027-01-04");
            let s1 = metin_yeni_rust("22:15:30");
            let s2 = kadir_saate_saat_ekle(s1, 4, 1);
            assert_eq!(metin_slice(s2), "02:15:30");
            crate::kadir_nesne_release(t1 as *mut std::ffi::c_void);
            crate::kadir_nesne_release(t2 as *mut std::ffi::c_void);
            crate::kadir_nesne_release(t3 as *mut std::ffi::c_void);
            crate::kadir_nesne_release(s1 as *mut std::ffi::c_void);
            crate::kadir_nesne_release(s2 as *mut std::ffi::c_void);
        }
        assert!(kadir_sure_ms() >= 0);
    }
}
