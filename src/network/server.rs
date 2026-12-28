//! Servidor HTTP + WebSocket en un hilo propio. Solo habla con Bevy por canales.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use crossbeam_channel::Sender;
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

use super::protocol::ClientMsg;
use super::tls;

const PAGE: &str = include_str!("web/index.html");
/// Tope de conexiones simultáneas y de tamaño de mensaje: es una red doméstica, pero
/// cualquiera en ella puede llamar a la puerta.
const MAX_CONNECTIONS: usize = 32;
const MAX_MESSAGE: usize = 8 * 1024;
/// Sin noticias en este tiempo se da por perdido el móvil (la página hace ping cada 2 s).
const SILENCE: Duration = Duration::from_secs(8);

#[derive(Debug)]
pub enum NetEvent {
    Open { conn: u64, out: mpsc::UnboundedSender<String> },
    Msg { conn: u64, msg: ClientMsg },
    Closed { conn: u64 },
}

struct Shared {
    tx: Sender<NetEvent>,
    next_id: AtomicU64,
    active: AtomicUsize,
}

/// Puertos en los que se atiende a los móviles.
#[derive(Clone, Copy, Debug)]
pub struct Ports {
    pub http: u16,
    /// `None` si no se pudo montar la conexión cifrada; el juego sigue con la normal.
    pub https: Option<u16>,
}

/// Abre un puerto: el pedido o, si está ocupado, otro libre.
fn bind(port: u16) -> std::io::Result<std::net::TcpListener> {
    let any = Ipv4Addr::UNSPECIFIED;
    let listener = std::net::TcpListener::bind((any, port)).or_else(|_| std::net::TcpListener::bind((any, 0)))?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

/// Arranca el servidor, con y sin cifrar, y devuelve los puertos reales. Los dos comparten
/// asientos: da igual por cuál entre cada móvil.
pub fn start(port: u16, secure: u16, ips: &[IpAddr], tx: Sender<NetEvent>) -> std::io::Result<Ports> {
    let plain = bind(port)?;
    let http = plain.local_addr()?.port();
    let locked = tls::config(ips)
        .and_then(|c| Ok((bind(secure)?, c)))
        .inspect_err(|e| bevy::log::warn!("Sin conexión cifrada para los sensores: {e}"))
        .ok();
    let https = locked.as_ref().and_then(|(l, _)| l.local_addr().ok()).map(|a| a.port());
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    std::thread::Builder::new().name("mandos".into()).spawn(move || {
        runtime.block_on(async move {
            let app = router(tx);
            if let Some((l, config)) = locked {
                match TcpListener::from_std(l).and_then(|l| tls::Listener::new(l, config)) {
                    Ok(l) => {
                        let app = app.clone();
                        tokio::spawn(async move { axum::serve(l, app).await });
                    }
                    Err(e) => bevy::log::error!("Servidor de sensores: {e}"),
                }
            }
            let listener = match TcpListener::from_std(plain) {
                Ok(l) => l,
                Err(e) => return bevy::log::error!("Servidor de mandos: {e}"),
            };
            if let Err(e) = axum::serve(listener, app).await {
                bevy::log::error!("El servidor de mandos se ha detenido: {e}");
            }
        });
    })?;
    Ok(Ports { http, https })
}

fn router(tx: Sender<NetEvent>) -> Router {
    let shared = Arc::new(Shared { tx, next_id: AtomicU64::new(1), active: AtomicUsize::new(0) });
    let font = || async {
        (
            [(header::CONTENT_TYPE, "font/ttf"), (header::CACHE_CONTROL, "max-age=86400")],
            crate::kit::FONT_BOLD_BYTES,
        )
    };
    Router::new()
        .route("/", get(|| async { ([(header::CACHE_CONTROL, "no-store")], Html(PAGE)) }))
        .route("/fuente.ttf", get(font))
        .route("/ws", get(upgrade))
        .with_state(shared)
}

async fn upgrade(State(shared): State<Arc<Shared>>, ws: WebSocketUpgrade) -> Response {
    if shared.active.fetch_add(1, Ordering::Relaxed) >= MAX_CONNECTIONS {
        shared.active.fetch_sub(1, Ordering::Relaxed);
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let on_fail = shared.clone();
    ws.max_message_size(MAX_MESSAGE)
        .on_failed_upgrade(move |_| {
            on_fail.active.fetch_sub(1, Ordering::Relaxed);
        })
        .on_upgrade(move |socket| async move {
            let conn = shared.next_id.fetch_add(1, Ordering::Relaxed);
            serve_phone(socket, conn, &shared.tx).await;
            let _ = shared.tx.send(NetEvent::Closed { conn });
            shared.active.fetch_sub(1, Ordering::Relaxed);
        })
}

async fn serve_phone(socket: WebSocket, conn: u64, tx: &Sender<NetEvent>) {
    let (mut sink, mut stream) = socket.split();
    let (out, mut outbox) = mpsc::unbounded_channel::<String>();
    if tx.send(NetEvent::Open { conn, out }).is_err() {
        return;
    }
    loop {
        tokio::select! {
            out = outbox.recv() => match out {
                Some(text) => if sink.send(Message::Text(text.into())).await.is_err() { return },
                // El juego ha soltado esta conexión.
                None => { let _ = sink.close().await; return }
            },
            incoming = tokio::time::timeout(SILENCE, stream.next()) => match incoming {
                Ok(Some(Ok(Message::Text(text)))) => match serde_json::from_str(&text) {
                    Ok(msg) => if tx.send(NetEvent::Msg { conn, msg }).is_err() { return },
                    Err(e) => bevy::log::debug!("Mensaje ignorado del móvil {conn}: {e}"),
                },
                Ok(Some(Ok(Message::Close(_)))) | Ok(Some(Err(_))) | Ok(None) | Err(_) => return,
                Ok(Some(Ok(_))) => {}
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpStream;

    use tokio_rustls::rustls;

    use super::*;

    const HOME: [IpAddr; 1] = [IpAddr::V4(Ipv4Addr::LOCALHOST)];

    fn connect(port: u16) -> TcpStream {
        let s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s
    }

    fn http_get(port: u16, path: &str) -> String {
        let mut s = connect(port);
        write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").unwrap();
        let mut v = Vec::new();
        s.read_to_end(&mut v).unwrap();
        String::from_utf8_lossy(&v).into_owned()
    }

    /// Trama de texto de cliente (con máscara nula, válida según el RFC 6455).
    fn frame(text: &str) -> Vec<u8> {
        assert!(text.len() < 126);
        let mut f = vec![0x81, 0x80 | text.len() as u8, 0, 0, 0, 0];
        f.extend(text.as_bytes());
        f
    }

    #[test]
    fn serves_page_and_falls_back_when_port_is_taken() {
        let (tx, _rx) = crossbeam_channel::unbounded();
        let a = start(0, 0, &HOME, tx.clone()).unwrap();
        let second = start(a.http, a.https.unwrap(), &HOME, tx).unwrap();
        assert_ne!(a.https, second.https);
        let (a, b) = (a.http, second.http);
        assert_ne!(a, b);
        let page = http_get(b, "/");
        assert!(page.starts_with("HTTP/1.1 200") && page.contains("Michael's Party"));
        assert!(http_get(b, "/fuente.ttf").starts_with("HTTP/1.1 200"));
        assert!(http_get(b, "/nada").starts_with("HTTP/1.1 404"));
    }

    #[test]
    fn websocket_roundtrip() {
        let (tx, rx) = crossbeam_channel::unbounded();
        let mut s = connect(start(0, 0, &HOME, tx).unwrap().http);
        s.write_all(
            b"GET /ws HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
              Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n",
        )
        .unwrap();
        let mut buf = [0u8; 1024];
        let n = s.read(&mut buf).unwrap();
        assert!(String::from_utf8_lossy(&buf[..n]).starts_with("HTTP/1.1 101"));

        let wait = Duration::from_secs(5);
        let NetEvent::Open { conn, out } = rx.recv_timeout(wait).unwrap() else { panic!() };
        s.write_all(&frame("esto no es json")).unwrap();
        s.write_all(&frame(r#"{"t":"press"}"#)).unwrap();
        let NetEvent::Msg { conn: c, msg } = rx.recv_timeout(wait).unwrap() else { panic!() };
        assert_eq!((c, msg), (conn, ClientMsg::Press));

        out.send("hola".into()).unwrap();
        let n = s.read(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"\x81\x04hola");

        drop(s);
        assert!(matches!(rx.recv_timeout(wait).unwrap(), NetEvent::Closed { conn: c } if c == conn));
    }

    /// Un cliente que, como quien acepta el aviso del móvil, se fía solo de este certificado.
    #[derive(Debug)]
    struct Trusting(Arc<rustls::crypto::CryptoProvider>);

    impl rustls::client::danger::ServerCertVerifier for Trusting {
        fn verify_server_cert(
            &self,
            cert: &rustls::pki_types::CertificateDer<'_>,
            _: &[rustls::pki_types::CertificateDer<'_>],
            _: &rustls::pki_types::ServerName<'_>,
            _: &[u8],
            _: rustls::pki_types::UnixTime,
        ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
            // El nombre va dentro del certificado, sin cifrar.
            let name = b"Michael's Party (red local)";
            assert!(cert.windows(name.len()).any(|w| w == name), "no es nuestro certificado");
            Ok(rustls::client::danger::ServerCertVerified::assertion())
        }

        fn verify_tls12_signature(&self, m: &[u8], c: &rustls::pki_types::CertificateDer<'_>, d: &rustls::DigitallySignedStruct) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls12_signature(m, c, d, &self.0.signature_verification_algorithms)
        }

        fn verify_tls13_signature(&self, m: &[u8], c: &rustls::pki_types::CertificateDer<'_>, d: &rustls::DigitallySignedStruct) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls13_signature(m, c, d, &self.0.signature_verification_algorithms)
        }

        fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
            self.0.signature_verification_algorithms.supported_schemes()
        }
    }

    fn secure(port: u16) -> rustls::StreamOwned<rustls::ClientConnection, TcpStream> {
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Trusting(provider)))
            .with_no_client_auth();
        let name = rustls::pki_types::ServerName::IpAddress(Ipv4Addr::LOCALHOST.into());
        rustls::StreamOwned::new(rustls::ClientConnection::new(Arc::new(config), name).unwrap(), connect(port))
    }

    /// La puerta cifrada sirve la misma web y sus móviles entran en la misma partida.
    #[test]
    fn https_serves_the_same_page_and_sensors() {
        let (tx, rx) = crossbeam_channel::unbounded();
        let ports = start(0, 0, &HOME, tx).unwrap();
        // Alguien que se queda colgado a medio saludo no estorba a los demás.
        let _stuck = connect(ports.https.unwrap());
        let mut s = secure(ports.https.unwrap());
        write!(s, "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").unwrap();
        let mut v = Vec::new();
        let _ = s.read_to_end(&mut v);
        let page = String::from_utf8_lossy(&v);
        assert!(page.starts_with("HTTP/1.1 200") && page.contains("Activar sensores"));

        let mut s = secure(ports.https.unwrap());
        s.write_all(
            b"GET /ws HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
              Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n",
        )
        .unwrap();
        let mut buf = [0u8; 1024];
        let n = s.read(&mut buf).unwrap();
        assert!(String::from_utf8_lossy(&buf[..n]).starts_with("HTTP/1.1 101"));
        s.write_all(&frame(r#"{"t":"sensors","tilt_x":0.5,"tilt_y":-1,"shake_intensity":3,"shake_pulse":true}"#)).unwrap();
        let wait = Duration::from_secs(5);
        let NetEvent::Open { conn, .. } = rx.recv_timeout(wait).unwrap() else { panic!() };
        let NetEvent::Msg { conn: c, msg } = rx.recv_timeout(wait).unwrap() else { panic!() };
        assert_eq!((c, msg), (conn, ClientMsg::Sensors { tilt_x: 0.5, tilt_y: -1.0, shake_intensity: 3.0, shake_pulse: true }));
    }
}
