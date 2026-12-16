//! Activar y restaurar el proxy del sistema operativo.

use std::net::SocketAddr;
use std::process::Command;

/// Errores al cambiar el proxy del sistema.
#[derive(Debug, thiserror::Error)]
pub enum SysProxyError {
    #[error("no se pudo ejecutar {command}: {source}")]
    Command {
        command: String,
        #[source]
        source: std::io::Error,
    },

    #[error("{command} falló: {detail}")]
    Failed { command: String, detail: String },

    #[error("este sistema todavía no tiene soporte para cambiar el proxy")]
    Unsupported,
}

/// Apunta el proxy del sistema a nuestro proxy local.
pub fn enable(listen: SocketAddr) -> Result<(), SysProxyError> {
    platform::enable(listen)
}

/// Quita el proxy del sistema.
pub fn disable() -> Result<(), SysProxyError> {
    platform::disable()
}

fn run(command: &str, args: &[&str]) -> Result<(), SysProxyError> {
    let output = Command::new(command)
        .args(args)
        .output()
        .map_err(|source| SysProxyError::Command {
            command: command.to_string(),
            source,
        })?;

    if output.status.success() {
        return Ok(());
    }

    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let detail = if stderr.is_empty() {
        format!("código de salida {:?}", output.status.code())
    } else {
        stderr
    };

    Err(SysProxyError::Failed {
        command: format!("{command} {}", args.join(" ")),
        detail,
    })
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;

    /// Dominios que nunca deben pasar por el proxy local.
    const BYPASS: [&str; 4] = ["localhost", "127.0.0.1", "*.local", "169.254/16"];

    /// Lista los servicios de red sin el aviso de cabecera y sin los
    /// deshabilitados (marcados con `*`).
    fn services() -> Result<Vec<String>, SysProxyError> {
        let output = Command::new("networksetup")
            .arg("-listallnetworkservices")
            .output()
            .map_err(|source| SysProxyError::Command {
                command: "networksetup -listallnetworkservices".to_string(),
                source,
            })?;

        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .skip(1)
            .map(str::trim)
            .filter(|service| !service.is_empty() && !service.starts_with('*'))
            .map(str::to_string)
            .collect())
    }

    fn bypass_domains(service: &str) -> Result<Vec<String>, SysProxyError> {
        let output = Command::new("networksetup")
            .args(["-getproxybypassdomains", service])
            .output()
            .map_err(|source| SysProxyError::Command {
                command: format!("networksetup -getproxybypassdomains {service}"),
                source,
            })?;

        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with("There aren't"))
            .map(str::to_string)
            .collect())
    }

    /// Añade los dominios locales a la lista existente sin borrar la del
    /// usuario.
    fn ensure_bypass(service: &str) -> Result<(), SysProxyError> {
        let mut domains = bypass_domains(service)?;
        let mut missing = false;

        for domain in BYPASS {
            if !domains.iter().any(|d| d.eq_ignore_ascii_case(domain)) {
                domains.push(domain.to_string());
                missing = true;
            }
        }

        if !missing {
            return Ok(());
        }

        let mut args = vec!["-setproxybypassdomains", service];
        args.extend(domains.iter().map(String::as_str));
        run("networksetup", &args)
    }

    pub fn enable(listen: SocketAddr) -> Result<(), SysProxyError> {
        let host = listen.ip().to_string();
        let port = listen.port().to_string();
        let mut errors = Vec::new();

        for service in services()? {
            let steps: [&[&str]; 2] = [
                &["-setwebproxy", &service, &host, &port],
                &["-setsecurewebproxy", &service, &host, &port],
            ];

            for args in steps {
                if let Err(error) = run("networksetup", args) {
                    errors.push(error.to_string());
                }
            }

            if let Err(error) = ensure_bypass(&service) {
                errors.push(error.to_string());
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(SysProxyError::Failed {
                command: "networksetup".to_string(),
                detail: errors.join("; "),
            })
        }
    }

    pub fn disable() -> Result<(), SysProxyError> {
        let mut errors = Vec::new();

        for service in services()? {
            for args in [
                ["-setwebproxystate", service.as_str(), "off"],
                ["-setsecurewebproxystate", service.as_str(), "off"],
            ] {
                if let Err(error) = run("networksetup", &args) {
                    errors.push(error.to_string());
                }
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(SysProxyError::Failed {
                command: "networksetup".to_string(),
                detail: errors.join("; "),
            })
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod platform {
    use super::*;

    pub fn enable(listen: SocketAddr) -> Result<(), SysProxyError> {
        let host = listen.ip().to_string();
        let port = listen.port().to_string();

        run(
            "gsettings",
            &["set", "org.gnome.system.proxy", "mode", "manual"],
        )?;

        for schema in [
            "org.gnome.system.proxy.http",
            "org.gnome.system.proxy.https",
        ] {
            run("gsettings", &["set", schema, "host", &host])?;
            run("gsettings", &["set", schema, "port", &port])?;
        }

        Ok(())
    }

    pub fn disable() -> Result<(), SysProxyError> {
        run(
            "gsettings",
            &["set", "org.gnome.system.proxy", "mode", "none"],
        )
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;

    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";

    pub fn enable(listen: SocketAddr) -> Result<(), SysProxyError> {
        let server = format!("{}:{}", listen.ip(), listen.port());

        run(
            "reg",
            &[
                "add",
                KEY,
                "/v",
                "ProxyEnable",
                "/t",
                "REG_DWORD",
                "/d",
                "1",
                "/f",
            ],
        )?;
        run(
            "reg",
            &[
                "add",
                KEY,
                "/v",
                "ProxyServer",
                "/t",
                "REG_SZ",
                "/d",
                &server,
                "/f",
            ],
        )?;
        run(
            "reg",
            &[
                "add",
                KEY,
                "/v",
                "ProxyOverride",
                "/t",
                "REG_SZ",
                "/d",
                "<local>",
                "/f",
            ],
        )
    }

    pub fn disable() -> Result<(), SysProxyError> {
        run(
            "reg",
            &[
                "add",
                KEY,
                "/v",
                "ProxyEnable",
                "/t",
                "REG_DWORD",
                "/d",
                "0",
                "/f",
            ],
        )
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
mod platform {
    use super::*;

    pub fn enable(_listen: SocketAddr) -> Result<(), SysProxyError> {
        Err(SysProxyError::Unsupported)
    }

    pub fn disable() -> Result<(), SysProxyError> {
        Err(SysProxyError::Unsupported)
    }
}
