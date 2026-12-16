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
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>ProcessType</key>
    <string>Interactive</string>
</dict>
</plist>
"#,
            exe.display()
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

#[cfg(target_os = "linux")]
mod platform {
    use super::*;

    fn desktop_path() -> Result<PathBuf, AutostartError> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or(home_dir()?.join(".config"));
        Ok(base.join("autostart").join(format!("{APP_ID}.desktop")))
    }

    pub fn is_enabled() -> Result<bool, AutostartError> {
        Ok(desktop_path()?.is_file())
    }

    pub fn enable() -> Result<(), AutostartError> {
        let path = desktop_path()?;
        let exe = executable()?;
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName=UPR Proxy\nComment=Proxy local de la Universidad de Pinar del Río\nExec=\"{}\"\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        write_file(&path, &entry)
    }

    pub fn disable() -> Result<(), AutostartError> {
        let path = desktop_path()?;
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(source) => Err(AutostartError::Io { path, source }),
        }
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
        let output = command_output(
            "reg",
            &[
                "add",
                RUN_KEY,
                "/v",
                VALUE,
                "/t",
                "REG_SZ",
                "/d",
                &format!("\"{}\"", exe.display()),
                "/f",
            ],
        )?;
        if output.status.success() {
            Ok(())
        } else {
            Err(AutostartError::Command {
                command: "reg add".to_string(),
                detail: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            })
        }
    }

    pub fn disable() -> Result<(), AutostartError> {
        let output = command_output("reg", &["delete", RUN_KEY, "/v", VALUE, "/f"])?;
        if output.status.success() {
            Ok(())
        } else {
            // Borrar una clave inexistente no es un fallo real.
            let detail = String::from_utf8_lossy(&output.stderr);
            if detail.contains("no se encontr") || detail.contains("unable to find") {
                Ok(())
            } else {
                Err(AutostartError::Command {
                    command: "reg delete".to_string(),
                    detail: detail.trim().to_string(),
                })
            }
        }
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
}
