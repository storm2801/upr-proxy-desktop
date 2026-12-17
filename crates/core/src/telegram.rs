//! Traducción mínima de IPs de Telegram para el reenvío no-TLS.
//!
//! El cliente de escritorio habla MTProto sobre TCP:443 y no manda SNI. El
//! proxy de la UPR necesita un nombre en la línea `CONNECT`, así que se usan
//! los alias públicos de los data centers conocidos. Otras IPs siguen con el
//! reenvío directo para no romper clientes que usan el puerto 443 con otro
//! protocolo.

use std::net::{IpAddr, SocketAddr};

/// Destinos `CONNECT` para una conexión MTProto: IP literal y alias del DC.
///
/// El proxy acepta la IP en muchos casos y evita una resolución DNS lenta.
/// El alias se deja como respaldo para cuando el proxy rechaza la IP.
pub(crate) fn proxy_targets(target: SocketAddr) -> Option<[String; 2]> {
    let host = proxy_host(target.ip())?;
    let literal = match target.ip() {
        IpAddr::V4(ip) => format!("{ip}:{}", target.port()),
        IpAddr::V6(ip) => format!("[{ip}]:{}", target.port()),
    };

    Some([literal, format!("{host}:{}", target.port())])
}

/// Alias del data center de Telegram al que pertenece `ip`.
fn proxy_host(ip: IpAddr) -> Option<&'static str> {
    let v4 = match ip {
        IpAddr::V4(ip) => ip,
        IpAddr::V6(ip) => ip.to_ipv4_mapped()?,
    };

    match v4.octets() {
        [149, 154, 175, 50..=55] => Some("pluto.telegram.org"),
        [149, 154, 175, 100] => Some("aurora.telegram.org"),
        [149, 154, 167, 41 | 50 | 51] => Some("venus.telegram.org"),
        [149, 154, 167, 91 | 92] => Some("vesta.telegram.org"),
        [91, 108, 56, 100 | 101 | 104 | 116 | 126] => Some("flora.telegram.org"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_known_telegram_addresses() {
        let cases = [
            ("149.154.175.51", "pluto.telegram.org"),
            ("149.154.175.55", "pluto.telegram.org"),
            ("149.154.167.41", "venus.telegram.org"),
            ("149.154.167.92", "vesta.telegram.org"),
            ("149.154.175.100", "aurora.telegram.org"),
            ("91.108.56.104", "flora.telegram.org"),
        ];

        for (address, expected) in cases {
            assert_eq!(proxy_host(address.parse().unwrap()), Some(expected));
        }
    }

    #[test]
    fn tries_ip_before_dc_alias() {
        let target = "149.154.175.51:443".parse().unwrap();
        assert_eq!(
            proxy_targets(target),
            Some([
                "149.154.175.51:443".to_string(),
                "pluto.telegram.org:443".to_string(),
            ])
        );
    }

    #[test]
    fn brackets_ipv6_targets() {
        let target = "[::ffff:149.154.175.51]:443".parse().unwrap();
        let targets = proxy_targets(target).unwrap();

        assert!(targets[0].starts_with('['));
        assert_eq!(targets[1], "pluto.telegram.org:443");
    }

    #[test]
    fn maps_ipv4_mapped_addresses() {
        let address = "::ffff:149.154.175.51".parse().unwrap();
        assert_eq!(proxy_host(address), Some("pluto.telegram.org"));
    }

    #[test]
    fn ignores_unknown_addresses() {
        assert_eq!(proxy_host("149.154.175.60".parse().unwrap()), None);
        assert_eq!(proxy_host("10.2.1.80".parse().unwrap()), None);
        assert_eq!(proxy_host("::1".parse().unwrap()), None);
    }
}
