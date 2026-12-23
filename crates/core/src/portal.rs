//! Auto-login del portal cautivo de la UPR.
//!
//! El portal usa pfSense y acepta un `POST` con `auth_user`/`auth_pass`.
//! Tras autenticar, la IP del equipo queda con acceso el resto del día.
//!
//! El certificado del portal no lo validan los sistemas operativos, así que el
//! cliente TLS acepta certificados inválidos **solo** para este host, que es
//! una constante de este módulo.

use std::time::{Duration, Instant};

use reqwest::Client;
use tracing::{debug, info, warn};

use crate::config::{Config, Credentials};
use crate::probe::{self, ProbeStatus};

/// Portal cautivo de la UPR.
pub const PORTAL_URL: &str = "https://upr-wifi.upr.edu.cu:8003/index.php?zone=upr_wifi";
const PORTAL_ZONE: &str = "upr_wifi";
const REDIR_URL: &str = "http://intranet.upr.edu.cu/";
const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) \
                          AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36";
const POST_TIMEOUT: Duration = Duration::from_secs(10);
const VERIFY_INTERVAL: Duration = Duration::from_millis(700);
/// Las comprobaciones dentro del portal son cortas para no alargar la espera.
const PROBE_TIMEOUT: Duration = Duration::from_secs(3);

/// Resultado del intento de login.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortalOutcome {
    pub ok: bool,
    /// El portal o el proxy rechazaron explícitamente las credenciales.
    pub auth_rejected: bool,
    pub message: String,
}

impl PortalOutcome {
    fn success(message: impl Into<String>) -> Self {
        Self {
            ok: true,
            auth_rejected: false,
            message: message.into(),
        }
    }

    fn failure(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            auth_rejected: false,
            message: message.into(),
        }
    }

    fn rejected(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            auth_rejected: true,
            message: message.into(),
        }
    }
}

/// Asegura el acceso: si el proxy ya responde, no toca el portal; si no,
/// envía el login y espera a que el proxy confirme la sesión.
pub async fn ensure_access(config: &Config, verify_timeout: Duration) -> PortalOutcome {
    let Some(credentials) = config.credentials.as_ref() else {
        return PortalOutcome::failure("Faltan el usuario o la contraseña.");
    };

    if credentials.username.trim().is_empty() || credentials.password.is_empty() {
        return PortalOutcome::failure("Faltan el usuario o la contraseña.");
    }

    let pre = probe_proxy(config).await;
    match pre.status {
        ProbeStatus::Ok => {
            debug!("el proxy ya responde; no hace falta login del portal");
            return PortalOutcome::success("El acceso a internet ya está activo.");
        }
        ProbeStatus::AuthFailed => {
            return PortalOutcome::rejected("El proxy rechazó el usuario o la contraseña.");
        }
        _ => {}
    }

    authenticate(config, verify_timeout).await
}

/// Envía el login al portal y espera a que el proxy confirme el acceso.
///
/// Se usa cuando ya se sabe que el proxy no responde, para no repetir la
/// prueba previa y no duplicar el tiempo de espera.
pub async fn authenticate(config: &Config, verify_timeout: Duration) -> PortalOutcome {
    let Some(credentials) = config.credentials.as_ref() else {
        return PortalOutcome::failure("Faltan el usuario o la contraseña.");
    };

    info!("enviando inicio de sesión al portal de la UPR");
    let posted = post_login(credentials).await;
    if !posted.ok {
        warn!(motivo = %posted.message, "el portal no aceptó el inicio de sesión");
        return posted;
    }

    let deadline = Instant::now() + verify_timeout;
    loop {
        let check = probe_proxy(config).await;
        match check.status {
            ProbeStatus::Ok => {
                info!("el proxy confirmó la sesión tras el login del portal");
                return PortalOutcome::success("Sesión de intranet iniciada.");
            }
            ProbeStatus::AuthFailed => {
                return PortalOutcome::rejected("El portal rechazó el usuario o la contraseña.");
            }
            _ => {}
        }

        if Instant::now() >= deadline {
            break;
        }
        tokio::time::sleep(VERIFY_INTERVAL).await;
    }

    PortalOutcome::failure(
        "El portal no confirmó la sesión. Abre la intranet e inicia sesión manualmente.",
    )
}

async fn probe_proxy(config: &Config) -> probe::ProbeResult {
    probe::check_with(
        &config.upstream_host,
        config.upstream_port,
        config.credentials.as_ref(),
        PROBE_TIMEOUT,
    )
    .await
}

/// Envía el formulario de login y clasifica la respuesta.
pub async fn post_login(credentials: &Credentials) -> PortalOutcome {
    let client = match build_client() {
        Ok(client) => client,
        Err(error) => {
            return PortalOutcome::failure(format!(
                "No se pudo preparar el cliente del portal: {error}"
            ));
        }
    };

    let response = client
        .post(PORTAL_URL)
        .header(reqwest::header::REFERER, PORTAL_URL)
        .header(
            reqwest::header::ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .header(reqwest::header::ACCEPT_LANGUAGE, "es-ES,es;q=0.9,en;q=0.8")
        .form(&[
            ("auth_user", credentials.username.as_str()),
            ("auth_pass", credentials.password.as_str()),
            ("zone", PORTAL_ZONE),
            ("redirurl", REDIR_URL),
            ("accept", "Continue"),
        ])
        .send()
        .await;

    match response {
        Ok(response) => {
            let status = response.status().as_u16();
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("")
                .to_string();
            let body = response.text().await.unwrap_or_default();
            let form_again = has_login_form(&body.to_lowercase());
            info!(
                status,
                bytes = body.len(),
                form_again,
                location = %location,
                "respuesta del portal"
            );
            classify_response(status, &body)
        }
        Err(error) if error.is_timeout() => {
            warn!(%error, "el portal no respondió a tiempo");
            PortalOutcome::failure("El portal de la UPR no respondió a tiempo.")
        }
        Err(error) => {
            warn!(%error, "no se pudo contactar el portal");
            PortalOutcome::failure(format!("No se pudo contactar el portal de la UPR: {error}"))
        }
    }
}

fn build_client() -> Result<Client, reqwest::Error> {
    Client::builder()
        // El portal está en la red local y no debe pasar por el proxy del SO.
        .no_proxy()
        // Certificado del portal no validable por los SO. Solo se usa aquí.
        .danger_accept_invalid_certs(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(POST_TIMEOUT)
        .user_agent(USER_AGENT)
        .build()
}

/// Clasifica la respuesta del portal.
///
/// Si el formulario vuelve con un texto de error, las credenciales son
/// incorrectas. Si vuelve sin texto claro, no se puede afirmar nada: la
/// verificación posterior con el proxy decide.
fn classify_response(status: u16, body: &str) -> PortalOutcome {
    if status >= 400 {
        return PortalOutcome::failure(format!("El portal respondió con un error HTTP {status}."));
    }

    let lower = body.to_lowercase();
    let form_again = has_login_form(&lower);

    let error_text = [
        "invalid",
        "incorrect",
        "denied",
        "authentication failed",
        "login failed",
        "usuario o contraseña",
        "usuario o contrasena",
        "autenticación fallida",
        "autenticacion fallida",
        "contraseña incorrecta",
        "contrasena incorrecta",
        "usuario incorrecto",
        "credenciales incorrectas",
        "invalid credentials",
    ]
    .iter()
    .any(|needle| lower.contains(needle));

    if form_again && error_text {
        return PortalOutcome::rejected("El portal rechazó el usuario o la contraseña.");
    }

    if form_again {
        // El portal volvió a mostrar el formulario sin un error reconocible.
        // No es éxito: la verificación posterior del proxy confirmará o no.
        return PortalOutcome::failure(
            "El portal devolvió el formulario de inicio de sesión sin confirmar la sesión.",
        );
    }

    PortalOutcome::success("Petición de login enviada.")
}

/// Detecta el formulario de login de pfSense en el cuerpo (ya en minúsculas).
fn has_login_form(lower: &str) -> bool {
    lower.contains("name=\"auth_user\"")
        || lower.contains("name='auth_user'")
        || lower.contains("id=\"auth_user\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portal_url_is_upr() {
        let host = PORTAL_URL
            .split_once("://")
            .and_then(|(_, rest)| rest.split_once(':'))
            .map(|(host, _)| host)
            .unwrap();

        assert_eq!(host, "upr-wifi.upr.edu.cu");
        assert!(host.ends_with(".upr.edu.cu"));
    }

    #[test]
    fn rejects_form_with_error_text() {
        let body = r#"
            <form>
              <input type="text" name="auth_user">
              <p>Usuario o contraseña incorrectos</p>
            </form>
        "#;
        let outcome = classify_response(200, body);

        assert!(!outcome.ok);
        assert!(outcome.auth_rejected);
    }

    #[test]
    fn accepts_success_page() {
        let body = "<html><body>Sesión iniciada. Ya puedes navegar.</body></html>";
        let outcome = classify_response(200, body);

        assert!(outcome.ok);
        assert!(!outcome.auth_rejected);
    }

    #[test]
    fn http_error_is_not_auth_rejection() {
        let outcome = classify_response(500, "error interno");

        assert!(!outcome.ok);
        assert!(!outcome.auth_rejected);
    }

    #[test]
    fn form_without_error_text_is_not_success() {
        let body = r#"<form><input name="auth_user"></form>"#;
        let outcome = classify_response(200, body);

        assert!(!outcome.ok);
        assert!(!outcome.auth_rejected);
        assert!(
            outcome.message.contains("formulario"),
            "{}",
            outcome.message
        );
    }
}
