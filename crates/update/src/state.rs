//! Estado persistente mínimo del actualizador.
//!
//! `update-pending.json` se escribe antes de instalar y la versión nueva lo
//! confirma al arrancar. Si la versión instalada no cambió, la app muestra el
//! fallo en lugar de fingir que la actualización se completó.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::UpdateError;

const LOCK_STALE_AFTER: Duration = Duration::from_secs(30 * 60);

/// Bloqueo de archivo para que dos instancias no actualicen a la vez.
///
/// Se crea con `create_new`; si ya existe y es reciente, se rechaza la
/// operación. Un bloqueo de más de 30 minutos se considera abandonado.
#[derive(Debug)]
pub struct UpdateLock {
    path: PathBuf,
    active: bool,
}

impl UpdateLock {
    pub fn acquire(path: &Path) -> Result<Self, UpdateError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        match create_lock(path) {
            Ok(()) => Ok(Self {
                path: path.to_path_buf(),
                active: true,
            }),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                let stale = std::fs::metadata(path)
                    .ok()
                    .and_then(|meta| meta.modified().ok())
                    .and_then(|modified| modified.elapsed().ok())
                    .is_some_and(|age| age > LOCK_STALE_AFTER);
                if stale {
                    let _ = std::fs::remove_file(path);
                    if create_lock(path).is_ok() {
                        return Ok(Self {
                            path: path.to_path_buf(),
                            active: true,
                        });
                    }
                }
                Err(UpdateError::Install(
                    "ya hay otra actualización en curso en otra ventana".to_string(),
                ))
            }
            Err(error) => Err(UpdateError::from(error)),
        }
    }
}

fn create_lock(path: &Path) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    let _ = write!(file, "{}", std::process::id());
    Ok(())
}

impl Drop for UpdateLock {
    fn drop(&mut self) {
        if self.active {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingUpdate {
    pub from: String,
    pub to: String,
    pub tag: String,
    pub started_at: u64,
}

impl PendingUpdate {
    pub fn now(from: impl Into<String>, to: impl Into<String>, tag: impl Into<String>) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
            tag: tag.into(),
            started_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_secs())
                .unwrap_or(0),
        }
    }

    fn valid(&self) -> bool {
        !self.from.is_empty()
            && !self.to.is_empty()
            && self.from.len() <= 64
            && self.to.len() <= 64
            && self.from.parse::<crate::Version>().is_ok()
            && self.to.parse::<crate::Version>().is_ok()
    }
}

/// Escribe el marcador de forma atómica (archivo temporal + renombrado).
pub fn write_pending(path: &Path, pending: &PendingUpdate) -> Result<(), UpdateError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("json.tmp-{}", std::process::id()));
    let data =
        serde_json::to_vec_pretty(pending).map_err(|error| UpdateError::Io(error.to_string()))?;
    std::fs::write(&tmp, data)?;
    replace_file(&tmp, path)
}

fn replace_file(from: &Path, to: &Path) -> Result<(), UpdateError> {
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(error) if to.exists() => {
            std::fs::remove_file(to)?;
            std::fs::rename(from, to)?;
            let _ = error;
            Ok(())
        }
        Err(error) => Err(UpdateError::from(error)),
    }
}

/// Lee el marcador. Un archivo corrupto o inexistente se ignora.
pub fn read_pending(path: &Path) -> Option<PendingUpdate> {
    let raw = std::fs::read(path).ok()?;
    let pending: PendingUpdate = serde_json::from_slice(&raw).ok()?;
    pending.valid().then_some(pending)
}

pub fn clear_pending(path: &Path) {
    let _ = std::fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_cleanup() {
        let dir = std::env::temp_dir().join(format!("upr-pending-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("update-pending.json");
        assert_eq!(read_pending(&path), None);
        let pending = PendingUpdate::now("1.0.7", "1.1.0", "desktop-v1.1.0");
        write_pending(&path, &pending).unwrap();
        assert_eq!(read_pending(&path), Some(pending));
        clear_pending(&path);
        assert_eq!(read_pending(&path), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lock_rejects_second_instance_and_releases_on_drop() {
        let dir = std::env::temp_dir().join(format!("upr-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("update.lock");
        let first = UpdateLock::acquire(&path).unwrap();
        assert!(path.exists());
        let error = UpdateLock::acquire(&path).unwrap_err();
        assert!(matches!(error, UpdateError::Install(_)));
        drop(first);
        assert!(!path.exists());
        let second = UpdateLock::acquire(&path).unwrap();
        drop(second);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ignores_corrupt_or_invalid_markers() {
        let dir = std::env::temp_dir().join(format!("upr-pending-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("update-pending.json");
        std::fs::write(&path, b"{no es json").unwrap();
        assert_eq!(read_pending(&path), None);
        let invalid = PendingUpdate {
            from: "1.0.7".to_string(),
            to: "no-es-version".to_string(),
            tag: "desktop-v1.1.0".to_string(),
            started_at: 0,
        };
        std::fs::write(&path, serde_json::to_vec(&invalid).unwrap()).unwrap();
        assert_eq!(read_pending(&path), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
