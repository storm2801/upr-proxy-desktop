//! Preferencias no secretas de la aplicación.
//!
//! Se guardan en un JSON dentro del directorio de configuración del usuario.
//! Las credenciales nunca pasan por aquí: van al llavero del sistema.
//!
//! Si el archivo falta, está corrupto o trae valores imposibles, se usan los
//! valores por defecto. Abrir la app nunca debe fallar por una preferencia.

use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::config::{DEFAULT_LISTEN_PORT, DEFAULT_UPSTREAM_HOST, DEFAULT_UPSTREAM_PORT};

/// Preferencias que se recuerdan entre ejecuciones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub upstream_host: String,
    pub upstream_port: u16,
    pub local_port: u16,
    pub use_system_proxy: bool,
    pub portal_on_start: bool,
    pub close_to_tray: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            upstream_host: DEFAULT_UPSTREAM_HOST.to_string(),
            upstream_port: DEFAULT_UPSTREAM_PORT,
            local_port: DEFAULT_LISTEN_PORT,
            use_system_proxy: true,
            portal_on_start: false,
            close_to_tray: true,
        }
    }
}

impl Prefs {
    /// Ruta del archivo de preferencias, si el sistema expone un directorio.
    pub fn path() -> Option<PathBuf> {
        Some(config_dir()?.join("prefs.json"))
    }

    /// Carga las preferencias, saneando lo que venga fuera de rango.
    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };

        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Self::default();
        };

        match serde_json::from_str::<Self>(&raw) {
            Ok(prefs) => prefs.sanitised(),
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "preferencias ilegibles; se usan las de fábrica");
                Self::default()
            }
        }
    }

    /// Escribe las preferencias. Devuelve la ruta usada.
    pub fn save(&self) -> io::Result<PathBuf> {
        let path = Self::path().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "el sistema no expone un directorio de configuración",
            )
        })?;

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        std::fs::write(&path, json)?;
        Ok(path)
    }

    /// Corrige valores que dejarían la app inutilizable.
    fn sanitised(mut self) -> Self {
        let defaults = Self::default();

        if self.upstream_host.trim().is_empty() {
            self.upstream_host = defaults.upstream_host;
        } else {
            self.upstream_host = self.upstream_host.trim().to_string();
        }
        if self.upstream_port == 0 {
            self.upstream_port = defaults.upstream_port;
        }
        if self.local_port == 0 {
            self.local_port = defaults.local_port;
        }

        self
    }
}

/// Directorio de configuración del usuario.
///
/// macOS: `~/Library/Application Support/UPR Proxy`.
/// Linux: `$XDG_CONFIG_HOME/upr-proxy` o `~/.config/upr-proxy`.
/// Windows: `%APPDATA%\UPR Proxy`.
pub fn config_dir() -> Option<PathBuf> {
    platform_config_dir()
}

/// Directorio de registros, distinto del de configuración en macOS y Linux.
pub fn log_dir() -> Option<PathBuf> {
    platform_log_dir()
}

#[cfg(target_os = "macos")]
fn platform_config_dir() -> Option<PathBuf> {
    Some(home()?.join("Library/Application Support/UPR Proxy"))
}

#[cfg(target_os = "macos")]
fn platform_log_dir() -> Option<PathBuf> {
    Some(home()?.join("Library/Logs/UPR Proxy"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn platform_config_dir() -> Option<PathBuf> {
    Some(xdg_dir("XDG_CONFIG_HOME", ".config")?.join("upr-proxy"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn platform_log_dir() -> Option<PathBuf> {
    Some(xdg_dir("XDG_STATE_HOME", ".local/state")?.join("upr-proxy"))
}

#[cfg(target_os = "windows")]
fn platform_config_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("UPR Proxy"))
}

#[cfg(target_os = "windows")]
fn platform_log_dir() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("APPDATA"))?;
    Some(PathBuf::from(base).join("UPR Proxy").join("logs"))
}

#[cfg(not(any(unix, target_os = "windows")))]
fn platform_config_dir() -> Option<PathBuf> {
    None
}

#[cfg(not(any(unix, target_os = "windows")))]
fn platform_log_dir() -> Option<PathBuf> {
    None
}

#[cfg(unix)]
fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn xdg_dir(variable: &str, fallback: &str) -> Option<PathBuf> {
    match std::env::var_os(variable) {
        Some(dir) if !dir.is_empty() => Some(PathBuf::from(dir)),
        _ => Some(home()?.join(fallback)),
    }
}
