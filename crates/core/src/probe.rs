//! Prueba de conexión contra el proxy de la UPR.
//!
//! Abre un túnel `CONNECT` real con las credenciales configuradas y traduce el
//! resultado a un estado tipado. Nunca confunde "rechazó las credenciales" con
//! "no hay red".

use std::io;
use std::time::Duration;

use tracing::{debug, warn};

use crate::config::{Config, Credentials, is_upr_proxy_host};
use crate::guidance;
use crate::network;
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
            message: "El proxy responde y acepta tus credenciales.".to_string(),
        },
        Err(ProbeFailure {
            error: UpstreamError::AuthRequired,
            details,
        }) => {
            warn!(host, port, %details, "el proxy rechazó las credenciales");
            ProbeResult {
                status: ProbeStatus::AuthFailed,
                message: guidance::credentials_rejected("El proxy"),
            }
        }
        Err(failure) if is_upr_proxy_host(host) => {
            // Un fallo de red no descarta el 407: si el respaldo responde 407,
            // las credenciales son el problema real.
            match probe_once(FALLBACK_HOST, port, credentials, timeout).await {
                Ok(()) => {
                    debug!(
                        host,
                        primary_error = %failure.details,
                        "el proxy responde por la IP de respaldo"
                    );
                    ProbeResult {
                        status: ProbeStatus::Ok,
                        message: "El proxy responde usando la dirección de respaldo de la UPR."
                            .to_string(),
                    }
                }
                Err(ProbeFailure {
                    error: UpstreamError::AuthRequired,
                    details,
                }) => {
                    warn!(
                        host,
                        port,
                        primary = %failure.details,
                        backup = %details,
                        "el proxy rechazó las credenciales"
                    );
                    ProbeResult {
                        status: ProbeStatus::AuthFailed,
                        message: guidance::credentials_rejected("El proxy"),
                    }
                }
                Err(backup) => {
                    warn!(
                        host,
                        port,
                        primary = %failure.details,
                        backup = %backup.details,
                        "no se pudo conectar al proxy de la UPR"
                    );
                    let on_upr = network::is_on_upr_network().unwrap_or(false);
                    ProbeResult {
                        status: classify(&backup.error),
                        message: failure_message(&backup.error, on_upr, true),
                    }
                }
            }
        }
        Err(failure) => {
            warn!(
                host,
                port,
                detail = %failure.details,
                "no se pudo conectar al proxy configurado"
            );
            ProbeResult {
                status: classify(&failure.error),
                message: failure_message(&failure.error, false, false),
            }
        }
    }
}

/// Traduce un fallo técnico a una alerta con pasos para el usuario.
fn failure_message(error: &UpstreamError, on_upr: bool, is_upr_host: bool) -> String {
    if is_upr_host {
        match error {
            UpstreamError::AuthRequired => guidance::credentials_rejected("El proxy"),
            UpstreamError::Connect { source, .. } => match source.kind() {
                io::ErrorKind::ConnectionRefused => guidance::upr_proxy_refused(),
                io::ErrorKind::PermissionDenied => guidance::connection_blocked(),
                io::ErrorKind::TimedOut => guidance::upr_proxy_timeout(),
                _ if on_upr => guidance::upr_proxy_unreachable(),
                _ => guidance::not_on_upr_network(),
            },
            UpstreamError::Timeout(_) => guidance::upr_proxy_timeout(),
            UpstreamError::Status { .. } => guidance::upr_proxy_http_error(),
            UpstreamError::Protocol(_) | UpstreamError::Io(_) => {
                guidance::upr_proxy_unexpected_response()
            }
        }
    } else {
        match error {
            UpstreamError::AuthRequired => guidance::credentials_rejected("El proxy"),
            UpstreamError::Connect { source, .. } => match source.kind() {
                io::ErrorKind::ConnectionRefused => guidance::custom_proxy_refused(),
                io::ErrorKind::PermissionDenied => guidance::connection_blocked(),
                io::ErrorKind::TimedOut => guidance::custom_proxy_timeout(),
                _ => guidance::custom_proxy_unreachable(),
            },
            UpstreamError::Timeout(_) => guidance::custom_proxy_timeout(),
            UpstreamError::Status { .. } => guidance::custom_proxy_http_error(),
            UpstreamError::Protocol(_) | UpstreamError::Io(_) => {
                guidance::custom_proxy_unexpected_response()
            }
        }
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

    fn connect_error(kind: io::ErrorKind) -> UpstreamError {
        UpstreamError::Connect {
            host: "proxy.upr.edu.cu".into(),
            port: 8080,
            source: io::Error::new(kind, "detalle técnico que no debe verse"),
        }
    }

    #[test]
    fn failure_messages_are_instructive_and_hide_raw_details() {
        let errors = [
            connect_error(io::ErrorKind::NetworkUnreachable),
            connect_error(io::ErrorKind::ConnectionRefused),
            connect_error(io::ErrorKind::PermissionDenied),
            connect_error(io::ErrorKind::TimedOut),
            UpstreamError::Timeout("enviando el CONNECT"),
            UpstreamError::Status {
                status: 503,
                reason: "Service Unavailable".into(),
            },
            UpstreamError::Protocol("respuesta inválida".into()),
            UpstreamError::AuthRequired,
        ];

        for error in &errors {
            for (on_upr, is_upr) in [(false, true), (true, true), (false, false)] {
                let message = failure_message(error, on_upr, is_upr);
                assert!(
                    message.contains("\n\n1. "),
                    "faltan pasos para {error:?}: {message}"
                );
                assert!(
                    !message.contains("detalle técnico"),
                    "se filtró el error técnico: {message}"
                );
                assert!(
                    !message.contains("Service Unavailable"),
                    "se filtró el motivo HTTP: {message}"
                );
            }
        }
    }

    #[test]
    fn off_upr_network_mentions_wifi_and_upr_network() {
        let message = failure_message(
            &connect_error(io::ErrorKind::NetworkUnreachable),
            false,
            true,
        );
        assert!(message.contains("WiFi"), "{message}");
        assert!(message.contains("red de la UPR"), "{message}");
    }

    #[test]
    fn on_upr_network_points_to_intranet_and_vpn() {
        let message = failure_message(
            &connect_error(io::ErrorKind::NetworkUnreachable),
            true,
            true,
        );
        assert!(message.contains("Intranet"), "{message}");
        assert!(message.contains("VPN"), "{message}");
    }
}
