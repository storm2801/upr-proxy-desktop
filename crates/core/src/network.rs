//! Detección de la red de la UPR.

use std::io;
use std::net::Ipv4Addr;

/// La red de la UPR usa `10.2.0.0/16` para proxy, DNS y clientes.
pub fn is_upr_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    octets[0] == 10 && octets[1] == 2
}

/// ¿Alguna interfaz local tiene una dirección de la red de la UPR?
pub fn is_on_upr_network() -> io::Result<bool> {
    let interfaces = if_addrs::get_if_addrs()?;
    Ok(interfaces.iter().any(|interface| match interface.addr {
        if_addrs::IfAddr::V4(ref address) => is_upr_ipv4(address.ip),
        if_addrs::IfAddr::V6(_) => false,
    }))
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
}
