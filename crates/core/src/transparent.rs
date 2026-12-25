//! Captura transparente de tráfico.
//!
//! El equivalente al `VpnService` de la app Android: en Linux el tráfico TCP
//! a los puertos 443 y 80 se redirige al proxy local con iptables/ip6tables.
//! En Windows y macOS un ayudante privilegiado crea un túnel TUN y un stack de
//! red en espacio de usuario; ver [`crate::tunnel`].
//!
//! En Linux las reglas viven en cadenas propias y las quita un vigilante
//! cuando el proceso termina, incluso si la app murió de golpe.

use std::io;

#[cfg(target_os = "linux")]
use std::process::{Child, Command, Stdio};

use thiserror::Error;

use crate::{Config, ProxyStats};

/// Puerto donde el proxy local atiende las conexiones redirigidas.
#[cfg(target_os = "linux")]
pub(crate) const TLS_PORT: u16 = 18443;

/// Rango de puertos de origen usado por el reenvío directo no-TLS.
///
/// iptables deja pasar esos puertos para que el reenvío no vuelva a entrar en
/// la cadena de redirección. `SO_MARK` exigiría `CAP_NET_ADMIN`; esto no.
#[cfg(target_os = "linux")]
pub(crate) const PASSTHROUGH_PORT_START: u16 = 18444;
#[cfg(target_os = "linux")]
pub(crate) const PASSTHROUGH_PORT_END: u16 = 18907;

/// Error al instalar la captura transparente.
#[derive(Debug, Error)]
pub enum TransparentError {
    #[error(
        "faltan dependencias para la captura transparente: {0}. Instala iptables, ip6tables y polkit (pkexec)."
    )]
    MissingDependencies(String),
    #[error("no se pudo ejecutar pkexec: {0}")]
    Spawn(#[from] io::Error),
    #[error("no se pudieron aplicar las reglas de captura (revisa pkexec, polkit e iptables): {0}")]
    Rejected(String),
    #[error("las reglas de captura pudieron quedar activas y no se pudieron limpiar: {0}")]
    CleanupPending(String),
    #[error("{0}")]
    Capture(String),
}

/// Reglas de captura activas. Al soltarse restauran iptables e ip6tables.
pub struct TransparentProxy {
    #[cfg(target_os = "linux")]
    watchdog: Option<Child>,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    session: Option<crate::tunnel::CaptureSession>,
}

impl TransparentProxy {
    /// Activa la captura. En Linux requiere `pkexec` y una política de polkit
    /// que permita ejecutar `sh` como root, además de `iptables` e `ip6tables`.
    /// En Windows y macOS pide permisos de administrador y usa `config` para
    /// conectar con el proxy de la UPR.
    pub fn enable(config: &Config) -> Result<Self, TransparentError> {
        #[cfg(target_os = "linux")]
        {
            let _ = config;
            check_dependencies()?;
            // Una ejecución anterior pudo dejar reglas huérfanas.
            let _ = run(cleanup_script());
            let output = run(&setup_script()).map_err(TransparentError::Spawn)?;
            if !output.status.success() {
                let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
                return match run(cleanup_script()) {
                    Ok(cleanup) if cleanup.status.success() => {
                        Err(TransparentError::Rejected(detail))
                    }
                    Ok(cleanup) => {
                        let cleanup_detail =
                            String::from_utf8_lossy(&cleanup.stderr).trim().to_string();
                        Err(TransparentError::CleanupPending(format!(
                            "{detail}; limpieza: {}",
                            if cleanup_detail.is_empty() {
                                format!("código de salida {:?}", cleanup.status.code())
                            } else {
                                cleanup_detail
                            }
                        )))
                    }
                    Err(error) => Err(TransparentError::CleanupPending(format!(
                        "{detail}; limpieza: {error}"
                    ))),
                };
            }

            let watchdog = Command::new("pkexec")
                .arg("sh")
                .arg("-c")
                .arg(watchdog_script())
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok();

            Ok(Self { watchdog })
        }

        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            let session =
                crate::tunnel::CaptureSession::enable(config).map_err(TransparentError::Capture)?;
            Ok(Self {
                session: Some(session),
            })
        }
    }

    /// Quita las reglas y avisa si no se pudieron limpiar.
    pub fn disable_checked(&mut self) -> Result<(), String> {
        #[cfg(target_os = "linux")]
        {
            let result = cleanup_orphans();
            if let Some(mut child) = self.watchdog.take() {
                if result.is_ok() {
                    // Quitar las cadenas hace que el vigilante termine solo;
                    // no se espera a un proceso root desde la interfaz.
                    let _ = child.kill();
                }
                // Si la limpieza falló, el vigilante sigue vivo y limpiará
                // cuando la app termine. En ambos casos se recoge al salir.
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
            result
        }
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            if let Some(session) = self.session.take() {
                session.disable();
            }
            Ok(())
        }
    }

    /// Quita las reglas. Idempotente: no falla si ya se fueron.
    pub fn disable(&mut self) {
        let _ = self.disable_checked();
    }

    /// Sigue activa la captura.
    pub fn is_alive(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            true
        }
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            self.session
                .as_ref()
                .is_some_and(|session| session.is_alive())
        }
    }

    /// Contadores propios de la captura (en Linux los cuenta el proxy local).
    pub fn stats(&self) -> ProxyStats {
        #[cfg(target_os = "linux")]
        {
            ProxyStats::default()
        }
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            self.session
                .as_ref()
                .map(crate::tunnel::CaptureSession::stats)
                .unwrap_or_default()
        }
    }
}

impl Drop for TransparentProxy {
    fn drop(&mut self) {
        self.disable();
    }
}

/// Restaura iptables e ip6tables sin depender del estado de la app.
///
/// Lo llama también el enganche de pánico antes de cerrar.
pub fn cleanup_sync() {
    #[cfg(target_os = "linux")]
    {
        let _ = cleanup_orphans();
    }
}

/// Limpia reglas de captura que hayan quedado huérfanas de una ejecución
/// anterior. En Linux pide permisos con `pkexec`; en macOS y Windows el
/// vigilante del ayudante ya quitó las rutas, así que no hay nada que hacer.
pub fn cleanup_orphans() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let output = run(cleanup_script()).map_err(|error| error.to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
            if detail.is_empty() {
                Err(format!(
                    "pkexec terminó con el código {:?}",
                    output.status.code()
                ))
            } else {
                Err(detail)
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn check_dependencies() -> Result<(), TransparentError> {
    let missing: Vec<&str> = ["iptables", "ip6tables", "pkexec"]
        .into_iter()
        .filter(|program| !command_exists(program))
        .collect();

    if missing.is_empty() {
        Ok(())
    } else {
        Err(TransparentError::MissingDependencies(missing.join(", ")))
    }
}

#[cfg(target_os = "linux")]
fn command_exists(program: &str) -> bool {
    let in_path = std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths)
                .map(|dir| dir.join(program))
                .any(|candidate| candidate.is_file())
        })
        .unwrap_or(false);

    in_path
        || ["/usr/sbin", "/sbin", "/usr/bin", "/bin"]
            .into_iter()
            .any(|dir| std::path::Path::new(dir).join(program).is_file())
}

#[cfg(target_os = "linux")]
fn run(script: &str) -> io::Result<std::process::Output> {
    Command::new("pkexec")
        .arg("sh")
        .arg("-c")
        .arg(script)
        .output()
}

#[cfg(target_os = "linux")]
fn cleanup_script() -> &'static str {
    r#"PATH=/usr/sbin:/sbin:/usr/bin:/bin:$PATH
iptables -t nat -D OUTPUT -j UPR_PROXY 2>/dev/null || true
iptables -t nat -F UPR_PROXY 2>/dev/null || true
iptables -t nat -X UPR_PROXY 2>/dev/null || true
iptables -D OUTPUT -j UPR_PROXY_BLOCK 2>/dev/null || true
iptables -F UPR_PROXY_BLOCK 2>/dev/null || true
iptables -X UPR_PROXY_BLOCK 2>/dev/null || true
ip6tables -t nat -D OUTPUT -j UPR_PROXY_V6 2>/dev/null || true
ip6tables -t nat -F UPR_PROXY_V6 2>/dev/null || true
ip6tables -t nat -X UPR_PROXY_V6 2>/dev/null || true
ip6tables -D OUTPUT -j UPR_PROXY_BLOCK_V6 2>/dev/null || true
ip6tables -F UPR_PROXY_BLOCK_V6 2>/dev/null || true
ip6tables -X UPR_PROXY_BLOCK_V6 2>/dev/null || true
"#
}

#[cfg(target_os = "linux")]
fn setup_script() -> String {
    format!(
        r#"{}
iptables -t nat -N UPR_PROXY 2>/dev/null || true
iptables -t nat -F UPR_PROXY
iptables -t nat -A UPR_PROXY -d 127.0.0.0/8 -j RETURN
iptables -t nat -A UPR_PROXY -p tcp --sport {passthrough_min}:{passthrough_max} -j RETURN
iptables -t nat -A UPR_PROXY -p tcp --dport 443 -j REDIRECT --to-ports {port}
iptables -t nat -A UPR_PROXY -p tcp --dport 80 -j REDIRECT --to-ports {port}
iptables -t nat -C OUTPUT -j UPR_PROXY 2>/dev/null || iptables -t nat -A OUTPUT -j UPR_PROXY
iptables -t nat -C OUTPUT -j UPR_PROXY || exit 1
ip6tables -t nat -N UPR_PROXY_V6 2>/dev/null || true
ip6tables -t nat -F UPR_PROXY_V6
ip6tables -t nat -A UPR_PROXY_V6 -d ::1/128 -j RETURN
ip6tables -t nat -A UPR_PROXY_V6 -p tcp --sport {passthrough_min}:{passthrough_max} -j RETURN
ip6tables -t nat -A UPR_PROXY_V6 -p tcp --dport 443 -j REDIRECT --to-ports {port}
ip6tables -t nat -A UPR_PROXY_V6 -p tcp --dport 80 -j REDIRECT --to-ports {port}
ip6tables -t nat -C OUTPUT -j UPR_PROXY_V6 2>/dev/null || ip6tables -t nat -A OUTPUT -j UPR_PROXY_V6
ip6tables -t nat -C OUTPUT -j UPR_PROXY_V6 || exit 1
exit 0
"#,
        cleanup_script(),
        port = TLS_PORT,
        passthrough_min = PASSTHROUGH_PORT_START,
        passthrough_max = PASSTHROUGH_PORT_END,
    )
}

#[cfg(target_os = "linux")]
fn watchdog_script() -> String {
    format!(
        "PATH=/usr/sbin:/sbin:/usr/bin:/bin:$PATH\nwhile kill -0 {} 2>/dev/null && iptables -t nat -L UPR_PROXY >/dev/null 2>&1; do sleep 2; done\n{}",
        std::process::id(),
        cleanup_script()
    )
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn setup_script_excludes_passthrough_source_ports() {
        let script = setup_script();
        assert!(script.contains(&format!(
            "--sport {}:{}",
            PASSTHROUGH_PORT_START, PASSTHROUGH_PORT_END
        )));
        assert!(!script.contains("udp --dport 443"));
    }

    #[test]
    fn setup_script_captures_http_and_https() {
        let script = setup_script();
        let port = TLS_PORT;

        assert!(script.contains(&format!(
            "iptables -t nat -A UPR_PROXY -p tcp --dport 443 -j REDIRECT --to-ports {port}"
        )));
        assert!(script.contains(&format!(
            "iptables -t nat -A UPR_PROXY -p tcp --dport 80 -j REDIRECT --to-ports {port}"
        )));
        assert!(script.contains(&format!(
            "ip6tables -t nat -A UPR_PROXY_V6 -p tcp --dport 443 -j REDIRECT --to-ports {port}"
        )));
        assert!(script.contains(&format!(
            "ip6tables -t nat -A UPR_PROXY_V6 -p tcp --dport 80 -j REDIRECT --to-ports {port}"
        )));
    }
}
