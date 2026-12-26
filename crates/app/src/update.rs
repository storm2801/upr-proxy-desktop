//! Estado y tareas del actualizador firmado en la capa de aplicación.
//!
//! La interfaz solo lee estos campos y llama a los métodos de [`AppCore`].
//! Las descargas y la instalación corren en el runtime de la app y avisan por
//! el mismo canal que el resto de tareas.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use upr_proxy_core::guidance;
use upr_proxy_update::{
    AvailableUpdate, InstallTarget, UpdateCheck, UpdateClient, UpdateError, UpdateLock, Version,
    clear_pending, read_pending,
};

use crate::Message;

/// Fase visible del diálogo de actualización.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdatePhase {
    Prompt,
    Downloading,
    Error,
    Installing,
}

impl UpdatePhase {
    pub fn key(self) -> &'static str {
        match self {
            Self::Prompt => "prompt",
            Self::Downloading => "downloading",
            Self::Error => "error",
            Self::Installing => "installing",
        }
    }
}

/// Estado de la actualización que la interfaz refleja en `UiState`.
pub struct UpdateState {
    pub modal_open: bool,
    pub phase: UpdatePhase,
    pub available: Option<AvailableUpdate>,
    pub progress: f32,
    pub downloaded: u64,
    pub total: u64,
    /// Texto de estado o error del diálogo.
    pub status: String,
    pub status_error: bool,
    pub can_retry: bool,
    /// Estado del chequeo manual en «Acerca de».
    pub about_status: String,
    pub about_error: bool,
    pub checking: bool,
    /// Aviso visible tras instalar una versión nueva a mano.
    pub install_notice: String,
    pub(crate) marker_handled: bool,
    pub(crate) manual_pending: bool,
    pub(crate) dismissed_version: Option<String>,
    pub(crate) lock: Option<UpdateLock>,
    pub(crate) cancel: Option<Arc<AtomicBool>>,
    pub(crate) downloaded_archive: Option<(AvailableUpdate, PathBuf)>,
    pub(crate) exit_requested: bool,
}

impl UpdateState {
    fn empty() -> Self {
        Self {
            modal_open: false,
            phase: UpdatePhase::Prompt,
            available: None,
            progress: 0.0,
            downloaded: 0,
            total: 0,
            status: String::new(),
            status_error: false,
            can_retry: false,
            about_status: String::new(),
            about_error: false,
            checking: false,
            install_notice: String::new(),
            marker_handled: false,
            manual_pending: false,
            dismissed_version: None,
            lock: None,
            cancel: None,
            downloaded_archive: None,
            exit_requested: false,
        }
    }

    /// Estado inicial: confirma o diagnostica una actualización pendiente.
    pub fn load() -> Self {
        let mut state = Self::empty();
        if let Some(base) = updates_dir() {
            state.apply_loaded_marker(&base);
            cleanup_old_work_dirs(&base);
        }
        state
    }

    fn apply_loaded_marker(&mut self, base: &Path) {
        let marker = base.join("update-pending.json");
        let Some(pending) = read_pending(&marker) else {
            return;
        };
        self.marker_handled = true;
        let current = env!("CARGO_PKG_VERSION").parse::<Version>().ok();
        let target = pending.to.parse::<Version>().ok();
        match (current, target) {
            (Some(current), Some(target)) if current >= target => {
                clear_pending(&marker);
                let _ = std::fs::remove_dir_all(base.join("downloads").join(&pending.tag));
                let message = format!("Actualizado correctamente a la versión {}.", pending.to);
                tracing::info!(version = %pending.to, "actualización confirmada tras reiniciar");
                self.about_status = message;
            }
            (Some(current), _) => {
                // El aviso de diagnóstico se muestra una sola vez: el marcador
                // ya cumplió su función y un reintento posterior lo reescribe.
                clear_pending(&marker);
                let message =
                    guidance::update_not_completed(&pending.to.to_string(), &current.to_string());
                tracing::warn!(
                    desde = %pending.from,
                    hacia = %pending.to,
                    actual = %current,
                    "la actualización pendiente no se aplicó"
                );
                self.modal_open = true;
                self.phase = UpdatePhase::Error;
                self.status = message.clone();
                self.status_error = true;
                self.can_retry = false;
                self.about_status = message;
                self.about_error = true;
            }
            _ => {}
        }
    }

    /// Aviso tras una instalación manual de una versión nueva.
    ///
    /// Quien viene de 1.0.7 (sin actualizador) instala a mano la primera versión
    /// con actualizador; desde ahí la app avisa e instala las siguientes. No se
    /// muestra si el arranque ya confirmó o diagnosticó una actualización
    /// automática mediante el marcador pendiente.
    pub fn note_manual_install(&mut self, previous_version: &str) {
        if self.marker_handled {
            return;
        }
        let current = env!("CARGO_PKG_VERSION");
        let previous = previous_version.trim();
        if previous == current {
            return;
        }
        let message = if previous.is_empty() {
            format!(
                "Instalación manual completada. Desde la versión {current} la app te avisará de nuevas versiones y las instalará por ti."
            )
        } else {
            format!(
                "Instalación manual completada ({previous} → {current}). Desde ahora la app te avisará de nuevas versiones y las instalará por ti."
            )
        };
        tracing::info!(
            anterior = %previous,
            actual = %current,
            "instalación manual detectada; actualizaciones automáticas activas"
        );
        self.about_status = message.clone();
        self.about_error = false;
        self.install_notice = message;
    }

    /// Oculta el aviso de instalación manual en esta sesión.
    pub fn dismiss_install_notice(&mut self) {
        self.install_notice.clear();
    }

    pub fn title(&self) -> &'static str {
        if self
            .available
            .as_ref()
            .is_some_and(|update| update.mandatory)
        {
            "Actualización importante disponible"
        } else if self.available.is_some() {
            "Actualización disponible"
        } else if self.phase == UpdatePhase::Error {
            "Actualización no completada"
        } else {
            "Actualización"
        }
    }

    pub fn primary_label(&self) -> &'static str {
        if matches!(
            self.phase,
            UpdatePhase::Downloading | UpdatePhase::Installing
        ) {
            return "";
        }
        if self.phase == UpdatePhase::Error && !self.can_retry {
            return "";
        }
        match &self.available {
            Some(update) if update.asset.is_none() => "Descargar",
            _ if self.phase == UpdatePhase::Error => "Reintentar",
            _ => "Actualizar ahora",
        }
    }

    pub fn later_label(&self) -> &'static str {
        "Más tarde"
    }

    pub fn mandatory(&self) -> bool {
        self.available
            .as_ref()
            .is_some_and(|update| update.mandatory)
    }

    pub fn release_url(&self) -> Option<String> {
        self.available
            .as_ref()
            .map(|update| update.release_url.clone())
    }

    pub(crate) fn on_check_done(&mut self, manual: bool, result: Result<UpdateCheck, UpdateError>) {
        self.checking = false;
        let treat_as_manual = manual || self.manual_pending;
        self.manual_pending = false;

        match result {
            Ok(UpdateCheck::UpToDate { latest }) => {
                tracing::info!(version = %latest, "no hay actualizaciones disponibles");
                if treat_as_manual {
                    self.about_status = format!("Tienes la última versión ({latest}).");
                    self.about_error = false;
                }
            }
            Ok(UpdateCheck::Available(update)) => {
                tracing::info!(
                    version = %update.version,
                    obligatoria = update.mandatory,
                    instalable = update.asset.is_some(),
                    "nueva versión disponible"
                );
                self.about_status = format!("Nueva versión {} disponible.", update.version);
                self.about_error = false;
                let diagnostic_open =
                    self.modal_open && self.phase == UpdatePhase::Error && self.available.is_none();
                let dismissed = self.dismissed_version.as_deref() == Some(update.version.as_str());
                if treat_as_manual || diagnostic_open || !dismissed {
                    self.show_available(update);
                }
            }
            Err(error) => {
                tracing::warn!(%error, "no se pudo comprobar si hay actualizaciones");
                if treat_as_manual {
                    self.about_status = guidance::update_check_failed();
                    self.about_error = true;
                }
            }
        }
    }

    pub(crate) fn show_available(&mut self, update: AvailableUpdate) {
        if matches!(
            self.phase,
            UpdatePhase::Downloading | UpdatePhase::Installing
        ) {
            return;
        }
        if let Some((cached, _)) = &self.downloaded_archive
            && cached.version != update.version
        {
            self.downloaded_archive = None;
        }
        self.total = update.asset.as_ref().map(|asset| asset.size).unwrap_or(0);
        self.downloaded = 0;
        if self
            .downloaded_archive
            .as_ref()
            .is_some_and(|(cached, path)| cached.version == update.version && path.is_file())
        {
            self.downloaded = self.total;
            self.progress = 1.0;
        } else {
            self.progress = 0.0;
        }
        let manual_only = update.asset.is_none();
        self.available = Some(update);
        self.phase = UpdatePhase::Prompt;
        self.modal_open = true;
        self.status = if manual_only {
            "Esta copia no se puede actualizar automáticamente. Descarga la versión nueva desde la página de la versión.".to_string()
        } else {
            String::new()
        };
        self.status_error = false;
        self.can_retry = false;
    }

    pub(crate) fn on_progress(&mut self, downloaded: u64, total: u64) {
        if self.phase != UpdatePhase::Downloading {
            return;
        }
        self.downloaded = downloaded;
        self.total = total.max(1);
        self.progress = (downloaded as f64 / self.total as f64).clamp(0.0, 1.0) as f32;
        self.status = format!(
            "Descargando… {} % ({} de {})",
            (self.progress * 100.0).round() as u32,
            format_size(downloaded),
            format_size(total)
        );
        self.status_error = false;
    }

    pub(crate) fn on_download_failed(&mut self, error: UpdateError) {
        self.cancel = None;
        self.lock = None;
        self.can_retry = false;
        self.downloaded = 0;
        self.progress = 0.0;
        match error {
            UpdateError::Cancelled => {
                self.phase = UpdatePhase::Prompt;
                self.status = "Descarga cancelada.".to_string();
                self.status_error = false;
            }
            other => {
                tracing::warn!(%other, "falló la descarga de la actualización");
                self.downloaded_archive = None;
                self.phase = UpdatePhase::Error;
                self.status = guidance::update_download_failed();
                self.status_error = true;
                self.can_retry = true;
            }
        }
    }

    pub(crate) fn dismiss(&mut self) {
        if matches!(
            self.phase,
            UpdatePhase::Downloading | UpdatePhase::Installing
        ) {
            return;
        }
        self.modal_open = false;
        self.status.clear();
        self.status_error = false;
        self.can_retry = false;
        self.progress = 0.0;
        if let Some(update) = &self.available {
            self.dismissed_version = Some(update.version.clone());
        }
        self.available = None;
        self.lock = None;
        self.cancel = None;
        self.phase = UpdatePhase::Prompt;
    }

    pub(crate) fn fail_action(&mut self, message: String, can_retry: bool) {
        self.lock = None;
        self.cancel = None;
        self.phase = UpdatePhase::Error;
        self.status = message;
        self.status_error = true;
        self.can_retry = can_retry;
    }
}

/// Restos de instalaciones fallidas con más de un día se eliminan al arrancar.
fn cleanup_old_work_dirs(base: &Path) {
    let Some(cutoff) = std::time::SystemTime::now().checked_sub(Duration::from_secs(24 * 60 * 60))
    else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !name.starts_with("work-") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() && meta.modified().is_ok_and(|modified| modified < cutoff) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Directorio de datos del actualizador dentro de la configuración de la app.
pub fn updates_dir() -> Option<PathBuf> {
    upr_proxy_core::config_dir().map(|dir| dir.join("updates"))
}

/// Bloqueo de actualización compartido entre instancias.
pub fn lock_path() -> Option<PathBuf> {
    updates_dir().map(|dir| dir.join("update.lock"))
}

async fn check_with_fallback(
    proxy: Option<SocketAddr>,
    current: &Version,
    selection: Option<upr_proxy_update::Selection>,
) -> Result<UpdateCheck, UpdateError> {
    #[cfg(debug_assertions)]
    if let Ok(base) = std::env::var("UPR_PROXY_UPDATE_TEST_BASE") {
        return UpdateClient::for_testing(&base)?
            .check(current, selection)
            .await;
    }

    let direct = UpdateClient::new(None)?;
    match direct.check(current, selection).await {
        Ok(check) => Ok(check),
        Err(first) if should_fallback(&first) => {
            if let Some(address) = proxy {
                tracing::debug!(%first, %address, "reintentando chequeo por el proxy local");
                UpdateClient::new(Some(address))?
                    .check(current, selection)
                    .await
            } else {
                Err(first)
            }
        }
        Err(error) => Err(error),
    }
}

#[allow(clippy::too_many_arguments)]
async fn download_with_fallback<P>(
    proxy: Option<SocketAddr>,
    update: &AvailableUpdate,
    dest_dir: &Path,
    cancel: &AtomicBool,
    progress: &P,
) -> Result<PathBuf, UpdateError>
where
    P: Fn(u64, u64) + Send + Sync,
{
    #[cfg(debug_assertions)]
    if let Ok(base) = std::env::var("UPR_PROXY_UPDATE_TEST_BASE") {
        return UpdateClient::for_testing(&base)?
            .download(update, dest_dir, cancel, progress)
            .await;
    }

    let direct = UpdateClient::new(None)?;
    match direct.download(update, dest_dir, cancel, progress).await {
        Ok(path) => Ok(path),
        Err(first) if should_fallback(&first) && !cancel.load(Ordering::SeqCst) => {
            if let Some(address) = proxy {
                tracing::warn!(%first, %address, "descarga directa fallida; reintentando por el proxy local");
                UpdateClient::new(Some(address))?
                    .download(update, dest_dir, cancel, progress)
                    .await
            } else {
                Err(first)
            }
        }
        Err(error) => Err(error),
    }
}

fn should_fallback(error: &UpdateError) -> bool {
    match error {
        UpdateError::Network(_) => true,
        UpdateError::Http(code) => *code == 408 || *code == 429 || *code >= 500,
        _ => false,
    }
}

/// Lanza el chequeo en segundo plano; el resultado vuelve como mensaje.
pub(crate) fn spawn_check(
    runtime: &tokio::runtime::Runtime,
    tx: Sender<Message>,
    proxy: Option<SocketAddr>,
    manual: bool,
) {
    let Ok(current) = env!("CARGO_PKG_VERSION").parse::<Version>() else {
        return;
    };
    let selection = InstallTarget::detect().selection();
    runtime.spawn(async move {
        let result = check_with_fallback(proxy, &current, selection).await;
        let _ = tx.send(Message::UpdateCheckDone { manual, result });
    });
}

/// Lanza la descarga en segundo plano.
pub(crate) fn spawn_download(
    runtime: &tokio::runtime::Runtime,
    tx: Sender<Message>,
    proxy: Option<SocketAddr>,
    update: AvailableUpdate,
    dest_dir: PathBuf,
    cancel: Arc<AtomicBool>,
) {
    let last_emit = Mutex::new(None::<Instant>);
    let sender = Mutex::new(tx.clone());
    let progress = move |downloaded: u64, total: u64| {
        let should_emit = downloaded == total || {
            let mut last = last_emit
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let now = Instant::now();
            let emit = last
                .is_none_or(|previous| now.duration_since(previous) >= Duration::from_millis(140));
            if emit {
                *last = Some(now);
            }
            emit
        };
        if should_emit && let Ok(sender) = sender.lock() {
            let _ = sender.send(Message::UpdateProgress { downloaded, total });
        }
    };

    runtime.spawn(async move {
        let result =
            download_with_fallback(proxy, &update, &dest_dir, cancel.as_ref(), &progress).await;
        match result {
            Ok(path) => {
                let _ = tx.send(Message::UpdateDownloaded {
                    update,
                    archive: path,
                });
            }
            Err(error) => {
                let _ = tx.send(Message::UpdateDownloadFailed(error));
            }
        }
    });
}

/// Lanza la aplicación de la actualización ya verificada.
pub(crate) fn spawn_apply(
    runtime: &tokio::runtime::Runtime,
    tx: Sender<Message>,
    update: AvailableUpdate,
    archive: PathBuf,
    work_dir: PathBuf,
    marker_path: PathBuf,
    target: InstallTarget,
) {
    runtime.spawn(async move {
        let result =
            upr_proxy_update::apply_update(&target, &update, &archive, &work_dir, &marker_path)
                .await;
        let _ = tx.send(Message::UpdateApplyDone(result, marker_path));
    });
}

fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use upr_proxy_update::{Arch, Asset, AssetKind, Os, PendingUpdate, write_pending};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "upr-update-state-{label}-{}-{sequence}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn sample_update(version: &str, mandatory: bool, with_asset: bool) -> AvailableUpdate {
        AvailableUpdate {
            version: version.to_string(),
            tag: format!("desktop-v{version}"),
            mandatory,
            notes: "Notas de la versión.".to_string(),
            published_at: "2026-12-24T00:00:00Z".to_string(),
            release_url: format!(
                "https://github.com/storm2801/upr-proxy-desktop/releases/tag/desktop-v{version}"
            ),
            asset: with_asset.then(|| Asset {
                os: Os::Macos,
                arch: Arch::Universal,
                kind: AssetKind::AppZip,
                name: format!("UPR-Proxy-{version}-macos.zip"),
                size: 4096,
                sha256: "0".repeat(64),
                version_code: None,
                signature_prefix: None,
            }),
        }
    }

    #[test]
    fn pending_marker_confirms_update_and_cleans_downloads() {
        let temp = TempDir::new("confirm");
        let marker = temp.0.join("update-pending.json");
        let downloads = temp.0.join("downloads").join("desktop-v1.0.7");
        std::fs::create_dir_all(&downloads).unwrap();
        std::fs::write(downloads.join("UPR-Proxy-1.0.7-macos.zip"), b"viejo").unwrap();
        write_pending(
            &marker,
            &PendingUpdate::now("0.9.0", "1.0.7", "desktop-v1.0.7"),
        )
        .unwrap();

        let mut state = UpdateState::empty();
        state.apply_loaded_marker(&temp.0);
        assert!(!state.modal_open);
        assert_eq!(state.phase, UpdatePhase::Prompt);
        assert!(state.about_status.contains("1.0.7"));
        assert!(!state.about_error);
        assert!(state.install_notice.is_empty());
        assert!(!marker.exists());
        assert!(!downloads.exists());
    }

    #[test]
    fn manual_install_notice_does_not_reopen_modal_or_override_auto_update() {
        let mut state = UpdateState::empty();
        state.note_manual_install("1.0.7");
        assert!(!state.modal_open);
        assert!(!state.about_error);
        assert!(state.about_status.contains("Instalación manual"));
        assert!(state.install_notice.contains("Instalación manual"));
        assert!(state.install_notice.contains(env!("CARGO_PKG_VERSION")));
        assert!(state.install_notice.contains("1.0.7"));
        assert!(state.install_notice.contains("avisará"));
        assert!(state.install_notice.contains("instalará"));

        state.dismiss_install_notice();
        assert!(state.install_notice.is_empty());
        assert!(!state.modal_open);

        // Una instalación desde prefs antiguas (sin versión registrada) también avisa.
        let mut legacy = UpdateState::empty();
        legacy.note_manual_install("");
        assert!(legacy.install_notice.contains("Instalación manual"));
        assert!(!legacy.modal_open);

        // Misma versión: no hay nada que avisar.
        let mut same = UpdateState::empty();
        same.note_manual_install(env!("CARGO_PKG_VERSION"));
        assert!(same.install_notice.is_empty());
        assert!(same.about_status.is_empty());

        // Si el marcador pendiente confirmó una actualización automática, manda su mensaje.
        let temp = TempDir::new("manual-after-auto");
        let marker = temp.0.join("update-pending.json");
        write_pending(
            &marker,
            &PendingUpdate::now("1.0.7", env!("CARGO_PKG_VERSION"), "desktop-vtest"),
        )
        .unwrap();
        let mut auto = UpdateState::empty();
        auto.apply_loaded_marker(&temp.0);
        auto.note_manual_install("1.0.7");
        assert!(auto.install_notice.is_empty());
        assert!(auto.about_status.contains("Actualizado correctamente"));
        assert!(!auto.modal_open);
    }

    #[test]
    fn pending_marker_failure_shows_non_blocking_diagnostic() {
        let temp = TempDir::new("failure");
        let marker = temp.0.join("update-pending.json");
        write_pending(
            &marker,
            &PendingUpdate::now("1.0.7", "9.9.9", "desktop-v9.9.9"),
        )
        .unwrap();

        let mut state = UpdateState::empty();
        state.apply_loaded_marker(&temp.0);
        assert!(state.modal_open);
        assert_eq!(state.phase, UpdatePhase::Error);
        assert!(!state.can_retry);
        assert!(state.status_error);
        assert!(state.status.contains("9.9.9"));
        assert!(state.status.contains("no se completó"));
        assert_eq!(state.title(), "Actualización no completada");
        assert_eq!(state.primary_label(), "");
        assert_eq!(state.later_label(), "Más tarde");
        assert!(!marker.exists());

        state.dismiss();
        assert!(!state.modal_open);
        assert!(!state.status_error);
        assert_eq!(state.phase, UpdatePhase::Prompt);
        // Un segundo arranque sin marcador no repite el aviso.
        let mut next = UpdateState::empty();
        next.apply_loaded_marker(&temp.0);
        assert!(!next.modal_open);
    }

    #[test]
    fn notice_is_non_blocking_even_when_mandatory() {
        let mut state = UpdateState::empty();
        state.on_check_done(
            false,
            Ok(UpdateCheck::Available(sample_update("9.9.9", true, true))),
        );
        assert!(state.modal_open);
        assert_eq!(state.phase, UpdatePhase::Prompt);
        assert!(state.mandatory());
        assert_eq!(state.title(), "Actualización importante disponible");
        assert_eq!(state.primary_label(), "Actualizar ahora");
        assert_eq!(state.later_label(), "Más tarde");
        assert_eq!(state.total, 4096);
        assert_eq!(state.progress, 0.0);

        state.dismiss();
        assert!(!state.modal_open);
        assert_eq!(state.dismissed_version.as_deref(), Some("9.9.9"));

        // Un chequeo automático no vuelve a molestar con la misma versión.
        state.on_check_done(
            false,
            Ok(UpdateCheck::Available(sample_update("9.9.9", true, true))),
        );
        assert!(!state.modal_open);

        // La búsqueda manual sí vuelve a mostrarla.
        state.on_check_done(
            true,
            Ok(UpdateCheck::Available(sample_update("9.9.9", true, true))),
        );
        assert!(state.modal_open);

        state.dismiss();
        state.on_check_done(
            false,
            Ok(UpdateCheck::Available(sample_update("9.10.0", false, true))),
        );
        assert!(state.modal_open);
        assert!(!state.mandatory());
        assert_eq!(state.title(), "Actualización disponible");
    }

    #[test]
    fn manual_only_update_offers_release_page() {
        let mut state = UpdateState::empty();
        state.on_check_done(
            false,
            Ok(UpdateCheck::Available(sample_update("9.9.9", false, false))),
        );
        assert!(state.modal_open);
        assert_eq!(state.primary_label(), "Descargar");
        assert!(state.status.contains("página de la versión"));
        assert_eq!(
            state.release_url().as_deref(),
            Some("https://github.com/storm2801/upr-proxy-desktop/releases/tag/desktop-v9.9.9")
        );
    }

    #[test]
    fn progress_cancel_and_failure_transitions() {
        let mut state = UpdateState::empty();
        state.on_check_done(
            false,
            Ok(UpdateCheck::Available(sample_update("9.9.9", false, true))),
        );
        state.phase = UpdatePhase::Downloading;
        state.on_progress(512, 1024);
        assert_eq!(state.phase, UpdatePhase::Downloading);
        assert!((state.progress - 0.5).abs() < 0.001);
        assert!(state.status.contains("50 %"));
        assert_eq!(state.primary_label(), "");

        state.on_download_failed(UpdateError::Cancelled);
        assert_eq!(state.phase, UpdatePhase::Prompt);
        assert!(!state.can_retry);
        assert!(!state.status_error);
        assert_eq!(state.status, "Descarga cancelada.");
        assert_eq!(state.progress, 0.0);

        state.phase = UpdatePhase::Downloading;
        state.on_download_failed(UpdateError::ChecksumMismatch);
        assert_eq!(state.phase, UpdatePhase::Error);
        assert!(state.can_retry);
        assert!(state.status_error);
        assert!(!state.status.contains("SHA-256"));
        assert!(state.status.contains("1. "));
        assert_eq!(state.primary_label(), "Reintentar");

        state.fail_action("sin permisos".to_string(), false);
        assert_eq!(state.phase, UpdatePhase::Error);
        assert_eq!(state.primary_label(), "");
        assert_eq!(state.status, "sin permisos");
    }

    #[test]
    fn manual_check_reports_results_and_errors() {
        let mut state = UpdateState::empty();
        state.checking = true;
        state.on_check_done(
            true,
            Ok(UpdateCheck::UpToDate {
                latest: "1.0.7".to_string(),
            }),
        );
        assert!(!state.checking);
        assert!(!state.about_error);
        assert!(state.about_status.contains("última versión"));

        state.checking = true;
        state.on_check_done(true, Err(UpdateError::Http(503)));
        assert!(!state.checking);
        assert!(state.about_error);
        assert!(!state.about_status.contains("HTTP 503"));
        assert!(state.about_status.contains("1. "));

        let mut automatic = UpdateState::empty();
        automatic.checking = true;
        automatic.on_check_done(false, Err(UpdateError::Network("sin red".to_string())));
        assert!(!automatic.checking);
        assert!(!automatic.modal_open);
        assert!(!automatic.about_error);
        assert!(automatic.about_status.is_empty());
    }

    #[test]
    fn show_available_does_not_interrupt_download_or_install() {
        let mut state = UpdateState::empty();
        state.on_check_done(
            false,
            Ok(UpdateCheck::Available(sample_update("9.9.9", false, true))),
        );
        state.phase = UpdatePhase::Downloading;
        state.status = "Descargando…".to_string();
        state.show_available(sample_update("9.10.0", false, true));
        assert_eq!(state.phase, UpdatePhase::Downloading);
        assert_eq!(state.available.as_ref().unwrap().version, "9.9.9");
        assert_eq!(state.status, "Descargando…");

        state.phase = UpdatePhase::Installing;
        state.show_available(sample_update("9.11.0", false, true));
        assert_eq!(state.phase, UpdatePhase::Installing);
        assert_eq!(state.available.as_ref().unwrap().version, "9.9.9");
    }

    #[test]
    fn cached_archive_is_reused_and_invalidated_by_version() {
        let temp = TempDir::new("cache");
        let archive = temp.0.join("UPR-Proxy-9.9.9-macos.zip");
        std::fs::write(&archive, b"zip").unwrap();
        let update = sample_update("9.9.9", false, true);

        let mut state = UpdateState::empty();
        state.downloaded_archive = Some((update.clone(), archive));
        state.show_available(update);
        assert_eq!(state.downloaded, 4096);
        assert_eq!(state.progress, 1.0);

        state.show_available(sample_update("9.10.0", false, true));
        assert!(state.downloaded_archive.is_none());
        assert_eq!(state.downloaded, 0);
        assert_eq!(state.progress, 0.0);
    }
}
