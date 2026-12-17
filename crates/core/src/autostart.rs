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
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| AutostartError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    std::fs::write(path, contents).map_err(|source| AutostartError::Io {
        path: path.clone(),
        source,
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
    let mut out = String::with_capacity(argument.len() + 4);
    out.push('"');
    for ch in argument.chars() {
        if matches!(ch, '"' | '`' | '$' | '\\' | '%') {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('"');
    out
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

/// Nombre del archivo `.desktop` de arranque automático.
///
/// `APP_ID` ya termina en `.desktop`, así que hay que evitar añadir el sufijo
/// dos veces (`cu.upr.proxy.desktop.desktop`).
#[cfg(any(target_os = "linux", test))]
fn desktop_file_name() -> String {
    if APP_ID.ends_with(".desktop") {
        APP_ID.to_string()
    } else {
        format!("{APP_ID}.desktop")
    }
}

/// Nombre con doble sufijo que escribían las versiones anteriores.
#[cfg(any(target_os = "linux", test))]
fn legacy_desktop_file_name() -> String {
    format!("{APP_ID}.desktop")
}

/// Contenido del archivo de arranque automático.
#[cfg(any(target_os = "linux", test))]
fn desktop_entry(executable: &str) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name=UPR Proxy\n\
         Comment=Proxy local de la Universidad de Pinar del Río\n\
         Exec={exec} {HIDDEN_FLAG}\n\
         TryExec={executable}\n\
         Terminal=false\n\
         StartupNotify=false\n\
         X-GNOME-Autostart-enabled=true\n\
         Categories=Network;\n",
        exec = desktop_quote(executable),
    )
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;

    fn autostart_dir() -> Result<PathBuf, AutostartError> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or(home_dir()?.join(".config"));
        Ok(base.join("autostart"))
    }

    fn desktop_paths() -> Result<Vec<PathBuf>, AutostartError> {
        let dir = autostart_dir()?;
        let current = dir.join(desktop_file_name());
        let legacy = dir.join(legacy_desktop_file_name());
        if current == legacy {
            Ok(vec![current])
        } else {
            Ok(vec![current, legacy])
        }
    }

    pub fn is_enabled() -> Result<bool, AutostartError> {
        Ok(desktop_paths()?.iter().any(|path| path.is_file()))
    }

    pub fn enable() -> Result<(), AutostartError> {
        let path = autostart_dir()?.join(desktop_file_name());
        let exe = executable()?.display().to_string();
        write_file(&path, &desktop_entry(&exe))
    }

    pub fn disable() -> Result<(), AutostartError> {
        for path in desktop_paths()? {
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(source) => return Err(AutostartError::Io { path, source }),
            }
        }
        Ok(())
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
    fn linux_desktop_file_name_has_single_suffix() {
        assert_eq!(desktop_file_name(), "cu.upr.proxy.desktop");
        assert_eq!(legacy_desktop_file_name(), "cu.upr.proxy.desktop.desktop");
    }

    #[test]
    fn linux_desktop_entry_quotes_exec_but_not_tryexec() {
        let entry = desktop_entry("/opt/UPR Proxy/upr-proxy-desktop");
        assert!(entry.contains("Exec=\"/opt/UPR Proxy/upr-proxy-desktop\" --hidden\n"));
        assert!(entry.contains("TryExec=/opt/UPR Proxy/upr-proxy-desktop\n"));
        assert!(!entry.contains("TryExec=\""));
        assert!(entry.ends_with("Categories=Network;\n"));
    }

    #[test]
    fn escapes_xml_values() {
        assert_eq!(
            escape_xml("/App & <UPR> \"Proxy\""),
            "/App &amp; &lt;UPR&gt; &quot;Proxy&quot;"
        );
    }
}
