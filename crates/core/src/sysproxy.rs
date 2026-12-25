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
//!
//! Antes de tocar nada se toma una instantánea de la configuración previa.
//! [`restore`] devuelve el equipo a ese estado exacto, no a un valor fijo.

use std::net::SocketAddr;
use std::process::Command;

use serde::{Deserialize, Serialize};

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

    #[error("la instantánea del proxy del sistema no corresponde a este equipo")]
    SnapshotMismatch,
}

/// Instantánea de la configuración del proxy del sistema antes de cambiarla.
///
/// Solo guarda ajustes de red no secretos (servidores, puertos, exclusiones y
/// estados). Nunca incluye usuario, contraseña ni credenciales del portal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "platform", rename_all = "snake_case")]
pub enum SystemProxySnapshot {
    MacOs {
        services: Vec<MacServiceSnapshot>,
    },
    Gnome {
        mode: String,
        autoconfig_url: String,
        use_same_proxy: bool,
        ignore_hosts: String,
        http: GnomeProxyEndpoint,
        https: GnomeProxyEndpoint,
        socks: GnomeProxyEndpoint,
    },
    Kde {
        proxy_type: Option<String>,
        http_proxy: Option<String>,
        https_proxy: Option<String>,
        socks_proxy: Option<String>,
        no_proxy_for: Option<String>,
    },
    Windows {
        proxy_enable: Option<u32>,
        proxy_server: Option<String>,
        proxy_override: Option<String>,
    },
    Unsupported,
}

/// Proxy HTTP, HTTPS o SOCKS de un servicio de red de macOS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacProxySetting {
    pub enabled: bool,
    pub server: String,
    pub port: u16,
}

/// Ajustes de proxy de un servicio de red de macOS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacServiceSnapshot {
    pub name: String,
    pub web: MacProxySetting,
    pub secure_web: MacProxySetting,
    pub socks: MacProxySetting,
    pub bypass: Vec<String>,
}

/// Servidor y puerto de un proxy de GNOME.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GnomeProxyEndpoint {
    pub host: String,
    pub port: u32,
}

/// Toma una instantánea del proxy del sistema actual.
pub fn snapshot() -> Result<SystemProxySnapshot, SysProxyError> {
    platform::snapshot()
}

/// Apunta el proxy del sistema a nuestro proxy local.
pub fn enable(listen: SocketAddr) -> Result<(), SysProxyError> {
    platform::enable(listen)
}

/// Quita el proxy del sistema dejándolo desactivado.
pub fn disable() -> Result<(), SysProxyError> {
    platform::disable()
}

/// Restaura la configuración previa capturada con [`snapshot`].
pub fn restore(snapshot: &SystemProxySnapshot) -> Result<(), SysProxyError> {
    platform::restore(snapshot)
}

/// ¿El proxy del sistema sigue apuntando a `listen` en todos los servicios?
pub fn points_to(listen: SocketAddr) -> Result<bool, SysProxyError> {
    platform::points_to(listen)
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

#[cfg(any(target_os = "macos", test))]
fn parse_mac_proxy(text: &str) -> MacProxySetting {
    let mut enabled = false;
    let mut server = String::new();
    let mut port = 0u16;

    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        match key.trim() {
            "Enabled" => enabled = value.trim().eq_ignore_ascii_case("yes"),
            "Server" => server = value.trim().to_string(),
            "Port" => port = value.trim().parse().unwrap_or(0),
            _ => {}
        }
    }

    MacProxySetting {
        enabled,
        server,
        port,
    }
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

    fn read_setting(command: &str, service: &str) -> Result<MacProxySetting, SysProxyError> {
        let text = output_of("networksetup", &[command, service])?;
        Ok(parse_mac_proxy(&text))
    }

    pub fn snapshot() -> Result<SystemProxySnapshot, SysProxyError> {
        let mut saved = Vec::new();

        for service in services()? {
            saved.push(MacServiceSnapshot {
                web: read_setting("-getwebproxy", &service)?,
                secure_web: read_setting("-getsecurewebproxy", &service)?,
                socks: read_setting("-getsocksfirewallproxy", &service)?,
                bypass: bypass_domains(&service)?,
                name: service,
            });
        }

        Ok(SystemProxySnapshot::MacOs { services: saved })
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

    pub fn restore(snapshot: &SystemProxySnapshot) -> Result<(), SysProxyError> {
        let SystemProxySnapshot::MacOs { services } = snapshot else {
            return Err(SysProxyError::SnapshotMismatch);
        };
        let mut errors = Vec::new();

        for service in services {
            restore_setting(
                &mut errors,
                &service.name,
                "-setwebproxy",
                "-setwebproxystate",
                &service.web,
            );
            restore_setting(
                &mut errors,
                &service.name,
                "-setsecurewebproxy",
                "-setsecurewebproxystate",
                &service.secure_web,
            );
            restore_setting(
                &mut errors,
                &service.name,
                "-setsocksfirewallproxy",
                "-setsocksfirewallproxystate",
                &service.socks,
            );

            let mut args = vec!["-setproxybypassdomains", service.name.as_str()];
            if service.bypass.is_empty() {
                args.push("Empty");
            } else {
                args.extend(service.bypass.iter().map(String::as_str));
            }
            if let Err(error) = run("networksetup", &args) {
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

    fn restore_setting(
        errors: &mut Vec<String>,
        service: &str,
        set_command: &str,
        state_command: &str,
        setting: &MacProxySetting,
    ) {
        if !setting.server.is_empty() && setting.port > 0 {
            let port = setting.port.to_string();
            if let Err(error) = run(
                "networksetup",
                &[set_command, service, &setting.server, &port],
            ) {
                errors.push(error.to_string());
            }
        }
        let state = if setting.enabled { "on" } else { "off" };
        if let Err(error) = run("networksetup", &[state_command, service, state]) {
            errors.push(error.to_string());
        }
    }

    pub fn points_to(listen: SocketAddr) -> Result<bool, SysProxyError> {
        let host = listen.ip().to_string();
        let port = listen.port();
        let addresses = services()?;
        if addresses.is_empty() {
            return Ok(false);
        }

        for service in addresses {
            for command in [
                "-getwebproxy",
                "-getsecurewebproxy",
                "-getsocksfirewallproxy",
            ] {
                let setting = read_setting(command, &service)?;
                if !setting.enabled || setting.server != host || setting.port != port {
                    return Ok(false);
                }
            }
        }

        Ok(true)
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

/// Convierte el valor GVariant de una cadena (`'manual'`) a texto plano.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn parse_gsettings_string(raw: &str) -> String {
    let text = raw.trim();
    let bytes = text.as_bytes();
    if bytes.len() >= 2
        && ((bytes[0] == b'\'' && bytes[bytes.len() - 1] == b'\'')
            || (bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"'))
    {
        let inner = &text[1..text.len() - 1];
        let mut output = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(character) = chars.next() {
            if character == '\\' {
                match chars.next() {
                    Some('\'') => output.push('\''),
                    Some('"') => output.push('"'),
                    Some('\\') => output.push('\\'),
                    Some(other) => {
                        output.push('\\');
                        output.push(other);
                    }
                    None => output.push('\\'),
                }
            } else {
                output.push(character);
            }
        }
        return output;
    }
    text.to_string()
}

#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn parse_gsettings_bool(raw: &str) -> bool {
    raw.trim().eq_ignore_ascii_case("true")
}

#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn parse_gsettings_u32(raw: &str) -> u32 {
    raw.trim().parse().unwrap_or(0)
}

/// Lee las claves de `[Proxy Settings]` del archivo `kioslaverc` de KDE.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn parse_kde_file(text: &str) -> std::collections::BTreeMap<String, String> {
    let mut in_proxy_group = false;
    let mut values = std::collections::BTreeMap::new();

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_proxy_group = line[1..line.len() - 1].trim() == "Proxy Settings";
            continue;
        }
        if in_proxy_group && let Some((key, value)) = line.split_once('=') {
            values.insert(key.trim().to_string(), value.trim().to_string());
        }
    }

    values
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

    pub fn snapshot() -> Result<SystemProxySnapshot, SysProxyError> {
        match backend() {
            Some(LinuxBackend::Gnome) => snapshot_gnome(),
            Some(LinuxBackend::Kde(tool)) => snapshot_kde(tool),
            None => Err(SysProxyError::Unsupported),
        }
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

    pub fn restore(snapshot: &SystemProxySnapshot) -> Result<(), SysProxyError> {
        match snapshot {
            SystemProxySnapshot::Gnome { .. } => restore_gnome(snapshot),
            SystemProxySnapshot::Kde { .. } => {
                let tool = kde_tool().ok_or(SysProxyError::Unsupported)?;
                restore_kde(tool, snapshot)
            }
            _ => Err(SysProxyError::SnapshotMismatch),
        }
    }

    pub fn points_to(listen: SocketAddr) -> Result<bool, SysProxyError> {
        match backend() {
            Some(LinuxBackend::Gnome) => points_to_gnome(listen),
            Some(LinuxBackend::Kde(tool)) => points_to_kde(tool, listen),
            None => Err(SysProxyError::Unsupported),
        }
    }

    fn gsettings_get(schema: &str, key: &str) -> Result<String, SysProxyError> {
        output_of("gsettings", &["get", schema, key])
    }

    fn gsettings_set(schema: &str, key: &str, value: &str) -> Result<(), SysProxyError> {
        run("gsettings", &["set", schema, key, value])
    }

    fn read_gnome_endpoint(schema: &str) -> Result<GnomeProxyEndpoint, SysProxyError> {
        let host = parse_gsettings_string(&gsettings_get(schema, "host")?);
        let port = parse_gsettings_u32(&gsettings_get(schema, "port")?);
        Ok(GnomeProxyEndpoint { host, port })
    }

    fn snapshot_gnome() -> Result<SystemProxySnapshot, SysProxyError> {
        let mode = parse_gsettings_string(&gsettings_get("org.gnome.system.proxy", "mode")?);
        let autoconfig_url =
            parse_gsettings_string(&gsettings_get("org.gnome.system.proxy", "autoconfig-url")?);
        let use_same_proxy =
            parse_gsettings_bool(&gsettings_get("org.gnome.system.proxy", "use-same-proxy")?);
        let ignore_hosts = gsettings_get("org.gnome.system.proxy", "ignore-hosts")?
            .trim()
            .to_string();

        Ok(SystemProxySnapshot::Gnome {
            mode,
            autoconfig_url,
            use_same_proxy,
            ignore_hosts,
            http: read_gnome_endpoint("org.gnome.system.proxy.http")?,
            https: read_gnome_endpoint("org.gnome.system.proxy.https")?,
            socks: read_gnome_endpoint("org.gnome.system.proxy.socks")?,
        })
    }

    fn restore_gnome(snapshot: &SystemProxySnapshot) -> Result<(), SysProxyError> {
        let SystemProxySnapshot::Gnome {
            mode,
            autoconfig_url,
            use_same_proxy,
            ignore_hosts,
            http,
            https,
            socks,
        } = snapshot
        else {
            return Err(SysProxyError::SnapshotMismatch);
        };

        for (schema, endpoint) in [
            ("org.gnome.system.proxy.http", http),
            ("org.gnome.system.proxy.https", https),
            ("org.gnome.system.proxy.socks", socks),
        ] {
            gsettings_set(schema, "host", &endpoint.host)?;
            gsettings_set(schema, "port", &endpoint.port.to_string())?;
        }
        gsettings_set("org.gnome.system.proxy", "autoconfig-url", autoconfig_url)?;
        gsettings_set(
            "org.gnome.system.proxy",
            "use-same-proxy",
            if *use_same_proxy { "true" } else { "false" },
        )?;
        gsettings_set("org.gnome.system.proxy", "ignore-hosts", ignore_hosts)?;
        // El modo va al final: mientras se restauran los extremos, la red no
        // debe quedar apuntando a un proxy a medio configurar.
        gsettings_set("org.gnome.system.proxy", "mode", mode)
    }

    fn points_to_gnome(listen: SocketAddr) -> Result<bool, SysProxyError> {
        let mode = parse_gsettings_string(&gsettings_get("org.gnome.system.proxy", "mode")?);
        if mode != "manual" {
            return Ok(false);
        }
        let host = listen.ip().to_string();
        let port = u32::from(listen.port());
        for schema in [
            "org.gnome.system.proxy.http",
            "org.gnome.system.proxy.https",
            "org.gnome.system.proxy.socks",
        ] {
            let endpoint = read_gnome_endpoint(schema)?;
            if endpoint.host != host || endpoint.port != port {
                return Ok(false);
            }
        }
        Ok(true)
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

    fn delete_kde(tool: &str, key: &str) -> Result<(), SysProxyError> {
        run(
            tool,
            &[
                "--file",
                "kioslaverc",
                "--group",
                "Proxy Settings",
                "--key",
                key,
                "--delete",
            ],
        )
    }

    fn kde_read_tool(write_tool: &str) -> Option<&'static str> {
        let read = match write_tool {
            "kwriteconfig6" => "kreadconfig6",
            "kwriteconfig5" => "kreadconfig5",
            _ => return None,
        };
        which(read).then_some(read)
    }

    fn kde_config_path() -> std::path::PathBuf {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|value| !value.is_empty()) {
            return std::path::PathBuf::from(xdg).join("kioslaverc");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return std::path::PathBuf::from(home)
                .join(".config")
                .join("kioslaverc");
        }
        std::path::PathBuf::from("kioslaverc")
    }

    fn kde_file_values() -> Result<std::collections::BTreeMap<String, String>, SysProxyError> {
        let path = kde_config_path();
        match std::fs::read_to_string(&path) {
            Ok(text) => Ok(parse_kde_file(&text)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok(std::collections::BTreeMap::new())
            }
            Err(error) => Err(SysProxyError::Failed {
                command: format!("leer {}", path.display()),
                detail: error.to_string(),
            }),
        }
    }

    fn read_kde_value(
        tool: &str,
        key: &str,
        file_values: &std::collections::BTreeMap<String, String>,
    ) -> Option<String> {
        const ABSENT: &str = "__UPR_PROXY_ABSENT__";

        if let Some(read_tool) = kde_read_tool(tool)
            && let Ok(output) = Command::new(read_tool)
                .args([
                    "--file",
                    "kioslaverc",
                    "--group",
                    "Proxy Settings",
                    "--key",
                    key,
                    "--default",
                    ABSENT,
                ])
                .output()
            && output.status.success()
        {
            let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if value == ABSENT || value.is_empty() {
                return None;
            }
            return Some(value);
        }

        file_values.get(key).cloned()
    }

    fn snapshot_kde(tool: &str) -> Result<SystemProxySnapshot, SysProxyError> {
        let file_values = kde_file_values()?;
        Ok(SystemProxySnapshot::Kde {
            proxy_type: read_kde_value(tool, "ProxyType", &file_values),
            http_proxy: read_kde_value(tool, "httpProxy", &file_values),
            https_proxy: read_kde_value(tool, "httpsProxy", &file_values),
            socks_proxy: read_kde_value(tool, "socksProxy", &file_values),
            no_proxy_for: read_kde_value(tool, "NoProxyFor", &file_values),
        })
    }

    fn restore_kde(tool: &str, snapshot: &SystemProxySnapshot) -> Result<(), SysProxyError> {
        let SystemProxySnapshot::Kde {
            proxy_type,
            http_proxy,
            https_proxy,
            socks_proxy,
            no_proxy_for,
        } = snapshot
        else {
            return Err(SysProxyError::SnapshotMismatch);
        };

        let entries: [(&str, &Option<String>); 5] = [
            ("ProxyType", proxy_type),
            ("httpProxy", http_proxy),
            ("httpsProxy", https_proxy),
            ("socksProxy", socks_proxy),
            ("NoProxyFor", no_proxy_for),
        ];
        let mut errors = Vec::new();
        for (key, value) in entries {
            let result = match value {
                Some(value) => set_kde(tool, &[(key, value.as_str())]),
                None => delete_kde(tool, key),
            };
            if let Err(error) = result {
                errors.push(error.to_string());
            }
        }
        notify_kde();

        if errors.is_empty() {
            Ok(())
        } else {
            Err(SysProxyError::Failed {
                command: tool.to_string(),
                detail: errors.join("; "),
            })
        }
    }

    fn points_to_kde(tool: &str, listen: SocketAddr) -> Result<bool, SysProxyError> {
        let file_values = kde_file_values()?;
        let host = listen.ip();
        let port = listen.port();
        let http = format!("http://{host}:{port}");
        let socks = format!("socks://{host}:{port}");
        let read = |key: &str| read_kde_value(tool, key, &file_values);

        Ok(read("ProxyType").as_deref() == Some("1")
            && read("httpProxy").as_deref() == Some(http.as_str())
            && read("httpsProxy").as_deref() == Some(http.as_str())
            && read("socksProxy").as_deref() == Some(socks.as_str()))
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

#[cfg(any(target_os = "windows", test))]
fn parse_reg_query_value(output: &str, name: &str) -> Option<String> {
    for line in output.lines() {
        let trimmed = line.trim_start();
        let Some(rest) = trimmed.strip_prefix(name) else {
            continue;
        };
        if !rest.starts_with(char::is_whitespace) {
            continue;
        }
        let rest = rest.trim_start();
        let mut parts = rest.splitn(2, char::is_whitespace);
        let kind = parts.next().unwrap_or_default();
        if !kind.starts_with("REG_") {
            continue;
        }
        let value = parts.next().unwrap_or_default().trim_start();
        return Some(value.to_string());
    }
    None
}

#[cfg(any(target_os = "windows", test))]
fn parse_reg_dword(raw: &str) -> Option<u32> {
    let value = raw.trim();
    if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        u32::from_str_radix(hex, 16).ok()
    } else {
        value.parse().ok()
    }
}

#[cfg(any(target_os = "windows", test))]
fn windows_proxy_points_to(server: &str, listen: SocketAddr) -> bool {
    let target = format!("{}:{}", listen.ip(), listen.port());
    if !server.contains('=') {
        return server.trim() == target;
    }

    let (mut http, mut https, mut socks) = (false, false, false);
    for entry in server.split(';') {
        let Some((protocol, value)) = entry.split_once('=') else {
            continue;
        };
        let matches_target = value.trim() == target;
        match protocol.trim().to_ascii_lowercase().as_str() {
            "http" => http = matches_target,
            "https" => https = matches_target,
            "socks" => socks = matches_target,
            _ => {}
        }
    }
    http && https && socks
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use windows_sys::Win32::Networking::WinInet::{
        INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED, InternetSetOptionW,
    };

    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";

    pub fn snapshot() -> Result<SystemProxySnapshot, SysProxyError> {
        let proxy_enable = match query_value("ProxyEnable")? {
            Some(raw) => parse_reg_dword(&raw),
            None => None,
        };
        let proxy_server = query_value("ProxyServer")?;
        let proxy_override = query_value("ProxyOverride")?;
        Ok(SystemProxySnapshot::Windows {
            proxy_enable,
            proxy_server,
            proxy_override,
        })
    }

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

    pub fn restore(snapshot: &SystemProxySnapshot) -> Result<(), SysProxyError> {
        let SystemProxySnapshot::Windows {
            proxy_enable,
            proxy_server,
            proxy_override,
        } = snapshot
        else {
            return Err(SysProxyError::SnapshotMismatch);
        };

        let mut errors = Vec::new();
        let result = match proxy_enable {
            Some(value) => set("ProxyEnable", "REG_DWORD", &value.to_string()),
            None => delete("ProxyEnable"),
        };
        if let Err(error) = result {
            errors.push(error.to_string());
        }
        let result = match proxy_server {
            Some(value) => set("ProxyServer", "REG_SZ", value),
            None => delete("ProxyServer"),
        };
        if let Err(error) = result {
            errors.push(error.to_string());
        }
        let result = match proxy_override {
            Some(value) => set("ProxyOverride", "REG_SZ", value),
            None => delete("ProxyOverride"),
        };
        if let Err(error) = result {
            errors.push(error.to_string());
        }
        notify();

        if errors.is_empty() {
            Ok(())
        } else {
            Err(SysProxyError::Failed {
                command: "reg".to_string(),
                detail: errors.join("; "),
            })
        }
    }

    pub fn points_to(listen: SocketAddr) -> Result<bool, SysProxyError> {
        let enabled = query_value("ProxyEnable")?.and_then(|raw| parse_reg_dword(&raw));
        if enabled != Some(1) {
            return Ok(false);
        }
        let Some(server) = query_value("ProxyServer")? else {
            return Ok(false);
        };
        Ok(windows_proxy_points_to(&server, listen))
    }

    fn query_value(name: &str) -> Result<Option<String>, SysProxyError> {
        let output = Command::new("reg")
            .args(["query", KEY, "/v", name])
            .output()
            .map_err(|source| SysProxyError::Command {
                command: "reg".to_string(),
                source,
            })?;
        if !output.status.success() {
            return Ok(None);
        }
        let text = String::from_utf8_lossy(&output.stdout);
        Ok(parse_reg_query_value(&text, name))
    }

    fn delete(name: &str) -> Result<(), SysProxyError> {
        let output = Command::new("reg")
            .args(["delete", KEY, "/v", name, "/f"])
            .output()
            .map_err(|source| SysProxyError::Command {
                command: "reg".to_string(),
                source,
            })?;
        if output.status.success() {
            return Ok(());
        }
        if matches!(query_value(name), Ok(None)) {
            return Ok(());
        }
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(SysProxyError::Failed {
            command: format!("reg delete {KEY} /v {name} /f"),
            detail: stderr,
        })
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

    pub fn snapshot() -> Result<SystemProxySnapshot, SysProxyError> {
        Err(SysProxyError::Unsupported)
    }

    pub fn enable(_listen: SocketAddr) -> Result<(), SysProxyError> {
        Err(SysProxyError::Unsupported)
    }

    pub fn disable() -> Result<(), SysProxyError> {
        Err(SysProxyError::Unsupported)
    }

    pub fn restore(_snapshot: &SystemProxySnapshot) -> Result<(), SysProxyError> {
        Err(SysProxyError::Unsupported)
    }

    pub fn points_to(_listen: SocketAddr) -> Result<bool, SysProxyError> {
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

    #[test]
    fn parses_gsettings_values() {
        assert_eq!(parse_gsettings_string("'manual'\n"), "manual");
        assert_eq!(parse_gsettings_string("\"127.0.0.1\""), "127.0.0.1");
        assert_eq!(parse_gsettings_string("'a\\'b'"), "a'b");
        assert!(parse_gsettings_bool("true\n"));
        assert!(!parse_gsettings_bool("false"));
        assert_eq!(parse_gsettings_u32("8080\n"), 8080);
        assert_eq!(parse_gsettings_u32("roto"), 0);
    }

    #[test]
    fn parses_macos_proxy_output() {
        let text = "Enabled: Yes\nServer: 10.2.1.80\nPort: 8080\nAuthenticated Proxy Enabled: 0\n";
        assert_eq!(
            parse_mac_proxy(text),
            MacProxySetting {
                enabled: true,
                server: "10.2.1.80".to_string(),
                port: 8080,
            }
        );
        let off = "Enabled: No\nServer: proxy.upr.edu.cu\nPort: 3128\n";
        assert_eq!(
            parse_mac_proxy(off),
            MacProxySetting {
                enabled: false,
                server: "proxy.upr.edu.cu".to_string(),
                port: 3128,
            }
        );
    }

    #[test]
    fn parses_kde_proxy_group_only() {
        let text = r#"
[General]
ProxyType=9

[Proxy Settings]
ProxyType=1
httpProxy=http://10.2.1.80:8080
NoProxyFor=localhost,127.0.0.1

[Other]
httpProxy=https://ignored.example
"#;
        let values = parse_kde_file(text);
        assert_eq!(values.get("ProxyType").map(String::as_str), Some("1"));
        assert_eq!(
            values.get("httpProxy").map(String::as_str),
            Some("http://10.2.1.80:8080")
        );
        assert_eq!(
            values.get("NoProxyFor").map(String::as_str),
            Some("localhost,127.0.0.1")
        );
        assert!(!values.contains_key("httpsProxy"));
    }

    #[test]
    fn parses_registry_queries_and_dwords() {
        let output = "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings\r\n    ProxyEnable    REG_DWORD    0x1\r\n    ProxyServer    REG_SZ    http=127.0.0.1:8081;https=127.0.0.1:8081;socks=127.0.0.1:8081\r\n";
        assert_eq!(
            parse_reg_query_value(output, "ProxyEnable").as_deref(),
            Some("0x1")
        );
        assert_eq!(
            parse_reg_dword(&parse_reg_query_value(output, "ProxyEnable").unwrap()),
            Some(1)
        );
        assert_eq!(
            parse_reg_query_value(output, "ProxyServer").as_deref(),
            Some("http=127.0.0.1:8081;https=127.0.0.1:8081;socks=127.0.0.1:8081")
        );
        assert_eq!(parse_reg_query_value(output, "ProxyOverride"), None);
        assert_eq!(
            parse_reg_query_value("  ProxyEnable REG_DWORD 0x0", "ProxyEnable").as_deref(),
            Some("0x0")
        );
    }

    #[test]
    fn checks_windows_proxy_target() {
        let listen: SocketAddr = "127.0.0.1:8081".parse().unwrap();
        assert!(windows_proxy_points_to(
            "http=127.0.0.1:8081;https=127.0.0.1:8081;socks=127.0.0.1:8081",
            listen
        ));
        assert!(!windows_proxy_points_to(
            "http=127.0.0.1:8081;https=10.2.1.80:8080;socks=127.0.0.1:8081",
            listen
        ));
        assert!(windows_proxy_points_to("127.0.0.1:8081", listen));
        assert!(!windows_proxy_points_to("127.0.0.1:8082", listen));
    }

    #[test]
    fn snapshot_serializes_without_credentials() {
        let snapshot = SystemProxySnapshot::Kde {
            proxy_type: Some("1".to_string()),
            http_proxy: Some("http://10.2.1.80:8080".to_string()),
            https_proxy: Some("http://10.2.1.80:8080".to_string()),
            socks_proxy: None,
            no_proxy_for: Some("localhost".to_string()),
        };
        let json = serde_json::to_string(&snapshot).unwrap();
        assert!(json.contains("\"platform\":\"kde\""));
        let back: SystemProxySnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(back, snapshot);
        assert!(!json.contains("password"));
        assert!(!json.contains("username"));
    }
}
