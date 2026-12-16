//! Núcleo de red de UPR Proxy Desktop.
//!
//! El proxy local escucha en `127.0.0.1:8081` y encadena cada conexión al
//! proxy de la UPR (`proxy.upr.edu.cu:8080`) usando autenticación Basic.
//! Acepta HTTP `CONNECT` y SOCKS5 en el mismo puerto.

pub mod config;
pub mod server;
pub mod upstream;

mod wire;

pub use config::{
    Config, Credentials, DEFAULT_LISTEN_PORT, DEFAULT_UPSTREAM_HOST, DEFAULT_UPSTREAM_PORT,
};
pub use server::{ProxyServer, RunningServer, ServerError};
pub use upstream::{UpstreamError, UpstreamProxy};
