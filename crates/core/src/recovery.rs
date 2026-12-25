//! Diario de recuperación para no dejar el equipo sin red.
//!
//! Antes de cambiar el proxy del sistema o activar la captura transparente, la
//! app anota en `recovery.json` qué había antes. Si muere de golpe (por
//! ejemplo con `kill -9`), la siguiente ejecución restaura el proxy original y
//! limpia las reglas de captura huérfanas.
//!
//! El diario solo guarda ajustes de red no secretos. Se escribe de forma
//! atómica para que un corte a mitad de escritura no lo corrompa.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::sysproxy::SystemProxySnapshot;

/// Nombre del diario dentro del directorio de configuración.
pub const JOURNAL_FILE: &str = "recovery.json";
/// Archivo de bloqueo que impide que dos instancias se pisen.
pub const LOCK_FILE: &str = "app.lock";
/// Versión del formato del diario.
pub const JOURNAL_VERSION: u32 = 1;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Estado pendiente de restaurar tras un cierre inesperado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RecoveryJournal {
    pub version: u32,
    pub pid: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_proxy: Option<SystemProxySnapshot>,
    #[serde(skip_serializing_if = "is_false")]
    pub transparent_capture: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl RecoveryJournal {
    /// Diario vacío con la versión y el PID actuales.
    pub fn new() -> Self {
        Self {
            version: JOURNAL_VERSION,
            pid: std::process::id(),
            system_proxy: None,
            transparent_capture: false,
        }
    }

    /// No hay nada pendiente que restaurar.
    pub fn is_empty(&self) -> bool {
        self.system_proxy.is_none() && !self.transparent_capture
    }
}

/// Ruta del diario en el directorio de configuración del usuario.
pub fn journal_path() -> Option<PathBuf> {
    crate::prefs::config_dir().map(|dir| dir.join(JOURNAL_FILE))
}

/// Ruta del bloqueo de instancia.
pub fn lock_path() -> Option<PathBuf> {
    crate::prefs::config_dir().map(|dir| dir.join(LOCK_FILE))
}

/// Carga el diario si existe. Un archivo ausente no es un error.
pub fn load_from(path: &Path) -> io::Result<Option<RecoveryJournal>> {
    let raw = match fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let journal: RecoveryJournal = serde_json::from_str(&raw)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    if journal.version != JOURNAL_VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "versión de diario no soportada: {} (se esperaba {JOURNAL_VERSION})",
                journal.version
            ),
        ));
    }
    Ok(Some(journal))
}

/// Guarda el diario de forma atómica: archivo temporal, `fsync` y renombrado.
///
/// En Unix el archivo queda con permisos `0600`. Si la escritura falla, el
/// diario anterior no se toca.
pub fn save_to(path: &Path, journal: &RecoveryJournal) -> io::Result<()> {
    let Some(parent) = path.parent() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "el diario no tiene directorio",
        ));
    };
    fs::create_dir_all(parent)?;

    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(JOURNAL_FILE);
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        counter
    ));

    let mut json = serde_json::to_string_pretty(journal)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    json.push('\n');

    let result = (|| -> io::Result<()> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp)?;
        file.write_all(json.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)?;
        #[cfg(unix)]
        {
            // Asegura que el renombrado también llegue al disco.
            if let Ok(directory) = File::open(parent) {
                let _ = directory.sync_all();
            }
        }
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Escribe el diario o lo borra si ya no queda nada pendiente.
pub fn persist(path: &Path, journal: &mut RecoveryJournal) -> io::Result<()> {
    if journal.is_empty() {
        return clear_at(path);
    }
    journal.version = JOURNAL_VERSION;
    journal.pid = std::process::id();
    save_to(path, journal)
}

/// Borra el diario. No falla si ya no existe.
pub fn clear_at(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Aparta un diario ilegible para no perder evidencia ni bloquear el arranque.
pub fn quarantine(path: &Path) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(JOURNAL_FILE);
    let backup = path.with_file_name(format!("{name}.bad"));
    let _ = fs::remove_file(&backup);
    fs::rename(path, &backup)?;
    Ok(backup)
}

/// Toma el bloqueo exclusivo de instancia. Devuelve `Ok(None)` si otra
/// instancia ya lo tiene.
pub fn acquire_instance_lock() -> io::Result<Option<File>> {
    let Some(path) = lock_path() else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "el sistema no expone un directorio de configuración",
        ));
    };
    acquire_instance_lock_at(&path)
}

/// Igual que [`acquire_instance_lock`] pero con una ruta explícita.
pub fn acquire_instance_lock_at(path: &Path) -> io::Result<Option<File>> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

/// Olvida la instantánea del proxy del sistema tras restaurarla.
pub fn forget_system_proxy() {
    let Some(path) = journal_path() else {
        return;
    };
    let Ok(Some(mut journal)) = load_from(&path) else {
        return;
    };
    journal.system_proxy = None;
    let _ = persist(&path, &mut journal);
}

/// Olvida la marca de captura transparente tras limpiarla.
pub fn forget_transparent_capture() {
    let Some(path) = journal_path() else {
        return;
    };
    let Ok(Some(mut journal)) = load_from(&path) else {
        return;
    };
    journal.transparent_capture = false;
    let _ = persist(&path, &mut journal);
}

/// Acciones reales que necesita la recuperación.
pub trait RecoveryBackend {
    fn restore_system_proxy(&self, snapshot: &SystemProxySnapshot) -> Result<(), String>;
    fn cleanup_transparent_capture(&self) -> Result<(), String>;
}

struct SystemBackend;

impl RecoveryBackend for SystemBackend {
    fn restore_system_proxy(&self, snapshot: &SystemProxySnapshot) -> Result<(), String> {
        crate::sysproxy::restore(snapshot).map_err(|error| error.to_string())
    }

    fn cleanup_transparent_capture(&self) -> Result<(), String> {
        crate::transparent::cleanup_orphans()
    }
}

/// Resultado de intentar recuperar un cierre inesperado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RecoveryReport {
    pub pending: bool,
    pub corrupt: bool,
    pub had_proxy: bool,
    pub proxy_restored: bool,
    pub proxy_failed: bool,
    pub had_capture: bool,
    pub capture_cleaned: bool,
    pub capture_failed: bool,
    pub journal_cleanup_failed: bool,
}

impl RecoveryReport {
    /// Todo lo pendiente se recuperó y el diario quedó limpio.
    pub fn fully_recovered(&self) -> bool {
        self.pending
            && !self.corrupt
            && !self.proxy_failed
            && !self.capture_failed
            && !self.journal_cleanup_failed
    }

    /// Quedó algo pendiente o el diario no se pudo leer.
    pub fn has_failures(&self) -> bool {
        self.corrupt || self.proxy_failed || self.capture_failed || self.journal_cleanup_failed
    }
}

/// Recupera el diario de la ruta indicada usando `backend`.
pub fn recover_at(path: &Path, backend: &dyn RecoveryBackend) -> RecoveryReport {
    let mut journal = match load_from(path) {
        Ok(None) => return RecoveryReport::default(),
        Ok(Some(journal)) => journal,
        Err(error) => {
            tracing::warn!(
                %error,
                ruta = %path.display(),
                "diario de recuperación ilegible; se aparta"
            );
            if let Err(error) = quarantine(path) {
                tracing::warn!(%error, "no se pudo apartar el diario ilegible");
            }
            return RecoveryReport {
                corrupt: true,
                ..RecoveryReport::default()
            };
        }
    };

    if journal.is_empty() {
        let _ = clear_at(path);
        return RecoveryReport::default();
    }

    let mut report = RecoveryReport {
        pending: true,
        had_proxy: journal.system_proxy.is_some(),
        had_capture: journal.transparent_capture,
        ..RecoveryReport::default()
    };

    if journal.transparent_capture {
        match backend.cleanup_transparent_capture() {
            Ok(()) => {
                journal.transparent_capture = false;
                report.capture_cleaned = true;
                tracing::info!("captura transparente huérfana limpiada");
            }
            Err(error) => {
                report.capture_failed = true;
                tracing::warn!(%error, "no se pudo limpiar la captura transparente huérfana");
            }
        }
    }

    if let Some(snapshot) = journal.system_proxy.take() {
        match backend.restore_system_proxy(&snapshot) {
            Ok(()) => {
                report.proxy_restored = true;
                tracing::info!("proxy del sistema restaurado tras cierre inesperado");
            }
            Err(error) => {
                report.proxy_failed = true;
                journal.system_proxy = Some(snapshot);
                tracing::warn!(%error, "no se pudo restaurar el proxy del sistema");
            }
        }
    }

    if journal.is_empty() {
        if let Err(error) = clear_at(path) {
            report.journal_cleanup_failed = true;
            tracing::warn!(%error, "no se pudo borrar el diario de recuperación");
        }
    } else if let Err(error) = persist(path, &mut journal) {
        report.journal_cleanup_failed = true;
        tracing::warn!(%error, "no se pudo actualizar el diario de recuperación");
    }

    report
}

/// Recupera el diario del usuario con las herramientas reales del sistema.
pub fn recover_pending() -> RecoveryReport {
    let Some(path) = journal_path() else {
        return RecoveryReport::default();
    };
    recover_at(&path, &SystemBackend)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicU64;

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(name: &str) -> Self {
            let unique = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "upr-proxy-recovery-{name}-{}-{unique}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self { path }
        }

        fn join(&self, name: &str) -> PathBuf {
            self.path.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    struct FakeBackend {
        calls: Mutex<Vec<&'static str>>,
        proxy_result: Result<(), String>,
        capture_result: Result<(), String>,
    }

    impl FakeBackend {
        fn ok() -> Self {
            Self {
                calls: Mutex::new(Vec::new()),
                proxy_result: Ok(()),
                capture_result: Ok(()),
            }
        }

        fn calls(&self) -> Vec<&'static str> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl RecoveryBackend for FakeBackend {
        fn restore_system_proxy(&self, _snapshot: &SystemProxySnapshot) -> Result<(), String> {
            self.calls.lock().unwrap().push("proxy");
            self.proxy_result.clone()
        }

        fn cleanup_transparent_capture(&self) -> Result<(), String> {
            self.calls.lock().unwrap().push("capture");
            self.capture_result.clone()
        }
    }

    fn sample_snapshot() -> SystemProxySnapshot {
        SystemProxySnapshot::Windows {
            proxy_enable: Some(0),
            proxy_server: Some("http://10.2.1.80:8080".to_string()),
            proxy_override: None,
        }
    }

    fn sample_journal() -> RecoveryJournal {
        RecoveryJournal {
            version: JOURNAL_VERSION,
            pid: 1234,
            system_proxy: Some(sample_snapshot()),
            transparent_capture: true,
        }
    }

    #[test]
    fn journal_roundtrips_and_has_private_permissions() {
        let dir = TempDir::new("roundtrip");
        let path = dir.join(JOURNAL_FILE);
        let journal = sample_journal();
        save_to(&path, &journal).unwrap();

        let loaded = load_from(&path).unwrap().unwrap();
        assert_eq!(loaded, journal);

        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("password"));
        assert!(!raw.contains("username"));
        assert!(!raw.contains("secret"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        clear_at(&path).unwrap();
        assert!(load_from(&path).unwrap().is_none());
        clear_at(&path).unwrap();
    }

    #[test]
    fn persist_removes_empty_journal_and_version_checks() {
        let dir = TempDir::new("persist");
        let path = dir.join(JOURNAL_FILE);
        let mut journal = sample_journal();
        persist(&path, &mut journal).unwrap();
        assert!(path.exists());

        journal.system_proxy = None;
        journal.transparent_capture = false;
        persist(&path, &mut journal).unwrap();
        assert!(!path.exists());

        fs::write(&path, r#"{"version": 99}"#).unwrap();
        let error = load_from(&path).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn recovery_cleans_capture_and_restores_proxy() {
        let dir = TempDir::new("recover-ok");
        let path = dir.join(JOURNAL_FILE);
        save_to(&path, &sample_journal()).unwrap();
        let backend = FakeBackend::ok();

        let report = recover_at(&path, &backend);

        assert!(report.pending);
        assert!(report.fully_recovered());
        assert!(report.capture_cleaned);
        assert!(report.proxy_restored);
        assert_eq!(backend.calls(), vec!["capture", "proxy"]);
        assert!(!path.exists());
    }

    #[test]
    fn failed_proxy_restore_keeps_journal_for_next_start() {
        let dir = TempDir::new("recover-retry");
        let path = dir.join(JOURNAL_FILE);
        save_to(&path, &sample_journal()).unwrap();
        let failing = FakeBackend {
            proxy_result: Err("sin permiso".to_string()),
            ..FakeBackend::ok()
        };

        let first = recover_at(&path, &failing);
        assert!(first.pending);
        assert!(first.capture_cleaned);
        assert!(first.proxy_failed);
        assert!(!first.fully_recovered());

        let remaining = load_from(&path).unwrap().unwrap();
        assert!(remaining.system_proxy.is_some());
        assert!(!remaining.transparent_capture);

        let retry = FakeBackend::ok();
        let second = recover_at(&path, &retry);
        assert!(second.fully_recovered());
        assert!(!second.had_capture);
        assert!(second.proxy_restored);
        assert_eq!(retry.calls(), vec!["proxy"]);
        assert!(!path.exists());
    }

    #[test]
    fn failed_capture_cleanup_keeps_flag_but_restores_proxy() {
        let dir = TempDir::new("recover-capture");
        let path = dir.join(JOURNAL_FILE);
        save_to(&path, &sample_journal()).unwrap();
        let failing = FakeBackend {
            capture_result: Err("permisos cancelados".to_string()),
            ..FakeBackend::ok()
        };

        let report = recover_at(&path, &failing);
        assert!(report.capture_failed);
        assert!(report.proxy_restored);
        assert!(!report.fully_recovered());

        let remaining = load_from(&path).unwrap().unwrap();
        assert!(remaining.system_proxy.is_none());
        assert!(remaining.transparent_capture);
    }

    #[test]
    fn corrupt_journal_is_quarantined() {
        let dir = TempDir::new("corrupt");
        let path = dir.join(JOURNAL_FILE);
        fs::write(&path, "{esto no es json").unwrap();

        let report = recover_at(&path, &FakeBackend::ok());

        assert!(report.corrupt);
        assert!(!path.exists());
        assert!(dir.join("recovery.json.bad").exists());
    }

    #[test]
    fn instance_lock_is_exclusive() {
        let dir = TempDir::new("lock");
        let path = dir.join(LOCK_FILE);
        let first = acquire_instance_lock_at(&path).unwrap();
        assert!(first.is_some());
        let second = acquire_instance_lock_at(&path).unwrap();
        assert!(second.is_none());
        drop(first);
        let third = acquire_instance_lock_at(&path).unwrap();
        assert!(third.is_some());
    }
}
