use std::io;

use tokio::io::{AsyncRead, AsyncReadExt};

/// Tope para evitar que un cliente malicioso agote la memoria.
const MAX_HEAD: usize = 64 * 1024;
const HEAD_END: &[u8] = b"\r\n\r\n";
#[cfg(any(target_os = "linux", test))]
const MAX_CLIENT_HELLO: usize = 64 * 1024;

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

/// Primeros bytes de una conexión capturada por iptables.
#[cfg(any(target_os = "linux", test))]
pub(crate) enum InitialRecord {
    /// Registro TLS completo y bytes leídos de más.
    Tls { hello: Vec<u8>, leftover: Vec<u8> },
    /// Tráfico que no empieza con TLS: debe seguir sin cambios.
    Raw(Vec<u8>),
}

/// Lee el primer registro de una conexión redirigida al puerto 443.
///
/// No todo lo que usa ese puerto es TLS. Un cliente VPN puede hablar su
/// propio protocolo ahí; esos bytes se devuelven sin interpretar para que se
/// reenvíen al destino original y la conexión no se rompa.
#[cfg(any(target_os = "linux", test))]
pub(crate) async fn read_initial_record<S>(stream: &mut S) -> io::Result<InitialRecord>
where
    S: AsyncRead + Unpin,
{
    let mut buf = Vec::with_capacity(2048);
    let mut first = [0u8; 1];
    if stream.read(&mut first).await? == 0 {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "conexión cerrada antes del primer registro",
        ));
    }
    if first[0] != 0x16 {
        return Ok(InitialRecord::Raw(vec![first[0]]));
    }
    buf.push(first[0]);

    let mut version = [0u8; 1];
    if stream.read(&mut version).await? == 0 {
        return Ok(InitialRecord::Raw(buf));
    }
    buf.push(version[0]);
    if version[0] != 0x03 {
        return Ok(InitialRecord::Raw(buf));
    }

    let mut chunk = [0u8; 2048];
    let mut needed = None;

    loop {
        if let Some(length) = needed {
            if buf.len() >= length {
                return Ok(InitialRecord::Tls {
                    hello: buf[..length].to_vec(),
                    leftover: buf[length..].to_vec(),
                });
            }
        } else if buf.len() >= 2 && buf[1] != 0x03 {
            return Ok(InitialRecord::Raw(buf));
        } else if buf.len() >= 5 {
            let length = u16::from_be_bytes([buf[3], buf[4]]) as usize;
            if length == 0 || 5 + length > MAX_CLIENT_HELLO {
                return Ok(InitialRecord::Raw(buf));
            }
            needed = Some(5 + length);
            continue;
        }

        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Ok(InitialRecord::Raw(buf));
        }
        buf.extend_from_slice(&chunk[..n]);
    }
}

/// Extrae el nombre de la extensión SNI de un `ClientHello` TLS.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn tls_sni(record: &[u8]) -> Option<String> {
    if record.len() < 5 || record[0] != 0x16 {
        return None;
    }
    let length = u16_at(record, 3)? as usize;
    let hello = record.get(5..5 + length)?;
    if hello.first() != Some(&0x01) {
        return None;
    }

    // Cabecera del saludo (4), versión (2) y aleatorio (32).
    let mut pos = 4 + 2 + 32;
    let session_len = *hello.get(pos)? as usize;
    pos = pos.checked_add(1 + session_len)?;
    let ciphers_len = u16_at(hello, pos)? as usize;
    pos = pos.checked_add(2 + ciphers_len)?;
    let compression_len = *hello.get(pos)? as usize;
    pos = pos.checked_add(1 + compression_len)?;
    let extensions_len = u16_at(hello, pos)? as usize;
    pos = pos.checked_add(2)?;
    let extensions_end = pos.checked_add(extensions_len)?;
    if extensions_end > hello.len() {
        return None;
    }

    while pos + 4 <= extensions_end {
        let kind = u16_at(hello, pos)?;
        let length = u16_at(hello, pos + 2)? as usize;
        pos += 4;
        if pos + length > extensions_end {
            return None;
        }

        if kind == 0x0000 {
            if let Some(name) = server_name(hello, pos, pos + length) {
                return Some(name);
            }
        }
        pos += length;
    }

    None
}

#[cfg(any(target_os = "linux", test))]
fn server_name(hello: &[u8], start: usize, end: usize) -> Option<String> {
    // La longitud de ServerNameList no cuenta sus propios dos bytes.
    let mut pos = start.checked_add(2)?;
    let list_end = pos.checked_add(u16_at(hello, start)? as usize)?;
    if list_end > end {
        return None;
    }

    while pos + 3 <= list_end {
        let kind = hello[pos];
        pos += 1;
        let length = u16_at(hello, pos)? as usize;
        pos += 2;
        let name_end = pos.checked_add(length)?;
        if name_end > list_end {
            return None;
        }
        if kind == 0 && length > 0 {
            let name = std::str::from_utf8(&hello[pos..name_end]).ok()?;
            if plausible_host(name) {
                return Some(name.to_ascii_lowercase());
            }
        }
        pos = name_end;
    }

    None
}

#[cfg(any(target_os = "linux", test))]
fn u16_at(bytes: &[u8], pos: usize) -> Option<u16> {
    let pair = bytes.get(pos..pos.checked_add(2)?)?;
    Some(u16::from_be_bytes([pair[0], pair[1]]))
}

/// Sólo nombres que se puedan enviar con seguridad al proxy de la UPR.
#[cfg(any(target_os = "linux", test))]
fn plausible_host(name: &str) -> bool {
    if name.is_empty() || name.len() > 253 || name.starts_with('.') || name.ends_with('.') {
        return false;
    }
    name.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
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

    #[tokio::test]
    async fn reads_client_hello_and_keeps_leftover() {
        let record = client_hello(b"example.com");
        let mut data = record.clone();
        data.extend_from_slice(b"sobrante");
        let mut cursor = std::io::Cursor::new(data);
        let InitialRecord::Tls { hello, leftover } =
            read_initial_record(&mut cursor).await.unwrap()
        else {
            panic!("se esperaba un ClientHello");
        };

        assert_eq!(hello, record);
        assert_eq!(leftover, b"sobrante");
    }

    #[tokio::test]
    async fn keeps_non_tls_bytes_for_passthrough() {
        let data = b"SaaS conexion\0\x01";
        let mut cursor = std::io::Cursor::new(data.to_vec());
        let InitialRecord::Raw(raw) = read_initial_record(&mut cursor).await.unwrap() else {
            panic!("se esperaba tráfico sin TLS");
        };

        assert_eq!(raw, &data[..1]);
        let mut rest = Vec::new();
        cursor.read_to_end(&mut rest).await.unwrap();
        assert_eq!(rest, &data[1..]);
    }

    #[tokio::test]
    async fn rejects_fake_tls_header_for_passthrough() {
        let data = b"\x16\x00\x01resto";
        let mut cursor = std::io::Cursor::new(data.to_vec());
        let InitialRecord::Raw(raw) = read_initial_record(&mut cursor).await.unwrap() else {
            panic!("se esperaba tráfico sin TLS");
        };

        assert_eq!(raw, b"\x16\x00");
        let mut rest = Vec::new();
        cursor.read_to_end(&mut rest).await.unwrap();
        assert_eq!(rest, &data[2..]);
    }

    #[test]
    fn extracts_sni_from_client_hello() {
        assert_eq!(
            tls_sni(&client_hello(b"Example.COM")).as_deref(),
            Some("example.com")
        );
    }

    #[test]
    fn rejects_hello_without_sni() {
        assert_eq!(tls_sni(b"\x16\x03\x01\x00\x03\x01"), None);
    }

    #[test]
    fn rejects_implausible_sni() {
        let record = client_hello(b"bad host\x00name");
        assert_eq!(tls_sni(&record), None);
    }

    fn client_hello(host: &[u8]) -> Vec<u8> {
        let mut name = Vec::new();
        name.push(0);
        name.extend_from_slice(&(host.len() as u16).to_be_bytes());
        name.extend_from_slice(host);

        let mut list = Vec::new();
        list.extend_from_slice(&(name.len() as u16).to_be_bytes());
        list.extend_from_slice(&name);

        let mut extensions = Vec::new();
        extensions.extend_from_slice(&0u16.to_be_bytes());
        extensions.extend_from_slice(&(list.len() as u16).to_be_bytes());
        extensions.extend_from_slice(&list);

        let mut hello = vec![0x01, 0, 0, 0];
        hello.extend_from_slice(&[0x03, 0x03]);
        hello.extend_from_slice(&[0u8; 32]);
        hello.push(0);
        hello.extend_from_slice(&[0, 2, 0x13, 0x01]);
        hello.push(1);
        hello.push(0);
        hello.extend_from_slice(&(extensions.len() as u16).to_be_bytes());
        hello.extend_from_slice(&extensions);
        let body_len = ((hello.len() - 4) as u32).to_be_bytes();
        hello[1..4].copy_from_slice(&body_len[1..]);

        let mut record = vec![0x16, 0x03, 0x01];
        record.extend_from_slice(&(hello.len() as u16).to_be_bytes());
        record.extend_from_slice(&hello);
        record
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
