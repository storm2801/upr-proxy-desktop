//! Detección del tipo de instalación y aplicación del artefacto verificado.
//!
//! Cada plataforma tiene su propio aplicador:
//! - macOS: extrae el `.app`, valida firma/identificador/versión y lanza un
//!   ayudante que espera el cierre de la app, intercambia el bundle y relanza.
//! - Windows: un ayudante `.cmd` oculto espera el cierre, ejecuta el
//!   instalador Inno Setup en silencio y relanza la app.
//! - Linux: `.tar.gz` reemplaza los binarios de forma atómica en el prefijo
//!   del usuario; `.deb` se instala con `pkexec apt-get`.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::manifest::{Arch, AssetKind, AvailableUpdate, Os, Selection};
use crate::{InstallResult, UpdateError};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

/// Cómo está instalada la app y, por tanto, cómo se actualiza.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallMethod {
    /// Bundle `.app` de macOS.
    MacApp,
    /// Instalador Inno Setup registrado en Windows.
    WindowsSetup,
    /// Paquete `.deb` del sistema en Linux.
    LinuxDeb,
    /// Instalación de usuario de Linux (`PREFIX/bin/upr-proxy-desktop`).
    LinuxTar,
    /// Portable o no gestionada: solo se muestra el aviso y el enlace.
    Manual,
}

/// Datos de la instalación actual.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallTarget {
    pub os: Os,
    pub arch: Arch,
    pub method: InstallMethod,
    pub exe: PathBuf,
    /// Bundle `.app` en macOS.
    pub bundle: Option<PathBuf>,
    /// Prefijo de usuario en Linux (`PREFIX`).
    pub prefix: Option<PathBuf>,
}

impl InstallTarget {
    /// Detecta la instalación a partir del ejecutable actual.
    pub fn detect() -> Self {
        detect_current()
    }

    /// Selección de artefacto que necesita esta instalación.
    pub fn selection(&self) -> Option<Selection> {
        let kind = match self.method {
            InstallMethod::MacApp => AssetKind::AppZip,
            InstallMethod::WindowsSetup => AssetKind::SetupExe,
            InstallMethod::LinuxDeb => AssetKind::Deb,
            InstallMethod::LinuxTar => AssetKind::TarGz,
            InstallMethod::Manual => return None,
        };
        Some(Selection {
            os: self.os,
            arch: self.arch,
            kind,
        })
    }

    pub fn is_auto(&self) -> bool {
        self.selection().is_some()
    }
}

#[cfg(target_os = "macos")]
fn detect_current() -> InstallTarget {
    macos::detect()
}

#[cfg(target_os = "windows")]
fn detect_current() -> InstallTarget {
    windows::detect()
}

#[cfg(target_os = "linux")]
fn detect_current() -> InstallTarget {
    linux::detect()
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn detect_current() -> InstallTarget {
    InstallTarget {
        os: Os::Linux,
        arch: Arch::X86_64,
        method: InstallMethod::Manual,
        exe: std::env::current_exe().unwrap_or_default(),
        bundle: None,
        prefix: None,
    }
}

/// Aplica una actualización ya descargada y verificada.
///
/// `archive` debe ser el archivo descargado por [`crate::UpdateClient::download`].
/// Antes de tocar nada se vuelve a comprobar el SHA-256 del archivo.
pub async fn apply_update(
    target: &InstallTarget,
    update: &AvailableUpdate,
    archive: &Path,
    work_dir: &Path,
    marker_path: &Path,
) -> Result<InstallResult, UpdateError> {
    let Some(asset) = &update.asset else {
        return Err(UpdateError::Unsupported);
    };
    if !target.is_auto() {
        return Err(UpdateError::Unsupported);
    }
    if archive.file_name().and_then(|name| name.to_str()) != Some(asset.name.as_str()) {
        return Err(UpdateError::Install(
            "el archivo descargado no corresponde al artefacto del manifiesto".to_string(),
        ));
    }
    verify_file(archive, asset.size, &asset.sha256)?;
    std::fs::create_dir_all(work_dir)?;
    crate::state::write_pending(
        marker_path,
        &crate::state::PendingUpdate::now(env!("CARGO_PKG_VERSION"), &update.version, &update.tag),
    )?;

    match target.method {
        #[cfg(target_os = "macos")]
        InstallMethod::MacApp => macos::apply(target, update, archive, work_dir).await,
        #[cfg(target_os = "windows")]
        InstallMethod::WindowsSetup => windows::apply(target, update, archive, work_dir).await,
        #[cfg(target_os = "linux")]
        InstallMethod::LinuxDeb | InstallMethod::LinuxTar => {
            linux::apply(target, update, archive, work_dir).await
        }
        _ => Err(UpdateError::Unsupported),
    }
}

fn verify_file(path: &Path, expected_size: u64, expected_sha: &str) -> Result<(), UpdateError> {
    use std::io::Read as _;
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() || meta.len() != expected_size {
        return Err(UpdateError::ChecksumMismatch);
    }
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 32 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let actual = crate::manifest::hex(&hasher.finalize());
    if actual != expected_sha {
        return Err(UpdateError::ChecksumMismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_file_rejects_wrong_size_or_hash() {
        let dir = std::env::temp_dir().join(format!("upr-verify-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("archivo.bin");
        std::fs::write(&path, b"contenido").unwrap();
        let good = crate::manifest::sha256_hex(b"contenido");
        verify_file(&path, 9, &good).unwrap();
        assert_eq!(
            verify_file(&path, 8, &good).unwrap_err(),
            UpdateError::ChecksumMismatch
        );
        assert_eq!(
            verify_file(&path, 9, &"0".repeat(64)).unwrap_err(),
            UpdateError::ChecksumMismatch
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
