//! Aşama 5A: Paylaşımlı Tokio asenkron runtime ve görev-güvenli köprü.

#[cfg(feature = "async-rt")]
use std::future::Future;
#[cfg(feature = "async-rt")]
use std::sync::OnceLock;
#[cfg(feature = "async-rt")]
use tokio::runtime::Runtime;

#[cfg(feature = "async-rt")]
static TOKIO_RT: OnceLock<Runtime> = OnceLock::new();

#[cfg(feature = "async-rt")]
pub fn runtime() -> &'static Runtime {
    TOKIO_RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("Tokio asenkron çalışma zamanı başlatılamadı")
    })
}

/// Aktif bir Tokio iş parçacığı içindeysek `block_in_place` ile, değilsek doğrudan `block_on` ile çalıştırır.
/// Asenkron sınır boyunca `thread_local!` hata durumu taşınmaz; hata `Result` ile döner.
#[cfg(feature = "async-rt")]
pub fn block_on_safe<F: Future>(fut: F) -> F::Output {
    if tokio::runtime::Handle::try_current().is_ok() {
        tokio::task::block_in_place(|| runtime().block_on(fut))
    } else {
        runtime().block_on(fut)
    }
}

/// Senkron I/O (ör. `std::fs`) çağrısı Tokio worker iş parçacığındaysa `block_in_place` ile ayırır.
pub fn blocking_io<F, R>(f: F) -> R
where
    F: FnOnce() -> R,
{
    #[cfg(feature = "async-rt")]
    if tokio::runtime::Handle::try_current().is_ok() {
        return tokio::task::block_in_place(f);
    }
    f()
}

#[cfg(all(test, feature = "async-rt"))]
mod tests {
    use super::*;

    #[test]
    fn tokio_gorev_ve_hata_izolasyonu() {
        let res: Result<i64, String> = block_on_safe(async {
            let h1 = tokio::spawn(async { 21 });
            let h2 = tokio::spawn(async { 21 });
            Ok(h1.await.unwrap() + h2.await.unwrap())
        });
        assert_eq!(res.unwrap(), 42);
    }
}
