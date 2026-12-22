//! Activar y restaurar el proxy del sistema operativo.
//!
//! Nunca se escribe en el registro ni en la configuración de escritorio a
//! mano: cada sistema se cambia con su herramienta oficial, para que las
//! aplicaciones se enteren del cambio.
//!
//! - macOS: `networksetup`, servicio por servicio.
//! - Linux: `gsettings` en GNOME y `kwriteconfig` en KDE.
//! - Windows: registro de WinINET y aviso `InternetSetOptionW`, porque sin el
//!   aviso los navegadores siguen usando el proxy anterior.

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

    #[error(
        "este sistema no tiene una herramienta de proxy conocida (se esperaba gsettings o kwriteconfig)"
    )]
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

/// Igual que [`run`] pero sin propagar el fallo: para avisos opcionales.
#[cfg(all(unix, not(target_os = "macos")))]
fn run_quiet(command: &str, args: &[&str]) {
    let _ = Command::new(command).args(args).output();
}

/// Salida de un comando de consulta.
#[cfg(unix)]
fn output_of(command: &str, args: &[&str]) -> Result<String, SysProxyError> {
    let output = Command::new(command)
        .args(args)
        .output()
        .map_err(|source| SysProxyError::Command {
            command: command.to_string(),
            source,
        })?;

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;

    /// Dominios que nunca deben pasar por el proxy local.
    const BYPASS: [&str; 4] = ["localhost", "127.0.0.1", "*.local", "169.254/16"];

    /// Lista los servicios de red sin el aviso de cabecera y sin los
    /// deshabilitados (marcados con `*`).
    fn services() -> Result<Vec<String>, SysProxyError> {
        let text = output_of("networksetup", &["-listallnetworkservices"])?;

        Ok(text
            .lines()
            .skip(1)
            .map(str::trim)
            .filter(|service| !service.is_empty() && !service.starts_with('*'))
            .map(str::to_string)
            .collect())
    }

    fn bypass_domains(service: &str) -> Result<Vec<String>, SysProxyError> {
        let text = output_of("networksetup", &["-getproxybypassdomains", service])?;

        Ok(text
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
            let steps: [&[&str]; 3] = [
                &["-setwebproxy", &service, &host, &port],
                &["-setsecurewebproxy", &service, &host, &port],
                &["-setsocksfirewallproxy", &service, &host, &port],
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
                ["-setsocksfirewallproxystate", service.as_str(), "off"],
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

/// Combina una lista GVariant de GNOME (`['localhost', '::1']`) con los hosts
/// que deben quedar excluidos, sin borrar lo que ya tuviera el usuario.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn merge_gvariant_list(current: &str, wanted: &[&str]) -> String {
    // `gsettings get` puede devolver `@as []`, así que se toma lo que hay
    // entre corchetes en lugar de recortar el prefijo a mano.
    let body = match (current.find('['), current.rfind(']')) {
        (Some(start), Some(end)) if end > start => &current[start + 1..end],
        _ => "",
    };

    let mut entries: Vec<String> = body
        .split(',')
        .map(|entry| {
            entry
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .to_string()
        })
        .filter(|entry| !entry.is_empty())
        .collect();

    for host in wanted {
        if !entries.iter().any(|entry| entry.eq_ignore_ascii_case(host)) {
            entries.push((*host).to_string());
        }
    }

    let quoted = entries
        .iter()
        .map(|entry| format!("'{entry}'"))
        .collect::<Vec<_>>()
        .join(", ");

    format!("[{quoted}]")
}

/// ¿Existe el programa en el `PATH`?
#[cfg(all(unix, not(target_os = "macos")))]
fn which(program: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };

    std::env::split_paths(&path).any(|dir| dir.join(program).is_file())
}

#[cfg(any(all(unix, not(target_os = "macos")), test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinuxBackend {
    Gnome,
    Kde(&'static str),
}

/// Elige el backend de proxy del escritorio Linux.
///
/// KDE suele traer `gsettings` instalado aunque no use los esquemas de GNOME;
/// por eso, si la sesión es KDE/Plasma, se prefiere `kwriteconfig`. En el
/// resto se usa GNOME si sus esquemas responden y, si no, KDE como respaldo.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn choose_linux_backend(
    prefers_kde: bool,
    gnome_ready: bool,
    kde_tool: Option<&'static str>,
) -> Option<LinuxBackend> {
    if prefers_kde && let Some(tool) = kde_tool {
        return Some(LinuxBackend::Kde(tool));
    }
    if gnome_ready {
        return Some(LinuxBackend::Gnome);
    }
    kde_tool.map(LinuxBackend::Kde)
}

#[cfg(all(unix, not(target_os = "macos")))]
mod platform {
    use super::*;

    /// Hosts que no deben pasar por el proxy local.
    const IGNORE_HOSTS: [&str; 3] = ["localhost", "127.0.0.1", "::1"];

    fn prefers_kde() -> bool {
        [
            "XDG_CURRENT_DESKTOP",
            "XDG_SESSION_DESKTOP",
            "DESKTOP_SESSION",
        ]
        .iter()
        .filter_map(|variable| std::env::var(variable).ok())
        .any(|value| {
            let value = value.to_ascii_lowercase();
            value.contains("kde") || value.contains("plasma")
        })
    }

    fn kde_tool() -> Option<&'static str> {
        ["kwriteconfig6", "kwriteconfig5"]
            .into_iter()
            .find(|tool| which(tool))
    }

    fn gnome_ready() -> bool {
        if !which("gsettings") {
            return false;
        }
        Command::new("gsettings")
            .args(["get", "org.gnome.system.proxy", "mode"])
            .output()
            .is_ok_and(|output| output.status.success())
    }

    fn backend() -> Option<LinuxBackend> {
        choose_linux_backend(prefers_kde(), gnome_ready(), kde_tool())
    }

    pub fn enable(listen: SocketAddr) -> Result<(), SysProxyError> {
        match backend() {
            Some(LinuxBackend::Gnome) => enable_gnome(listen),
            Some(LinuxBackend::Kde(tool)) => enable_kde(tool, listen),
            None => Err(SysProxyError::Unsupported),
        }
    }

    pub fn disable() -> Result<(), SysProxyError> {
        match backend() {
            Some(LinuxBackend::Gnome) => disable_gnome(),
            Some(LinuxBackend::Kde(tool)) => disable_kde(tool),
            None => Err(SysProxyError::Unsupported),
        }
    }

    fn enable_gnome(listen: SocketAddr) -> Result<(), SysProxyError> {
        let host = listen.ip().to_string();
        let port = listen.port().to_string();

        run(
            "gsettings",
            &["set", "org.gnome.system.proxy", "mode", "manual"],
        )?;

        for schema in [
            "org.gnome.system.proxy.http",
            "org.gnome.system.proxy.https",
            "org.gnome.system.proxy.socks",
        ] {
            run("gsettings", &["set", schema, "host", &host])?;
            run("gsettings", &["set", schema, "port", &port])?;
        }

        // `use-same-proxy` evita que GNOME mande HTTPS por otro servidor.
        let _ = run(
            "gsettings",
            &["set", "org.gnome.system.proxy", "use-same-proxy", "true"],
        );

        ensure_gnome_ignore_hosts()
    }

    fn disable_gnome() -> Result<(), SysProxyError> {
        run(
            "gsettings",
            &["set", "org.gnome.system.proxy", "mode", "none"],
        )
    }

    /// Añade los hosts locales a `ignore-hosts` conservando los del usuario.
    fn ensure_gnome_ignore_hosts() -> Result<(), SysProxyError> {
        let current = output_of(
            "gsettings",
            &["get", "org.gnome.system.proxy", "ignore-hosts"],
        )?;
        let merged = merge_gvariant_list(&current, &IGNORE_HOSTS);

        if merged == current.trim() {
            return Ok(());
        }

        run(
            "gsettings",
            &["set", "org.gnome.system.proxy", "ignore-hosts", &merged],
        )
    }

    /// KDE guarda el proxy en `kioslaverc` y lo anuncia por D-Bus.
    fn enable_kde(tool: &str, listen: SocketAddr) -> Result<(), SysProxyError> {
        let host = listen.ip().to_string();
        let port = listen.port().to_string();
        let url = format!("http://{host}:{port}");
        let socks = format!("socks://{host}:{port}");
        let no_proxy = IGNORE_HOSTS.join(",");

        set_kde(tool, &[("ProxyType", "1")])?;
        set_kde(
            tool,
            &[
                ("httpProxy", &url),
                ("httpsProxy", &url),
                ("socksProxy", &socks),
                ("NoProxyFor", &no_proxy),
            ],
        )?;
        notify_kde();
        Ok(())
    }

    fn disable_kde(tool: &str) -> Result<(), SysProxyError> {
        set_kde(tool, &[("ProxyType", "0")])?;
        notify_kde();
        Ok(())
    }

    fn set_kde(tool: &str, keys: &[(&str, &str)]) -> Result<(), SysProxyError> {
        for (key, value) in keys {
            run(
                tool,
                &[
                    "--file",
                    "kioslaverc",
                    "--group",
                    "Proxy Settings",
                    "--key",
                    key,
                    value,
                ],
            )?;
        }
        Ok(())
    }

    /// Sin este aviso, las aplicaciones de KDE siguen con el proxy anterior.
    fn notify_kde() {
        let tools: Vec<&str> = ["qdbus", "qdbus6", "qdbus-qt6"]
            .into_iter()
            .filter(|tool| which(tool))
            .collect();
        for tool in tools {
            for service in ["org.kde.kded6", "org.kde.kded5"] {
                for module in ["/modules/proxyscout", "/KPAC"] {
                    run_quiet(
                        tool,
                        &[
                            service,
                            module,
                            "org.kde.KPAC.ProxyScout.reparseConfiguration",
                        ],
                    );
                }
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use windows_sys::Win32::Networking::WinInet::{
        INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED, InternetSetOptionW,
    };

    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";

    pub fn enable(listen: SocketAddr) -> Result<(), SysProxyError> {
        let host = listen.ip();
        let port = listen.port();
        // Sin proxy local para las direcciones de la propia máquina.
        let server = format!("http={host}:{port};https={host}:{port};socks={host}:{port}");

        set("ProxyEnable", "REG_DWORD", "1")?;
        set("ProxyServer", "REG_SZ", &server)?;
        set("ProxyOverride", "REG_SZ", "<local>")?;
        notify();
        Ok(())
    }

    pub fn disable() -> Result<(), SysProxyError> {
        set("ProxyEnable", "REG_DWORD", "0")?;
        notify();
        Ok(())
    }

    fn set(name: &str, kind: &str, value: &str) -> Result<(), SysProxyError> {
        run(
            "reg",
            &["add", KEY, "/v", name, "/t", kind, "/d", value, "/f"],
        )
    }

    /// Avisa a WinINET de que la configuración cambió. Sin esto, los
    /// navegadores que ya están abiertos ignoran el proxy nuevo.
    fn notify() {
        // SAFETY: se pasan punteros nulos, que es el uso documentado de
        // `InternetSetOptionW` para propagar un cambio del registro. La función
        // solo lee el identificador de opción; no se desreferencia nada.
        #[allow(unsafe_code)]
        unsafe {
            InternetSetOptionW(
                std::ptr::null(),
                INTERNET_OPTION_SETTINGS_CHANGED,
                std::ptr::null(),
                0,
            );
            InternetSetOptionW(
                std::ptr::null(),
                INTERNET_OPTION_REFRESH,
                std::ptr::null(),
                0,
            );
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_ignore_hosts_without_losing_user_entries() {
        assert_eq!(
            merge_gvariant_list("['localhost', 'ejemplo.com']", &["127.0.0.1", "::1"]),
            "['localhost', 'ejemplo.com', '127.0.0.1', '::1']"
        );
    }

    #[test]
    fn does_not_repeat_ignore_hosts() {
        let current = "['localhost', '127.0.0.1', '::1']";
        assert_eq!(merge_gvariant_list(current, &["localhost", "::1"]), current);
    }

    #[test]
    fn fills_an_empty_ignore_list() {
        assert_eq!(merge_gvariant_list("@as []", &["::1"]), "['::1']");
    }

    #[test]
    fn linux_backend_prefers_kde_in_a_kde_session() {
        assert_eq!(
            choose_linux_backend(true, true, Some("kwriteconfig6")),
            Some(LinuxBackend::Kde("kwriteconfig6"))
        );
    }

    #[test]
    fn linux_backend_uses_gnome_when_available_else_kde() {
        assert_eq!(
            choose_linux_backend(false, true, Some("kwriteconfig6")),
            Some(LinuxBackend::Gnome)
        );
        assert_eq!(
            choose_linux_backend(false, false, Some("kwriteconfig5")),
            Some(LinuxBackend::Kde("kwriteconfig5"))
        );
        assert_eq!(choose_linux_backend(false, false, None), None);
    }
}
