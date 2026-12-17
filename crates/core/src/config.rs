use std::fmt;
use std::net::SocketAddr;

use serde::{Deserialize, Serialize};

/// Puerto local por defecto del proxy.
pub const DEFAULT_LISTEN_PORT: u16 = 8081;
/// Host del proxy de la UPR.
pub const DEFAULT_UPSTREAM_HOST: &str = "proxy.upr.edu.cu";
/// Puerto del proxy de la UPR.
pub const DEFAULT_UPSTREAM_PORT: u16 = 8080;
/// IP de respaldo del proxy cuando el nombre no resuelve.
pub const FALLBACK_HOST: &str = "10.2.1.80";

/// ¿Es un host del proxy de la UPR con respaldo por IP conocido?
///
/// El nombre canónico y el alias `upstream-proxy` fallen en DNS con frecuencia
/// dentro de la red de la UPR. Ambos deben usar la IP de respaldo.
pub fn is_upr_proxy_host(host: &str) -> bool {
    let host = host.trim().to_ascii_lowercase();
    host == DEFAULT_UPSTREAM_HOST || host.ends_with(".upr.edu.cu")
}

/// Credenciales del proxy de la UPR.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credentials {
    pub username: String,
    pub password: String,
}

impl Credentials {
    pub fn new(username: impl Into<String>, password: impl Into<String>) -> Self {
        Self {
            username: username.into(),
            password: password.into(),
        }
    }
}

// La contraseña nunca debe aparecer en logs ni en mensajes de error.
impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Credentials")
            .field("username", &self.username)
            .field("password", &"<oculta>")
            .finish()
    }
}

/// Configuración del proxy local.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    /// Dirección local donde escucha el proxy. Por defecto `127.0.0.1:8081`.
    pub listen: SocketAddr,
    /// Host del proxy de la UPR.
    pub upstream_host: String,
    /// Puerto del proxy de la UPR.
    pub upstream_port: u16,
    /// Credenciales del portal. Sin ellas el upstream responderá 407.
    pub credentials: Option<Credentials>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            listen: SocketAddr::from(([127, 0, 0, 1], DEFAULT_LISTEN_PORT)),
            upstream_host: DEFAULT_UPSTREAM_HOST.to_string(),
            upstream_port: DEFAULT_UPSTREAM_PORT,
            credentials: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upr_proxy_hosts_include_the_canonical_name_and_alias() {
        assert!(is_upr_proxy_host(DEFAULT_UPSTREAM_HOST));
        assert!(is_upr_proxy_host("upstream-proxy.upr.edu.cu"));
        assert!(is_upr_proxy_host("  PROXY.UPR.EDU.CU  "));
    }

    #[test]
    fn other_hosts_are_not_treated_as_upr() {
        assert!(!is_upr_proxy_host("127.0.0.1"));
        assert!(!is_upr_proxy_host("example.com"));
        assert!(!is_upr_proxy_host("proxy.upr.edu.cu.evil.test"));
    }
}
