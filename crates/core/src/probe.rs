//! Prueba de conexión contra el proxy de la UPR.
//!
//! Abre un túnel `CONNECT` real con las credenciales configuradas y traduce el
//! resultado a un estado tipado. Nunca confunde "rechazó las credenciales" con
//! "no hay red".

use std::time::Duration;

use crate::config::{Config, Credentials, DEFAULT_UPSTREAM_HOST};
use crate::upstream::{UpstreamError, UpstreamProxy};

/// Host de prueba. Un `CONNECT` aceptado demuestra que el proxy funciona.
pub const PROBE_TARGET: &str = "www.google.com:443";
/// Tiempo límite por defecto de una prueba.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(8);
/// IP de respaldo del proxy cuando el nombre no resuelve.
pub const FALLBACK_HOST: &str = "10.2.1.80";

/// Resultado detallado de una prueba.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeStatus {
    /// El proxy responde y acepta las credenciales.
    Ok,
    /// El proxy respondió `407`: usuario o contraseña incorrectos.
    AuthFailed,
    /// No se pudo llegar al proxy (red, DNS, timeout).
    Unreachable,
    /// El proxy respondió, pero rechazó el destino.
    Rejected,
    /// Cualquier otro fallo.
    Error,
}

#[derive(Debug, Clone)]
pub struct ProbeResult {
    pub status: ProbeStatus,
    pub message: String,
}

impl ProbeResult {
    pub fn is_ok(&self) -> bool {
        self.status == ProbeStatus::Ok
    }
}

/// Prueba el upstream configurado.
pub async fn check(config: &Config) -> ProbeResult {
    check_with(
        &config.upstream_host,
        config.upstream_port,
        config.credentials.as_ref(),
        PROBE_TIMEOUT,
    )
    .await
}

/// Prueba un upstream explícito. Si el host es `proxy.upr.edu.cu` y falla por
/// red (nunca por credenciales), reintenta contra la IP de respaldo.
pub async fn check_with(
    host: &str,
    port: u16,
    credentials: Option<&Credentials>,
    timeout: Duration,
) -> ProbeResult {
    let first = probe_once(host, port, credentials, timeout).await;

    match first {
        Ok(()) => ProbeResult {
            status: ProbeStatus::Ok,
            message: "El proxy responde y acepta las credenciales.".to_string(),
        },
        Err(error @ UpstreamError::AuthRequired) => ProbeResult {
            status: ProbeStatus::AuthFailed,
            message: format!("El proxy rechazó el usuario o la contraseña ({error})."),
        },
        Err(error) if host == DEFAULT_UPSTREAM_HOST => {
            // Un fallo de red no descarta el 407: si el respaldo responde 407,
            // las credenciales son el problema real.
            match probe_once(FALLBACK_HOST, port, credentials, timeout).await {
                Ok(()) => ProbeResult {
                    status: ProbeStatus::Ok,
                    message: format!(
                        "El dominio del proxy falló ({error}), pero la IP de respaldo {FALLBACK_HOST} responde."
                    ),
                },
                Err(UpstreamError::AuthRequired) => ProbeResult {
                    status: ProbeStatus::AuthFailed,
                    message: "El proxy rechazó el usuario o la contraseña.".to_string(),
                },
                Err(backup_error) => ProbeResult {
                    status: classify(&backup_error),
                    message: format!(
                        "El dominio del proxy falló ({error}) y la IP de respaldo también ({backup_error})."
                    ),
                },
            }
        }
        Err(error) => ProbeResult {
            status: classify(&error),
            message: error.to_string(),
        },
    }
}

async fn probe_once(
    host: &str,
    port: u16,
    credentials: Option<&Credentials>,
    timeout: Duration,
) -> Result<(), UpstreamError> {
    let proxy = UpstreamProxy::new(host, port, credentials.cloned());
    proxy
        .connect_with_timeout(PROBE_TARGET, timeout)
        .await
        .map(|_| ())
}

fn classify(error: &UpstreamError) -> ProbeStatus {
    match error {
        UpstreamError::AuthRequired => ProbeStatus::AuthFailed,
        UpstreamError::Status { .. } => ProbeStatus::Rejected,
        UpstreamError::Connect { .. } | UpstreamError::Timeout(_) => ProbeStatus::Unreachable,
        UpstreamError::Protocol(_) | UpstreamError::Io(_) => ProbeStatus::Error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_errors() {
        assert_eq!(
            classify(&UpstreamError::AuthRequired),
            ProbeStatus::AuthFailed
        );
        assert_eq!(
            classify(&UpstreamError::Status {
                status: 403,
                reason: "Forbidden".into()
            }),
            ProbeStatus::Rejected
        );
        assert_eq!(
            classify(&UpstreamError::Timeout("conectando")),
            ProbeStatus::Unreachable
        );
        assert_eq!(
            classify(&UpstreamError::Protocol("basura".into())),
            ProbeStatus::Error
        );
    }
}
