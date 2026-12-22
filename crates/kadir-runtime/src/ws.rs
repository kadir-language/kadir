//! Aşama 5E: tokio-tungstenite tabanlı WebSocket istemci/sunucu (boyut sınırı, zaman aşımı, backpressure).

use crate::abi::KadirMetin;
use crate::async_rt::{block_on_safe, runtime};
use crate::{hata_kur_mesaj, metin_slice, metin_yeni_rust};
use futures_util::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async_with_config};

const MAX_WS_MESAJ: usize = 4 * 1024 * 1024;
const MAX_WS_CERCEVE: usize = 1024 * 1024;
const WS_ZAMAN_ASIMI_SN: u64 = 15;

struct WsOturum {
    gonder_tx: mpsc::Sender<Message>,
    al_rx: tokio::sync::Mutex<mpsc::Receiver<Result<String, String>>>,
}

static WS_OTURUMLAR: OnceLock<Mutex<HashMap<u64, std::sync::Arc<WsOturum>>>> = OnceLock::new();
static SONRAKI_WS_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn ws_oturumlar() -> &'static Mutex<HashMap<u64, std::sync::Arc<WsOturum>>> {
    WS_OTURUMLAR.get_or_init(|| Mutex::new(HashMap::new()))
}

fn ws_ayar() -> WebSocketConfig {
    let mut cfg = WebSocketConfig::default();
    cfg.max_message_size = Some(MAX_WS_MESAJ);
    cfg.max_frame_size = Some(MAX_WS_CERCEVE);
    cfg
}

fn kaydet_oturum<S>(ws: WebSocketStream<S>) -> u64
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let (mut write, mut read) = ws.split();
    let (gonder_tx, mut gonder_rx) = mpsc::channel::<Message>(64);
    let (al_tx, al_rx) = mpsc::channel::<Result<String, String>>(64);

    runtime().spawn(async move {
        while let Some(msg) = gonder_rx.recv().await {
            let is_close = matches!(msg, Message::Close(_));
            if write.send(msg).await.is_err() || is_close {
                break;
            }
        }
    });

    runtime().spawn(async move {
        while let Some(item) = read.next().await {
            match item {
                Ok(Message::Text(t)) => {
                    if al_tx.send(Ok(t.to_string())).await.is_err() {
                        break;
                    }
                }
                Ok(Message::Close(_)) => break,
                Ok(Message::Ping(_)) | Ok(Message::Pong(_)) | Ok(Message::Binary(_)) => {}
                Ok(Message::Frame(_)) => {}
                Err(e) => {
                    let _ = al_tx
                        .send(Err(format!("WebSocket okuma hatası: {e}")))
                        .await;
                    break;
                }
            }
        }
    });

    let id = SONRAKI_WS_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    ws_oturumlar().lock().unwrap().insert(
        id,
        std::sync::Arc::new(WsOturum {
            gonder_tx,
            al_rx: tokio::sync::Mutex::new(al_rx),
        }),
    );
    id
}

/// # Safety
/// `url` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_ws_baglan(url: *const KadirMetin, satir: u32) -> u64 {
    // SAFETY: `url` geçerlidir.
    let u = unsafe { metin_slice(url) }.to_string();
    let res: Result<WebSocketStream<MaybeTlsStream<TcpStream>>, String> =
        block_on_safe(async move {
            let fut = connect_async_with_config(&u, Some(ws_ayar()), false);
            let (ws, _) = tokio::time::timeout(Duration::from_secs(WS_ZAMAN_ASIMI_SN), fut)
                .await
                .map_err(|_| "WebSocket bağlantısı zaman aşımına uğradı.".to_string())?
                .map_err(|e| format!("WebSocket bağlantısı kurulamadı: {e}"))?;
            Ok(ws)
        });
    match res {
        Ok(ws) => kaydet_oturum(ws),
        Err(msg) => {
            hata_kur_mesaj(satir, msg);
            0
        }
    }
}

/// # Safety
/// `mesaj` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_ws_gonder(ws_id: u64, mesaj: *const KadirMetin, satir: u32) {
    // SAFETY: `mesaj` geçerlidir.
    let m = unsafe { metin_slice(mesaj) }.to_string();
    let Some(oturum) = ws_oturumlar().lock().unwrap().get(&ws_id).cloned() else {
        hata_kur_mesaj(satir, "WebSocket bağlantısı açık değil.".to_string());
        return;
    };
    let res: Result<(), String> = block_on_safe(async move {
        oturum
            .gonder_tx
            .send(Message::Text(m.into()))
            .await
            .map_err(|_| "WebSocket mesajı gönderilemedi; bağlantı kapalı.".to_string())
    });
    if let Err(msg) = res {
        hata_kur_mesaj(satir, msg);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_ws_al(ws_id: u64, satir: u32) -> *mut KadirMetin {
    let Some(oturum) = ws_oturumlar().lock().unwrap().get(&ws_id).cloned() else {
        hata_kur_mesaj(satir, "WebSocket bağlantısı açık değil.".to_string());
        return std::ptr::null_mut();
    };
    let res: Result<String, String> = block_on_safe(async move {
        let mut rx = oturum.al_rx.lock().await;
        match tokio::time::timeout(Duration::from_secs(WS_ZAMAN_ASIMI_SN), rx.recv()).await {
            Ok(Some(Ok(s))) => Ok(s),
            Ok(Some(Err(e))) => Err(e),
            Ok(None) => Err("WebSocket bağlantısı kapandı.".to_string()),
            Err(_) => Err("WebSocket mesajı beklenirken zaman aşımı oldu.".to_string()),
        }
    });
    match res {
        Ok(s) => metin_yeni_rust(&s),
        Err(msg) => {
            hata_kur_mesaj(satir, msg);
            std::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_ws_kapat(ws_id: u64) {
    if let Some(oturum) = ws_oturumlar().lock().unwrap().remove(&ws_id) {
        block_on_safe(async move {
            let _ = oturum.gonder_tx.send(Message::Close(None)).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio_tungstenite::accept_async;

    #[test]
    fn ws_yanki_sunucu_ve_istemci_dogru() {
        let _g = crate::rc_cow_tests::TEST_LOCK.lock().unwrap();
        let port: u16 = block_on_safe(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let p = listener.local_addr().unwrap().port();
            runtime().spawn(async move {
                if let Ok((stream, _)) = listener.accept().await {
                    let mut ws = accept_async(stream).await.unwrap();
                    if let Some(Ok(Message::Text(txt))) = ws.next().await {
                        let _ = ws.send(Message::Text(format!("yanıt:{txt}").into())).await;
                    }
                }
            });
            p
        });

        let url = metin_yeni_rust(&format!("ws://127.0.0.1:{port}"));
        let msg = metin_yeni_rust("selam");
        unsafe {
            let id = kadir_ws_baglan(url, 1);
            assert_ne!(id, 0);
            kadir_ws_gonder(id, msg, 1);
            let yanit = kadir_ws_al(id, 1);
            assert_eq!(metin_slice(yanit), "yanıt:selam");
            kadir_ws_kapat(id);
            crate::kadir_nesne_release(yanit as *mut std::ffi::c_void);
            crate::kadir_nesne_release(msg as *mut std::ffi::c_void);
            crate::kadir_nesne_release(url as *mut std::ffi::c_void);
        }
        assert_eq!(crate::kadir_canli_nesne_sayisi(), 0);
    }
}
