//! Arranque automático al iniciar sesión.
//!
//! Cada sistema tiene su propio mecanismo, así que aquí se encapsulan los tres:
//! LaunchAgent en macOS, `.desktop` en Linux y la clave `Run` en Windows.
//! Todas las funciones son idempotentes.

use std::path::PathBuf;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::process::Command;

/// Identificador estable usado por los tres sistemas.
pub const APP_ID: &str = "cu.upr.proxy.desktop";

/// Argumento que arranca la app oculta en la bandeja. El arranque automático
/// no debe abrir una ventana encima del escritorio.
pub const HIDDEN_FLAG: &str = "--hidden";

/// Errores al consultar o cambiar el arranque automático.
#[derive(Debug, thiserror::Error)]
pub enum AutostartError {
    #[error("este sistema no permite arranque automático")]
    Unsupported,

    #[error("no se pudo leer la carpeta de configuración del usuario")]
    NoHome,

    #[error("no se pudo escribir {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("{command} falló: {detail}")]
    Command { command: String, detail: String },
}

/// ¿Está activado el arranque automático para este ejecutable?
pub fn is_enabled() -> Result<bool, AutostartError> {
    platform::is_enabled()
}

/// Activa el arranque automático del ejecutable actual.
pub fn enable() -> Result<(), AutostartError> {
    platform::enable()
}

/// Desactiva el arranque automático.
pub fn disable() -> Result<(), AutostartError> {
    platform::disable()
}

fn executable() -> Result<PathBuf, AutostartError> {
    std::env::current_exe().map_err(|source| AutostartError::Io {
        path: PathBuf::from("ejecutable actual"),
        source,
    })
}

#[cfg(any(target_os = "macos", target_os = "linux", test))]
fn write_file(path: &PathBuf, contents: &str) -> Result<(), AutostartError> {
    path.parent()
        .map(|parent| {
            std::fs::create_dir_all(parent).map_err(|source| AutostartError::Io {
                path: parent.to_path_buf(),
                source,
            })
        })
        .transpose()
        .and_then(|_| {
            std::fs::write(path, contents).map_err(|source| AutostartError::Io {
                path: path.clone(),
                source,
            })
        })
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn home_dir() -> Result<PathBuf, AutostartError> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or(AutostartError::NoHome)
}

/// Escapa un valor para el XML del LaunchAgent.
#[cfg(any(target_os = "macos", test))]
fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Cita un argumento para la línea `Exec` de un archivo `.desktop`.
///
/// La especificación de escritorio exige entrecomillar y escapar `"`, `` ` ``,
/// `$`, `\` y el código de campo `%`.
#[cfg(any(target_os = "linux", test))]
fn desktop_quote(argument: &str) -> String {
    let body = argument.chars().flat_map(|ch| {
        let escape = matches!(ch, '"' | '`' | '$' | '\\' | '%').then_some('\\');
        escape.into_iter().chain(std::iter::once(ch))
    });
    std::iter::once('"')
        .chain(body)
        .chain(std::iter::once('"'))
        .collect()
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn command_output(program: &str, args: &[&str]) -> Result<std::process::Output, AutostartError> {
    Command::new(program)
        .args(args)
        .output()
        .map_err(|source| AutostartError::Io {
            path: PathBuf::from(program),
            source,
        })
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;

    fn plist_path() -> Result<PathBuf, AutostartError> {
        Ok(home_dir()?
            .join("Library/LaunchAgents")
            .join(format!("{APP_ID}.plist")))
    }

    pub fn is_enabled() -> Result<bool, AutostartError> {
        Ok(plist_path()?.is_file())
    }

    pub fn enable() -> Result<(), AutostartError> {
        let path = plist_path()?;
        let exe = executable()?;
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{APP_ID}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{}</string>
        <string>{HIDDEN_FLAG}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>ProcessType</key>
    <string>Interactive</string>
</dict>
</plist>
"#,
            escape_xml(&exe.display().to_string())
        );
        write_file(&path, &plist)?;

        // Si ya estaba cargado, `bootstrap` devuelve un error inofensivo.
        let _ = Command::new("launchctl")
            .args([
                "bootstrap",
                &format!("gui/{}", user_id()),
                &path.to_string_lossy(),
            ])
            .output();
        Ok(())
    }

    pub fn disable() -> Result<(), AutostartError> {
        let path = plist_path()?;
        let _ = Command::new("launchctl")
            .args([
                "bootout",
                &format!("gui/{}", user_id()),
                &path.to_string_lossy(),
            ])
            .output();
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(source) => Err(AutostartError::Io { path, source }),
        }
    }

    fn user_id() -> u32 {
        // `id -u` evita depender de libc.
        command_output("id", &["-u"])
            .ok()
            .and_then(|output| String::from_utf8(output.stdout).ok())
            .and_then(|text| text.trim().parse().ok())
            .unwrap_or(501)
    }
}

#[cfg(any(target_os = "linux", test))]
fn desktop_file_name() -> String {
    format!(
        "{}.desktop",
        APP_ID.strip_suffix(".desktop").unwrap_or(APP_ID)
    )
}

#[cfg(any(target_os = "linux", test))]
fn legacy_desktop_file_name() -> String {
    format!("{APP_ID}.desktop")
}

#[cfg(any(target_os = "linux", test))]
fn desktop_entry(executable: &str) -> String {
    [
        "[Desktop Entry]".to_string(),
        "Type=Application".to_string(),
        "Version=1.0".to_string(),
        "Name=UPR Proxy".to_string(),
        "Comment=Proxy local de la Universidad de Pinar del Río".to_string(),
        format!("Exec={} {HIDDEN_FLAG}", desktop_quote(executable)),
        format!("TryExec={}", desktop_quote(executable)),
        "Terminal=false".to_string(),
        "StartupNotify=false".to_string(),
        "X-GNOME-Autostart-enabled=true".to_string(),
        "Categories=Network;".to_string(),
        String::new(),
    ]
    .join("\n")
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;

    fn autostart_dir() -> Result<PathBuf, AutostartError> {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| home_dir().ok().map(|home| home.join(".config")))
            .ok_or(AutostartError::NoHome)
            .map(|base| base.join("autostart"))
    }

    fn desktop_path() -> Result<PathBuf, AutostartError> {
        autostart_dir().map(|dir| dir.join(desktop_file_name()))
    }

    fn desktop_paths() -> Result<Vec<PathBuf>, AutostartError> {
        autostart_dir().map(|dir| {
            [desktop_file_name(), legacy_desktop_file_name()]
                .into_iter()
                .map(|name| dir.join(name))
                .fold(Vec::new(), |mut paths, path| {
                    if !paths.contains(&path) {
                        paths.push(path);
                    }
                    paths
                })
        })
    }

    pub fn is_enabled() -> Result<bool, AutostartError> {
        desktop_paths().map(|paths| paths.iter().any(|path| path.is_file()))
    }

    pub fn enable() -> Result<(), AutostartError> {
        desktop_path().and_then(|path| {
            executable()
                .map(|exe| desktop_entry(&exe.display().to_string()))
                .and_then(|entry| write_file(&path, &entry))
        })
    }

    pub fn disable() -> Result<(), AutostartError> {
        desktop_paths().and_then(|paths| {
            paths.into_iter().try_fold((), |_, path| {
                std::fs::remove_file(&path).or_else(|error| {
                    (error.kind() == std::io::ErrorKind::NotFound)
                        .then_some(())
                        .ok_or(AutostartError::Io {
                            path,
                            source: error,
                        })
                })
            })
        })
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;

    const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE: &str = "UPRProxy";

    pub fn is_enabled() -> Result<bool, AutostartError> {
        let output = command_output("reg", &["query", RUN_KEY, "/v", VALUE])?;
        Ok(output.status.success())
    }

    pub fn enable() -> Result<(), AutostartError> {
        let exe = executable()?;
        let command = format!("\"{}\" {HIDDEN_FLAG}", exe.display());
        let output = command_output(
            "reg",
            &[
                "add", RUN_KEY, "/v", VALUE, "/t", "REG_SZ", "/d", &command, "/f",
            ],
        )?;
        if output.status.success() {
            Ok(())
        } else {
            Err(AutostartError::Command {
                command: "reg add".to_string(),
                detail: command_detail(&output),
            })
        }
    }

    pub fn disable() -> Result<(), AutostartError> {
        // Borrar una clave que no existe es correcto, pero el mensaje de error
        // de `reg` depende del idioma del sistema. Por eso se consulta antes
        // en vez de interpretar el texto.
        if !is_enabled()? {
            return Ok(());
        }

        let output = command_output("reg", &["delete", RUN_KEY, "/v", VALUE, "/f"])?;
        if output.status.success() {
            Ok(())
        } else {
            Err(AutostartError::Command {
                command: "reg delete".to_string(),
                detail: command_detail(&output),
            })
        }
    }
}

/// Texto de error de un comando, con el código de salida si no hay salida.
#[cfg(target_os = "windows")]
fn command_detail(output: &std::process::Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if stderr.is_empty() {
        format!("código de salida {:?}", output.status.code())
    } else {
        stderr
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
mod platform {
    use super::*;

    pub fn is_enabled() -> Result<bool, AutostartError> {
        Err(AutostartError::Unsupported)
    }

    pub fn enable() -> Result<(), AutostartError> {
        Err(AutostartError::Unsupported)
    }

    pub fn disable() -> Result<(), AutostartError> {
        Err(AutostartError::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_removes_configuration() {
        let dir = std::env::temp_dir().join(format!("upr-autostart-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let path = dir.join("prueba.plist");
        write_file(&path, "contenido").unwrap();
        assert!(path.is_file());
        std::fs::remove_file(&path).unwrap();
        assert!(!path.is_file());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn quotes_desktop_exec_arguments() {
        assert_eq!(desktop_quote("/opt/upr proxy"), "\"/opt/upr proxy\"");
        assert_eq!(
            desktop_quote("/tmp/\"raro\"/100%"),
            "\"/tmp/\\\"raro\\\"/100\\%\""
        );
        assert_eq!(desktop_quote("$HOME/`x`"), "\"\\$HOME/\\`x\\`\"");
    }

    #[test]
    fn escapes_xml_values() {
        assert_eq!(
            escape_xml("/App & <UPR> \"Proxy\""),
            "/App &amp; &lt;UPR&gt; &quot;Proxy&quot;"
        );
    }

    #[test]
    fn linux_desktop_file_name_has_single_suffix() {
        assert_eq!(desktop_file_name(), "cu.upr.proxy.desktop");
    }

    #[test]
    fn linux_desktop_entry_quotes_exec_and_tryexec() {
        let entry = desktop_entry("/opt/UPR Proxy/upr-proxy-desktop");
        assert!(entry.contains("Exec=\"/opt/UPR Proxy/upr-proxy-desktop\" --hidden\n"));
        assert!(entry.contains("TryExec=\"/opt/UPR Proxy/upr-proxy-desktop\"\n"));
        assert!(entry.ends_with("Categories=Network;\n"));
    }
}
