//! Detección de la red de la UPR y de cambios de interfaz.

use std::io;
use std::net::Ipv4Addr;

/// La red de la UPR usa `10.2.0.0/16` para proxy, DNS y clientes.
pub fn is_upr_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    octets[0] == 10 && octets[1] == 2
}

/// ¿Alguna interfaz local tiene una dirección de la red de la UPR?
pub fn is_on_upr_network() -> io::Result<bool> {
    Ok(snapshot()?.on_upr_network)
}

/// Instantánea no secreta de las interfaces IPv4 locales.
///
/// Sirve para detectar cambios de WiFi/cable sin guardar direcciones en disco
/// ni escribir detalles de red en el registro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkSnapshot {
    pub on_upr_network: bool,
    entries: Vec<(String, Ipv4Addr)>,
}

/// Toma una instantánea de las interfaces IPv4 no loopback.
pub fn snapshot() -> io::Result<NetworkSnapshot> {
    let interfaces = if_addrs::get_if_addrs()?;
    Ok(snapshot_from(interfaces))
}

fn snapshot_from(interfaces: Vec<if_addrs::Interface>) -> NetworkSnapshot {
    let mut entries = Vec::new();
    for interface in interfaces {
        if let if_addrs::IfAddr::V4(address) = interface.addr {
            let ip = address.ip;
            if !ip.is_loopback() {
                entries.push((interface.name, ip));
            }
        }
    }
    entries.sort();
    entries.dedup();
    let on_upr_network = entries.iter().any(|(_, ip)| is_upr_ipv4(*ip));
    NetworkSnapshot {
        on_upr_network,
        entries,
    }
}

/// Construye una instantánea desde direcciones sueltas; para pruebas.
#[cfg(test)]
fn snapshot_from_pairs(pairs: &[(&str, std::net::IpAddr)]) -> NetworkSnapshot {
    let mut entries: Vec<(String, Ipv4Addr)> = pairs
        .iter()
        .filter_map(|(name, address)| match address {
            std::net::IpAddr::V4(ip) if !ip.is_loopback() => Some(((*name).to_string(), *ip)),
            _ => None,
        })
        .collect();
    entries.sort();
    entries.dedup();
    let on_upr_network = entries.iter().any(|(_, ip)| is_upr_ipv4(*ip));
    NetworkSnapshot {
        on_upr_network,
        entries,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_upr_range() {
        assert!(is_upr_ipv4(Ipv4Addr::new(10, 2, 1, 80)));
        assert!(is_upr_ipv4(Ipv4Addr::new(10, 2, 144, 1)));
        assert!(!is_upr_ipv4(Ipv4Addr::new(10, 3, 0, 1)));
        assert!(!is_upr_ipv4(Ipv4Addr::new(192, 168, 1, 1)));
        assert!(!is_upr_ipv4(Ipv4Addr::new(127, 0, 0, 1)));
    }

    #[test]
    fn snapshot_tracks_network_changes_without_loopback_noise() {
        let wifi = snapshot_from_pairs(&[
            ("en0", "10.2.4.20".parse().unwrap()),
            ("lo0", "127.0.0.1".parse().unwrap()),
        ]);
        assert!(wifi.on_upr_network);

        let loopback_change = snapshot_from_pairs(&[
            ("en0", "10.2.4.20".parse().unwrap()),
            ("lo0", "127.0.0.2".parse().unwrap()),
        ]);
        assert_eq!(wifi, loopback_change);

        let cable = snapshot_from_pairs(&[("en1", "10.2.4.20".parse().unwrap())]);
        assert_ne!(wifi, cable);

        let outside = snapshot_from_pairs(&[("en0", "192.168.1.20".parse().unwrap())]);
        assert!(!outside.on_upr_network);
        assert_ne!(wifi, outside);
    }
}
