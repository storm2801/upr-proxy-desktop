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
