//! Núcleo de red de UPR Proxy Desktop.
//!
//! El proxy local escucha en `127.0.0.1:8081` y encadena cada conexión al
//! proxy de la UPR (`proxy.upr.edu.cu:8080`) usando autenticación Basic.
//! Acepta HTTP `CONNECT` y SOCKS5 en el mismo puerto.

pub mod autostart;
pub mod config;
pub mod creds;
pub mod guidance;
pub mod network;
pub mod portal;
pub mod prefs;
pub mod probe;
pub mod recovery;
pub mod redact;
pub mod server;
pub mod sysproxy;
pub mod transparent;
pub mod upstream;

mod telegram;
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub mod tunnel;
mod wire;

pub use config::{
    Config, Credentials, DEFAULT_LISTEN_PORT, DEFAULT_UPSTREAM_HOST, DEFAULT_UPSTREAM_PORT,
    FALLBACK_HOST,
};
pub use creds::CredError;
pub use portal::{PortalOutcome, ensure_access};
pub use prefs::{Prefs, config_dir};
pub use probe::{ProbeResult, ProbeStatus};
pub use server::{ProxyServer, ProxyStats, RunningServer, ServerError};
pub use sysproxy::{SysProxyError, SystemProxySnapshot};
pub use upstream::{UpstreamError, UpstreamProxy};
