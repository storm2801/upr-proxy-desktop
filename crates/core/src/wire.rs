use std::io;

use tokio::io::{AsyncRead, AsyncReadExt};

/// Tope para evitar que un cliente malicioso agote la memoria.
const MAX_HEAD: usize = 64 * 1024;
const HEAD_END: &[u8] = b"\r\n\r\n";

/// Lee una cabecera HTTP completa.
///
/// Devuelve la cabecera (incluido el `\r\n\r\n`) y los bytes que ya se
/// leyeron de más, para no perderlos al abrir el túnel.
pub(crate) async fn read_head<S>(stream: &mut S) -> io::Result<(Vec<u8>, Vec<u8>)>
where
    S: AsyncRead + Unpin,
{
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];

    loop {
        if let Some(pos) = find(&buf, HEAD_END) {
            let end = pos + HEAD_END.len();
            return Ok((buf[..end].to_vec(), buf[end..].to_vec()));
        }

        if buf.len() > MAX_HEAD {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "cabecera HTTP demasiado grande",
            ));
        }

        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "conexión cerrada antes de completar la cabecera",
            ));
        }

        buf.extend_from_slice(&chunk[..n]);
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Separa `host:puerto`, con o sin corchetes para IPv6.
///
/// Devuelve `None` cuando no hay puerto, cuando está vacío o cuando no es un
/// número. `"ejemplo.com"` y `"ejemplo.com:"` no son destinos válidos.
pub(crate) fn split_host_port(target: &str) -> Option<(&str, u16)> {
    if let Some(rest) = target.strip_prefix('[') {
        let (host, rest) = rest.split_once(']')?;
        if host.is_empty() {
            return None;
        }
        let port = rest.strip_prefix(':')?.parse().ok()?;
        return Some((host, port));
    }

    let (host, port) = target.rsplit_once(':')?;
    if host.is_empty() {
        return None;
    }
    Some((host, port.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reads_head_and_keeps_leftover() {
        let data = b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\nsobrante";
        let mut cursor = std::io::Cursor::new(data.to_vec());
        let (head, rest) = read_head(&mut cursor).await.unwrap();

        assert_eq!(
            head,
            b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n"
        );
        assert_eq!(rest, b"sobrante");
    }

    #[tokio::test]
    async fn rejects_incomplete_head() {
        let mut cursor = std::io::Cursor::new(b"CONNECT example.com:443 HTTP/1.1\r\n".to_vec());
        let err = read_head(&mut cursor).await.unwrap_err();

        assert_eq!(err.kind(), std::io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn splits_host_and_port() {
        assert_eq!(
            split_host_port("ejemplo.com:443"),
            Some(("ejemplo.com", 443))
        );
        assert_eq!(split_host_port("[::1]:8081"), Some(("::1", 8081)));
        assert_eq!(split_host_port("ejemplo.com"), None);
        assert_eq!(split_host_port("[::1]"), None);
        assert_eq!(split_host_port("ejemplo.com:"), None);
        assert_eq!(split_host_port(":443"), None);
        assert_eq!(split_host_port("ejemplo.com:abc"), None);
        assert_eq!(split_host_port("[]:443"), None);
    }
}
