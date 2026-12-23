//! Actualizador firmado de UPR Proxy Desktop.
//!
//! El cliente consulta un manifiesto publicado en GitHub Releases, comprueba
//! su firma Ed25519 con la clave pública embebida en el binario, descarga el
//! artefacto correspondiente, verifica su SHA-256 y lo aplica según el tipo de
//! instalación. Nada se ejecuta ni se instala si la firma o el hash fallan.
//!
//! El formato del manifiesto está documentado en `docs/ACTUALIZACIONES.md`.

pub mod archive;
pub mod client;
pub mod install;
pub mod keys;
pub mod manifest;
pub mod state;
pub mod version;

use std::path::PathBuf;

pub use client::{UpdateCheck, UpdateClient};
pub use install::{InstallMethod, InstallTarget, apply_update};
pub use manifest::{
    Arch, Asset, AssetKind, AvailableUpdate, Manifest, Os, Selection, verify_manifest,
};
pub use state::{PendingUpdate, UpdateLock, clear_pending, read_pending, write_pending};
pub use version::Version;

/// Errores del actualizador. Los mensajes evitan rutas de credenciales y
/// cualquier dato sensible: solo describen el fallo.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UpdateError {
    #[error("no se pudo contactar con el servidor de actualizaciones: {0}")]
    Network(String),
    #[error("el servidor de actualizaciones respondió HTTP {0}")]
    Http(u16),
    #[error("manifiesto de actualización inválido: {0}")]
    InvalidManifest(&'static str),
    #[error("la firma del manifiesto no es válida")]
    InvalidSignature,
    #[error("clave de firma desconocida: {0}")]
    UnknownKey(String),
    #[error("el archivo descargado no coincide con el SHA-256 del manifiesto")]
    ChecksumMismatch,
    #[error("descarga cancelada")]
    Cancelled,
    #[error("la descarga superó el tamaño permitido")]
    TooLarge,
    #[error("error de archivo: {0}")]
    Io(String),
    #[error("no se pudo instalar la actualización: {0}")]
    Install(String),
    #[error("esta instalación no admite actualización automática")]
    Unsupported,
}

impl From<std::io::Error> for UpdateError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

/// Resultado de aplicar una actualización.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallResult {
    /// Hay que reiniciar la app usando esta ruta.
    Relaunch(PathBuf),
    /// La app debe cerrarse; un ayudante externo instalará y relanzará.
    ExitForHelper,
}
