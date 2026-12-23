//! Prueba de conexión contra el proxy de la UPR.
//!
//! Abre un túnel `CONNECT` real con las credenciales configuradas y traduce el
//! resultado a un estado tipado. Nunca confunde "rechazó las credenciales" con
//! "no hay red".

use std::time::Duration;

use tracing::debug;

use crate::config::{Config, Credentials, is_upr_proxy_host};
use crate::upstream::{UpstreamError, UpstreamProxy};

/// Destinos de prueba. Un `CONNECT` aceptado demuestra que el proxy funciona.
///
/// Se prueban varios destinos porque el proxy de la UPR puede responder `503`
/// a un sitio concreto (por ejemplo, `www.google.com`) y sí aceptar otros.
pub const PROBE_TARGETS: &[&str] = &["example.com:443", "github.com:443", "www.google.com:443"];
/// Tiempo límite por defecto de una prueba.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(8);
/// IP de respaldo del proxy cuando el nombre no resuelve.
pub use crate::config::FALLBACK_HOST;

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

/// Prueba un upstream explícito. Si el host es de la UPR y falla por red
/// (nunca por credenciales), reintenta contra la IP de respaldo.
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
        Err(ProbeFailure {
            error: UpstreamError::AuthRequired,
            ..
        }) => ProbeResult {
            status: ProbeStatus::AuthFailed,
            message:
                "El proxy rechazó el usuario o la contraseña (407 Proxy Authentication Required)."
                    .to_string(),
        },
        Err(failure) if is_upr_proxy_host(host) => {
            // Un fallo de red no descarta el 407: si el respaldo responde 407,
            // las credenciales son el problema real.
            match probe_once(FALLBACK_HOST, port, credentials, timeout).await {
                Ok(()) => ProbeResult {
                    status: ProbeStatus::Ok,
                    message: format!(
                        "El dominio del proxy falló ({}), pero la IP de respaldo {FALLBACK_HOST} responde.",
                        failure.details
                    ),
                },
                Err(ProbeFailure {
                    error: UpstreamError::AuthRequired,
                    ..
                }) => ProbeResult {
                    status: ProbeStatus::AuthFailed,
                    message: "El proxy rechazó el usuario o la contraseña (407 Proxy Authentication Required)."
                        .to_string(),
                },
                Err(backup) => ProbeResult {
                    status: classify(&backup.error),
                    message: format!(
                        "El dominio del proxy falló ({}) y la IP de respaldo también ({}).",
                        failure.details, backup.details
                    ),
                },
            }
        }
        Err(failure) => ProbeResult {
            status: classify(&failure.error),
            message: failure.details,
        },
    }
}

/// Fallo de todos los destinos de una prueba contra un mismo candidato.
struct ProbeFailure {
    error: UpstreamError,
    details: String,
}

async fn probe_once(
    host: &str,
    port: u16,
    credentials: Option<&Credentials>,
    timeout: Duration,
) -> Result<(), ProbeFailure> {
    let proxy = UpstreamProxy::new(host, port, credentials.cloned());
    // `check_with` prueba por separado el host configurado y la IP de
    // respaldo. Aquí se restringe este intento al host indicado para no
    // repetir la IP dos veces y saber qué candidato falló.
    let proxy = if is_upr_proxy_host(host) {
        proxy.with_fallback(host, port)
    } else {
        proxy
    };

    let attempt = async {
        let mut failures: Vec<(String, UpstreamError)> = Vec::new();

        for target in PROBE_TARGETS {
            match proxy.connect_with_timeout(target, timeout).await {
                Ok(_) => return Ok(()),
                Err(error @ UpstreamError::AuthRequired) => {
                    let details = format!("{target}: {error}");
                    return Err(ProbeFailure { error, details });
                }
                Err(error) => {
                    debug!(%target, %error, "destino de prueba falló");
                    failures.push(((*target).to_string(), error));
                }
            }
        }

        let details = failures
            .iter()
            .map(|(target, error)| format!("{target}: {error}"))
            .collect::<Vec<_>>()
            .join("; ");
        let chosen = failures
            .iter()
            .position(|(_, error)| matches!(error, UpstreamError::Status { .. }))
            .unwrap_or(0);
        let (_, error) = failures.swap_remove(chosen);
        Err(ProbeFailure { error, details })
    };

    match tokio::time::timeout(timeout, attempt).await {
        Ok(result) => result,
        Err(_) => Err(ProbeFailure {
            error: UpstreamError::Timeout("probando los destinos de prueba"),
            details: format!("tiempo agotado probando {}", PROBE_TARGETS.join(", ")),
        }),
    }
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
