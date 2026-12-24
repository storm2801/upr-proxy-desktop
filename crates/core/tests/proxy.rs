use std::net::SocketAddr;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use upr_proxy_core::{Config, Credentials, ProbeStatus, ProxyServer};

const USER: &str = "alumno";
const PASSWORD: &str = "s3cr3t";
/// base64("alumno:s3cr3t")
const EXPECTED_AUTH: &str = "Basic YWx1bW5vOnMzY3IzdA==";
const IO_TIMEOUT: Duration = Duration::from_secs(5);

/// Proxy de prueba que exige Basic auth.
///
/// - `CONNECT` abre un túnel de eco.
/// - Peticiones HTTP planas reciben una respuesta fija.
async fn fake_upstream() -> SocketAddr {
    fake_upstream_with(false, &[]).await
}

/// Variante que imita al Squid de la UPR: rechaza `CONNECT` a IP literales
/// con `403` y acepta los nombres de host.
async fn fake_upstream_rejecting_ip_connect() -> SocketAddr {
    fake_upstream_with(true, &[]).await
}

/// Rechaza con `503` los destinos indicados y acepta el resto.
async fn fake_upstream_rejecting_targets(targets: &'static [&'static str]) -> SocketAddr {
    fake_upstream_with(false, targets).await
}

async fn fake_upstream_with(
    reject_ip_connect: bool,
    reject_targets: &'static [&'static str],
) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let Ok((head, leftover)) = read_head(&mut stream).await else {
                    return;
                };

                if !has_valid_auth(&head) {
                    let _ = stream
                        .write_all(
                            b"HTTP/1.1 407 Proxy Authentication Required\r\n\
                              Proxy-Authenticate: Basic realm=\"upr\"\r\n\
                              Content-Length: 0\r\n\r\n",
                        )
                        .await;
                    return;
                }

                let head_text = String::from_utf8_lossy(&head);
                let is_connect = head_text.starts_with("CONNECT");

                if !is_connect {
                    let _ = stream
                        .write_all(
                            b"HTTP/1.1 200 OK\r\n\
                              Content-Type: text/plain\r\n\
                              Content-Length: 6\r\n\r\n\
                              proxy!",
                        )
                        .await;
                    return;
                }

                let target = head_text.split_whitespace().nth(1).unwrap_or_default();
                if reject_targets.contains(&target) {
                    let _ = stream
                        .write_all(
                            b"HTTP/1.1 503 Service Unavailable\r\n\
                              Content-Length: 0\r\n\r\n",
                        )
                        .await;
                    return;
                }

                if reject_ip_connect {
                    let host = target
                        .rsplit_once(':')
                        .map(|(host, _)| host.trim_matches(['[', ']']))
                        .unwrap_or_default();
                    if host.parse::<std::net::IpAddr>().is_ok() {
                        let _ = stream
                            .write_all(
                                b"HTTP/1.1 403 Forbidden\r\n\
                                  Content-Length: 0\r\n\r\n",
                            )
                            .await;
                        return;
                    }
                }

                let _ = stream
                    .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                    .await;

                if !leftover.is_empty() {
                    let _ = stream.write_all(&leftover).await;
                }

                // Eco: todo lo que llega vuelve.
                let mut buf = [0u8; 4096];
                loop {
                    match stream.read(&mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if stream.write_all(&buf[..n]).await.is_err() {
                                break;
                            }
                        }
                    }
                }
            });
        }
    });

    addr
}

fn has_valid_auth(head: &[u8]) -> bool {
    String::from_utf8_lossy(head).lines().any(|line| {
        line.split_once(':').is_some_and(|(name, value)| {
            name.eq_ignore_ascii_case("proxy-authorization") && value.trim() == EXPECTED_AUTH
        })
    })
}

async fn start_server(
    upstream: SocketAddr,
    credentials: Option<Credentials>,
) -> (SocketAddr, upr_proxy_core::RunningServer) {
    let config = Config {
        listen: "127.0.0.1:0".parse().unwrap(),
        upstream_host: "127.0.0.1".to_string(),
        upstream_port: upstream.port(),
        credentials,
    };

    let server = ProxyServer::new(config).start().await.unwrap();
    (server.local_addr(), server)
}

async fn read_head<S>(stream: &mut S) -> std::io::Result<(Vec<u8>, Vec<u8>)>
where
    S: tokio::io::AsyncRead + Unpin,
{
    let mut buf = Vec::new();
    let mut chunk = [0u8; 512];

    loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let end = pos + 4;
            return Ok((buf[..end].to_vec(), buf[end..].to_vec()));
        }
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "cabecera incompleta",
            ));
        }
        buf.extend_from_slice(&chunk[..n]);
    }
}

#[tokio::test]
async fn http_connect_with_valid_credentials_tunnels_data() {
    let upstream = fake_upstream().await;
    let (local, server) = start_server(upstream, Some(Credentials::new(USER, PASSWORD))).await;

    let mut client = TcpStream::connect(local).await.unwrap();
    client
        .write_all(b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n")
        .await
        .unwrap();

    let (head, _) = timeout(IO_TIMEOUT, read_head(&mut client))
        .await
        .unwrap()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&head).starts_with("HTTP/1.1 200"),
        "respuesta inesperada: {}",
        String::from_utf8_lossy(&head)
    );

    client.write_all(b"ping").await.unwrap();
    let mut echoed = [0u8; 4];
    timeout(IO_TIMEOUT, client.read_exact(&mut echoed))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&echoed, b"ping");

    server.shutdown().await;
}

#[tokio::test]
async fn http_connect_with_bad_credentials_reports_auth_error() {
    let upstream = fake_upstream().await;
    let (local, server) = start_server(upstream, Some(Credentials::new(USER, "mala"))).await;

    let mut client = TcpStream::connect(local).await.unwrap();
    client
        .write_all(b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n")
        .await
        .unwrap();

    let (head, _) = timeout(IO_TIMEOUT, read_head(&mut client))
        .await
        .unwrap()
        .unwrap();
    let head = String::from_utf8_lossy(&head);

    assert!(head.starts_with("HTTP/1.1 502"), "respuesta: {head}");
    assert!(
        head.contains("X-Upr-Proxy-Error: upstream-auth"),
        "respuesta: {head}"
    );

    server.shutdown().await;
}

#[tokio::test]
async fn http_connect_without_credentials_reports_auth_error() {
    let upstream = fake_upstream().await;
    let (local, server) = start_server(upstream, None).await;

    let mut client = TcpStream::connect(local).await.unwrap();
    client
        .write_all(b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n")
        .await
        .unwrap();

    let (head, _) = timeout(IO_TIMEOUT, read_head(&mut client))
        .await
        .unwrap()
        .unwrap();
    let head = String::from_utf8_lossy(&head);

    assert!(head.starts_with("HTTP/1.1 502"), "respuesta: {head}");
    assert!(
        head.contains("X-Upr-Proxy-Error: upstream-auth"),
        "respuesta: {head}"
    );

    server.shutdown().await;
}

#[tokio::test]
async fn socks5_connect_with_valid_credentials_tunnels_data() {
    let upstream = fake_upstream().await;
    let (local, server) = start_server(upstream, Some(Credentials::new(USER, PASSWORD))).await;

    let mut client = TcpStream::connect(local).await.unwrap();

    // Saludo: versión 5, un método, "sin autenticación".
    client.write_all(&[0x05, 0x01, 0x00]).await.unwrap();
    let mut method = [0u8; 2];
    timeout(IO_TIMEOUT, client.read_exact(&mut method))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(method, [0x05, 0x00]);

    // Petición CONNECT a example.com:443 por nombre de dominio.
    let mut request = vec![0x05, 0x01, 0x00, 0x03, 11];
    request.extend_from_slice(b"example.com");
    request.extend_from_slice(&443u16.to_be_bytes());
    client.write_all(&request).await.unwrap();

    let mut reply = [0u8; 10];
    timeout(IO_TIMEOUT, client.read_exact(&mut reply))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reply[1], 0x00, "SOCKS5 rechazó la conexión: {reply:?}");

    client.write_all(b"pong").await.unwrap();
    let mut echoed = [0u8; 4];
    timeout(IO_TIMEOUT, client.read_exact(&mut echoed))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&echoed, b"pong");

    server.shutdown().await;
}

#[tokio::test]
async fn http_connect_telegram_literal_falls_back_to_dc_alias() {
    let upstream = fake_upstream_rejecting_ip_connect().await;
    let (local, server) = start_server(upstream, Some(Credentials::new(USER, PASSWORD))).await;

    let mut client = TcpStream::connect(local).await.unwrap();
    client
        .write_all(b"CONNECT 149.154.175.51:443 HTTP/1.1\r\nHost: 149.154.175.51:443\r\n\r\n")
        .await
        .unwrap();

    let (head, _) = timeout(IO_TIMEOUT, read_head(&mut client))
        .await
        .unwrap()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&head).starts_with("HTTP/1.1 200"),
        "respuesta inesperada: {}",
        String::from_utf8_lossy(&head)
    );

    client.write_all(b"mtproto").await.unwrap();
    let mut echoed = [0u8; 7];
    timeout(IO_TIMEOUT, client.read_exact(&mut echoed))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&echoed, b"mtproto");

    server.shutdown().await;
}

#[tokio::test]
async fn socks5_telegram_literal_falls_back_to_dc_alias() {
    let upstream = fake_upstream_rejecting_ip_connect().await;
    let (local, server) = start_server(upstream, Some(Credentials::new(USER, PASSWORD))).await;

    let mut client = TcpStream::connect(local).await.unwrap();
    client.write_all(&[0x05, 0x01, 0x00]).await.unwrap();
    let mut method = [0u8; 2];
    timeout(IO_TIMEOUT, client.read_exact(&mut method))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(method, [0x05, 0x00]);

    // CONNECT a 149.154.175.51:443 como IPv4 (ATYP 0x01).
    let request = [0x05, 0x01, 0x00, 0x01, 149, 154, 175, 51, 0x01, 0xBB];
    client.write_all(&request).await.unwrap();

    let mut reply = [0u8; 10];
    timeout(IO_TIMEOUT, client.read_exact(&mut reply))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reply[1], 0x00, "SOCKS5 rechazó la conexión: {reply:?}");

    client.write_all(b"mtproto").await.unwrap();
    let mut echoed = [0u8; 7];
    timeout(IO_TIMEOUT, client.read_exact(&mut echoed))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&echoed, b"mtproto");

    server.shutdown().await;
}

#[tokio::test]
async fn plain_http_is_forwarded_to_upstream() {
    let upstream = fake_upstream().await;
    let (local, server) = start_server(upstream, Some(Credentials::new(USER, PASSWORD))).await;

    let request =
        b"GET http://example.com/ HTTP/1.1\r\nHost: example.com\r\nConnection: close\r\n\r\n";
    let mut client = TcpStream::connect(local).await.unwrap();
    client.write_all(request).await.unwrap();
    // Cierra el lado de escritura para que el relay termine.
    client.shutdown().await.unwrap();

    let mut response = Vec::new();
    timeout(IO_TIMEOUT, client.read_to_end(&mut response))
        .await
        .unwrap()
        .unwrap();
    let text = String::from_utf8_lossy(&response);

    assert!(text.starts_with("HTTP/1.1 200 OK"), "respuesta: {text}");
    assert!(text.ends_with("proxy!"), "respuesta: {text}");

    let stats = server.stats();
    assert_eq!(stats.connections, 1);
    assert!(stats.bytes_down >= 6);

    // El contador de activas baja cuando el relay termina.
    for _ in 0..50 {
        if server.stats().active == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(server.stats().active, 0);

    server.shutdown().await;
}

#[tokio::test]
async fn plain_http_with_bad_credentials_reports_auth_error() {
    let upstream = fake_upstream().await;
    let (local, server) = start_server(upstream, Some(Credentials::new(USER, "mala"))).await;

    let request = b"GET http://example.com/ HTTP/1.1\r\nHost: example.com\r\n\r\n";
    let mut client = TcpStream::connect(local).await.unwrap();
    client.write_all(request).await.unwrap();

    let (head, _) = timeout(IO_TIMEOUT, read_head(&mut client))
        .await
        .unwrap()
        .unwrap();
    let head = String::from_utf8_lossy(&head);

    assert!(head.starts_with("HTTP/1.1 502"), "respuesta: {head}");
    assert!(
        head.contains("X-Upr-Proxy-Error: upstream-auth"),
        "respuesta: {head}"
    );

    server.shutdown().await;
}

#[tokio::test]
async fn upstream_uses_fallback_when_primary_fails() {
    let upstream = fake_upstream().await;
    let proxy =
        upr_proxy_core::UpstreamProxy::new("127.0.0.1", 1, Some(Credentials::new(USER, PASSWORD)))
            .with_fallback("127.0.0.1", upstream.port());

    let mut stream = timeout(IO_TIMEOUT, proxy.connect("example.com:443"))
        .await
        .unwrap()
        .unwrap();

    stream.write_all(b"ping").await.unwrap();
    let mut echoed = [0u8; 4];
    timeout(IO_TIMEOUT, stream.read_exact(&mut echoed))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&echoed, b"ping");
}

#[tokio::test]
async fn rejects_target_that_points_to_itself() {
    let upstream = fake_upstream().await;
    let (local, server) = start_server(upstream, Some(Credentials::new(USER, PASSWORD))).await;

    let mut client = TcpStream::connect(local).await.unwrap();
    let request = format!("CONNECT {local} HTTP/1.1\r\nHost: {local}\r\n\r\n");
    client.write_all(request.as_bytes()).await.unwrap();

    let (head, _) = timeout(IO_TIMEOUT, read_head(&mut client))
        .await
        .unwrap()
        .unwrap();
    let head = String::from_utf8_lossy(&head);

    assert!(head.starts_with("HTTP/1.1 400"), "respuesta: {head}");
    assert!(
        head.contains("X-Upr-Proxy-Error: proxy-loop"),
        "respuesta: {head}"
    );

    server.shutdown().await;
}

#[tokio::test]
async fn probe_tries_another_target_when_one_returns_503() {
    let upstream = fake_upstream_rejecting_targets(&["example.com:443"]).await;
    let credentials = Credentials::new(USER, PASSWORD);

    let result = upr_proxy_core::probe::check_with(
        "127.0.0.1",
        upstream.port(),
        Some(&credentials),
        Duration::from_secs(2),
    )
    .await;

    assert_eq!(
        result.status,
        ProbeStatus::Ok,
        "mensaje: {}",
        result.message
    );
}

#[tokio::test]
async fn probe_reports_rejected_when_all_targets_return_503() {
    let upstream = fake_upstream_rejecting_targets(upr_proxy_core::probe::PROBE_TARGETS).await;
    let credentials = Credentials::new(USER, PASSWORD);

    let result = upr_proxy_core::probe::check_with(
        "127.0.0.1",
        upstream.port(),
        Some(&credentials),
        Duration::from_secs(2),
    )
    .await;

    assert_eq!(
        result.status,
        ProbeStatus::Rejected,
        "mensaje: {}",
        result.message
    );
    assert!(
        !result.message.contains("example.com:443"),
        "{}",
        result.message
    );
    assert!(!result.message.contains("503"), "{}", result.message);
    assert!(
        result.message.contains("proxy configurado"),
        "{}",
        result.message
    );
    assert!(result.message.contains("1. "), "{}", result.message);
}
