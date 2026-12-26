//! Lógica de aplicación de UPR Proxy Desktop.
//!
//! Mantiene el estado de conexión, las preferencias y las tareas en segundo
//! plano sin depender de ninguna interfaz. La UI solo lee el estado y llama a
//! los comandos públicos; los resultados asíncronos llegan con [`AppCore::poll`].

use std::fs::File;
use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime};

use upr_proxy_core::recovery::{self, RecoveryJournal, RecoveryReport};
use upr_proxy_core::{
    Config, Credentials, DEFAULT_LISTEN_PORT, PortalOutcome, Prefs, ProbeResult, ProbeStatus,
    ProxyServer, ProxyStats, RunningServer, ServerError, SystemProxySnapshot, autostart, creds,
    guidance, network, portal, probe, sysproxy, transparent,
};
use upr_proxy_update::{
    AvailableUpdate, InstallResult, InstallTarget, UpdateCheck, UpdateError, UpdateLock,
};

pub mod diagnostics;
mod supervisor;
mod update;
pub use update::{UpdatePhase, UpdateState};

use supervisor::TICK_INTERVAL;

/// Restaura el proxy del sistema desde el diario de recuperación.
///
/// Se usa en el enganche de pánico: si la app muere de golpe, el equipo no
/// puede quedarse apuntando a un proxy que ya no existe.
pub fn restore_system_proxy() {
    let Some(path) = recovery::journal_path() else {
        return;
    };
    let Ok(Some(mut journal)) = recovery::load_from(&path) else {
        return;
    };
    let Some(snapshot) = journal.system_proxy.take() else {
        return;
    };
    match sysproxy::restore(&snapshot) {
        Ok(()) => {
            if let Err(error) = recovery::persist(&path, &mut journal) {
                tracing::warn!(
                    %error,
                    "no se pudo actualizar el diario tras restaurar el proxy del sistema"
                );
            }
        }
        Err(error) => {
            tracing::warn!(%error, "no se pudo restaurar el proxy del sistema");
        }
    }
}

/// Limpia las reglas de captura transparente pendientes del diario.
///
/// Se usa en el enganche de pánico de la interfaz.
pub fn cleanup_transparent_tls() {
    let Some(path) = recovery::journal_path() else {
        return;
    };
    let Ok(Some(mut journal)) = recovery::load_from(&path) else {
        return;
    };
    if !journal.transparent_capture {
        return;
    }
    match transparent::cleanup_orphans() {
        Ok(()) => {
            journal.transparent_capture = false;
            if let Err(error) = recovery::persist(&path, &mut journal) {
                tracing::warn!(
                    %error,
                    "no se pudo actualizar el diario tras limpiar la captura transparente"
                );
            }
        }
        Err(error) => {
            tracing::warn!(%error, "no se pudieron limpiar las reglas de captura transparente");
        }
    }
}

/// Aspecto del estado de la conexión, independiente de la interfaz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Busy,
    Running,
    Warning,
    Error,
    Idle,
}

impl Tone {
    pub fn title(self) -> &'static str {
        match self {
            Self::Busy => "Procesando",
            Self::Running => "Conectado",
            Self::Warning => "Activo con avisos",
            Self::Error => "Error de conexión",
            Self::Idle => "Sin conexión",
        }
    }

    pub fn short_title(self) -> &'static str {
        match self {
            Self::Busy => "Procesando",
            Self::Running => "Conectado",
            Self::Warning => "Con avisos",
            Self::Error => "Error",
            Self::Idle => "Desconectado",
        }
    }
}

/// Opciones de arranque del núcleo de aplicación.
#[derive(Debug, Clone, Copy, Default)]
pub struct CoreOptions {
    /// Arranca oculto (autostart): inicia el proxy sin mostrar ventana.
    pub hidden: bool,
    /// No guarda preferencias (atajo de depuración).
    pub skip_prefs_save: bool,
}

/// Fallo al activar una integración con el sistema.
enum IntegrationError {
    /// No se pudo guardar el diario de recuperación; no se tocó la red.
    Journal(String),
    /// La herramienta del sistema falló.
    Action(String),
}

impl IntegrationError {
    fn detail(&self) -> &str {
        match self {
            Self::Journal(detail) | Self::Action(detail) => detail,
        }
    }
}

/// Resultado de activar la captura transparente y el proxy del sistema.
#[derive(Debug, Default)]
struct IntegrationOutcome {
    capture_error: Option<String>,
    system_error: Option<String>,
}

impl IntegrationOutcome {
    fn has_failures(&self) -> bool {
        self.capture_error.is_some() || self.system_error.is_some()
    }

    fn failure_message(&self) -> Option<String> {
        if !self.has_failures() {
            return None;
        }
        let mut parts = Vec::new();
        if let Some(message) = &self.system_error {
            parts.push(message.as_str());
        }
        if let Some(message) = &self.capture_error {
            parts.push(message.as_str());
        }
        Some(parts.join("\n\n"))
    }
}

fn load_journal_file() -> RecoveryJournal {
    recovery::journal_path()
        .and_then(|path| match recovery::load_from(&path) {
            Ok(journal) => journal,
            Err(error) => {
                tracing::warn!(%error, "no se pudo leer el diario de recuperación");
                None
            }
        })
        .unwrap_or_default()
}

fn recovery_failure_message(report: &RecoveryReport) -> Option<String> {
    if report.corrupt {
        Some(guidance::recovery_journal_corrupt())
    } else if report.has_failures() {
        Some(guidance::recovery_incomplete())
    } else {
        None
    }
}

fn recovery_startup_status(report: &RecoveryReport) -> Option<(String, bool)> {
    if report.corrupt {
        Some((guidance::recovery_journal_corrupt(), true))
    } else if report.has_failures() {
        Some((guidance::recovery_incomplete(), true))
    } else if report.fully_recovered() {
        Some((guidance::recovered_after_crash(), false))
    } else {
        None
    }
}

enum Message {
    /// Resultado del preflight antes de activar el proxy local.
    Preflight {
        attempt: u64,
        result: Result<Config, String>,
    },
    /// Resultado del sondeo periódico del proxy de la UPR.
    SupervisorProbe {
        generation: u64,
        result: ProbeResult,
    },
    Probe(ProbeResult),
    Portal(PortalOutcome),
    Saved(Result<(), String>),
    /// El sistema pidió cerrar: Ctrl-C o SIGTERM.
    Signal,
    /// Terminó un chequeo de actualizaciones.
    UpdateCheckDone {
        manual: bool,
        result: Result<UpdateCheck, UpdateError>,
    },
    /// Avance de la descarga de la actualización.
    UpdateProgress {
        downloaded: u64,
        total: u64,
    },
    /// Descarga verificada y lista para instalar.
    UpdateDownloaded {
        update: AvailableUpdate,
        archive: std::path::PathBuf,
    },
    /// La descarga falló o se canceló.
    UpdateDownloadFailed(UpdateError),
    /// Terminó la aplicación de la actualización.
    UpdateApplyDone(Result<InstallResult, UpdateError>, std::path::PathBuf),
}

pub struct AppCore {
    runtime: tokio::runtime::Runtime,
    tx: Sender<Message>,
    rx: Receiver<Message>,
    skip_prefs_save: bool,
    pub user: String,
    pub password: String,
    pub upstream_host: String,
    pub upstream_port: String,
    server: Option<RunningServer>,
    transparent: Option<transparent::TransparentProxy>,
    /// Copia persistente del estado de la red antes de cambiarla.
    journal_path: Option<PathBuf>,
    journal: RecoveryJournal,
    /// Bloqueo exclusivo de instancia; se mantiene mientras viva la app.
    instance_lock: Option<File>,
    connection_generation: u64,
    connect_attempt: u64,
    active_config: Option<Config>,
    capture_requested: bool,
    system_proxy_requested: bool,
    local_restart_pending: bool,
    supervisor: supervisor::Supervisor,
    pub stats: ProxyStats,
    pub use_system_proxy: bool,
    pub transparent_proxy: bool,
    pub portal_on_start: bool,
    pub system_proxy_on: bool,
    pub busy: Option<&'static str>,
    pub status: String,
    pub status_is_error: bool,
    pub autostart: bool,
    pub close_to_tray: bool,
    pub light_mode: bool,
    /// Movimiento reducido: sin animaciones ambientales ni transiciones.
    pub reduce_motion: bool,
    pub quitting: bool,
    pub pending_quit: bool,
    pub started_hidden: bool,
    /// Estado del actualizador firmado.
    pub update: UpdateState,
}

impl AppCore {
    /// Crea el núcleo: carga credenciales y preferencias y arranca el runtime.
    pub fn new(options: CoreOptions) -> Self {
        let (tx, rx) = mpsc::channel();
        let (user, password) = match creds::load() {
            Ok(Some(saved)) => (saved.username, saved.password),
            Ok(None) => (String::new(), String::new()),
            Err(error) => {
                eprintln!("No se pudieron leer las credenciales guardadas: {error}");
                (String::new(), String::new())
            }
        };

        let prefs_existed = Prefs::path().is_some_and(|path| path.is_file());
        let prefs = Prefs::load();
        let mut update = UpdateState::load();
        if prefs_existed {
            update.note_manual_install(&prefs.last_run_version);
        }
        tracing::info!(
            ruta = ?Prefs::path(),
            captura_transparente = prefs.transparent_proxy,
            "preferencias cargadas"
        );
        tracing::info!(version = env!("CARGO_PKG_VERSION"), "aplicación iniciada");

        let (instance_lock, journal, initial_status, initial_error) =
            match recovery::acquire_instance_lock() {
                Ok(Some(lock)) => {
                    let report = recovery::recover_pending();
                    let journal = load_journal_file();
                    match recovery_startup_status(&report) {
                        Some((status, is_error)) => {
                            if is_error {
                                tracing::warn!(estado = %status, "recuperación de red incompleta al iniciar");
                            } else {
                                tracing::info!("recuperación de red completada al iniciar");
                            }
                            (Some(lock), journal, status, is_error)
                        }
                        None => (
                            Some(lock),
                            journal,
                            "Pulsa Conectar para empezar.".to_string(),
                            false,
                        ),
                    }
                }
                Ok(None) => (
                    None,
                    RecoveryJournal::default(),
                    guidance::another_instance_running(),
                    true,
                ),
                Err(error) => {
                    tracing::warn!(%error, "no se pudo bloquear la instancia");
                    (
                        None,
                        RecoveryJournal::default(),
                        guidance::recovery_storage_failed(),
                        true,
                    )
                }
            };

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("no se pudo crear el runtime de tokio");

        watch_signals(&runtime, tx.clone());
        let now = Instant::now();

        Self {
            runtime,
            tx,
            rx,
            skip_prefs_save: options.skip_prefs_save,
            user,
            password,
            upstream_host: prefs.upstream_host,
            upstream_port: prefs.upstream_port.to_string(),
            server: None,
            transparent: None,
            journal_path: recovery::journal_path(),
            journal,
            instance_lock,
            connection_generation: 0,
            connect_attempt: 0,
            active_config: None,
            capture_requested: false,
            system_proxy_requested: false,
            local_restart_pending: false,
            supervisor: supervisor::Supervisor::new(now, SystemTime::now()),
            stats: ProxyStats::default(),
            use_system_proxy: prefs.use_system_proxy,
            transparent_proxy: prefs.transparent_proxy,
            portal_on_start: prefs.portal_on_start,
            system_proxy_on: false,
            busy: None,
            status: initial_status,
            status_is_error: initial_error,
            autostart: autostart::is_enabled().unwrap_or(false),
            close_to_tray: prefs.close_to_tray,
            light_mode: prefs.light_mode,
            reduce_motion: prefs.reduce_motion,
            quitting: false,
            pending_quit: false,
            started_hidden: options.hidden,
            update,
        }
    }

    /// Hay un proxy local en marcha.
    pub fn is_running(&self) -> bool {
        self.server.is_some()
    }

    /// Dirección local del proxy en marcha, si lo hay.
    pub fn local_addr(&self) -> Option<std::net::SocketAddr> {
        self.server.as_ref().map(RunningServer::local_addr)
    }

    /// Construye la configuración del proxy con los valores actuales.
    pub fn config(&self) -> Result<Config, String> {
        let upstream_port = self
            .upstream_port
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|port| *port > 0)
            .ok_or_else(guidance::invalid_port)?;

        let upstream_host = self.upstream_host.trim();
        if upstream_host.is_empty() {
            return Err(guidance::missing_upstream_host());
        }

        let credentials = if self.user.trim().is_empty() || self.password.is_empty() {
            None
        } else {
            Some(Credentials::new(self.user.trim(), self.password.clone()))
        };

        Ok(Config {
            listen: (std::net::Ipv4Addr::LOCALHOST, DEFAULT_LISTEN_PORT).into(),
            upstream_host: upstream_host.to_string(),
            upstream_port,
            credentials,
        })
    }

    /// Toma el bloqueo de instancia si aún no se tiene; una segunda ventana no
    /// puede restaurar el diario ni tocar la red de la primera.
    fn ensure_instance_lock(&mut self) -> bool {
        if self.instance_lock.is_some() {
            return true;
        }
        match recovery::acquire_instance_lock() {
            Ok(Some(lock)) => {
                self.instance_lock = Some(lock);
                let report = recovery::recover_pending();
                self.journal = load_journal_file();
                if let Some(message) = recovery_failure_message(&report) {
                    self.fail(message);
                    return false;
                }
                if self.journal.is_empty() {
                    self.system_proxy_on = false;
                }
                tracing::info!("bloqueo de instancia adquirido");
                true
            }
            Ok(None) => {
                self.fail(guidance::another_instance_running());
                false
            }
            Err(error) => {
                tracing::warn!(%error, "no se pudo bloquear la instancia");
                self.fail(guidance::recovery_storage_failed());
                false
            }
        }
    }

    /// Reintenta la recuperación pendiente antes de conectar.
    fn try_recover_pending(&mut self) -> Result<(), String> {
        if self.journal.is_empty() {
            return Ok(());
        }
        let report = recovery::recover_pending();
        self.journal = load_journal_file();
        if let Some(message) = recovery_failure_message(&report) {
            return Err(message);
        }
        if !self.journal.is_empty() {
            return Err(guidance::recovery_incomplete());
        }
        self.system_proxy_on = false;
        Ok(())
    }

    /// Inicia el flujo de conexión: preflight, portal si toca y proxy local.
    pub fn start(&mut self) {
        if self.server.is_some() {
            return;
        }
        if !self.ensure_instance_lock() {
            return;
        }
        if let Err(message) = self.try_recover_pending() {
            return self.fail(message);
        }
        // Si el proxy local se cayó pero la conexión lógica sigue viva, se
        // intenta levantar de nuevo en el acto.
        if self.active_config.is_some() {
            self.supervisor.local_restart.allow_now();
            self.attempt_local_restart(Instant::now());
            return;
        }

        let config = match self.config() {
            Ok(config) => config,
            Err(message) => return self.fail(message),
        };

        // Igual que la app móvil: primero se verifica el proxy con las
        // credenciales reales. Un 407 nunca debe dejar el proxy local activo
        // ni mostrar el estado como conectado.
        if config.credentials.is_none() {
            return self.fail(guidance::missing_credentials());
        }

        let tx = self.tx.clone();
        let try_portal = self.portal_on_start;
        let on_upr = match network::is_on_upr_network() {
            Ok(value) => value,
            Err(error) => {
                tracing::warn!(%error, "no se pudieron leer las interfaces de red");
                false
            }
        };
        self.connect_attempt = self.connect_attempt.wrapping_add(1);
        let attempt = self.connect_attempt;
        self.busy = Some("Verificando el proxy…");
        self.status = "Comprobando el proxy de la UPR…".to_string();
        self.status_is_error = false;

        tracing::info!(
            upstream = %format!("{}:{}", config.upstream_host, config.upstream_port),
            local = %config.listen,
            portal_al_conectar = try_portal,
            red_upr = on_upr,
            "solicitud de conexión"
        );

        self.runtime.spawn(async move {
            // Con el portal activo en la red de la UPR conviene no esperar
            // demasiado: si el proxy no contesta pronto, el portal decide.
            let probe_timeout = if try_portal && on_upr {
                Duration::from_secs(3)
            } else {
                probe::PROBE_TIMEOUT
            };
            let first = probe::check_with(
                &config.upstream_host,
                config.upstream_port,
                config.credentials.as_ref(),
                probe_timeout,
            )
            .await;
            tracing::info!(
                estado = ?first.status,
                mensaje = %first.message,
                "resultado de la prueba del proxy"
            );

            let result = match first.status {
                ProbeStatus::Ok => Ok(config),
                ProbeStatus::AuthFailed => Err(first.message),
                _ if try_portal && on_upr => {
                    tracing::info!("el proxy no respondió; intentando iniciar sesión en el portal");
                    let outcome = portal::authenticate(&config, Duration::from_secs(15)).await;
                    if outcome.ok {
                        Ok(config)
                    } else {
                        Err(outcome.message)
                    }
                }
                _ => Err(first.message),
            };
            let _ = tx.send(Message::Preflight { attempt, result });
        });
    }

    fn persist_journal(&mut self) -> io::Result<()> {
        let Some(path) = self.journal_path.clone() else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "no hay carpeta de configuración para el diario de recuperación",
            ));
        };
        recovery::persist(&path, &mut self.journal)
    }

    fn set_capture_journal(&mut self, active: bool) -> Result<(), String> {
        if self.journal.transparent_capture == active {
            return Ok(());
        }
        let previous = self.journal.transparent_capture;
        self.journal.transparent_capture = active;
        match self.persist_journal() {
            Ok(()) => Ok(()),
            Err(error) => {
                self.journal.transparent_capture = previous;
                Err(error.to_string())
            }
        }
    }

    fn set_system_proxy_journal(
        &mut self,
        snapshot: Option<SystemProxySnapshot>,
    ) -> Result<(), String> {
        if self.journal.system_proxy == snapshot {
            return Ok(());
        }
        let previous = self.journal.system_proxy.take();
        self.journal.system_proxy = snapshot;
        match self.persist_journal() {
            Ok(()) => Ok(()),
            Err(error) => {
                self.journal.system_proxy = previous;
                Err(error.to_string())
            }
        }
    }

    /// Persiste la marca de captura y activa la captura transparente.
    fn attempt_capture(&mut self, config: &Config) -> Result<(), IntegrationError> {
        self.set_capture_journal(true)
            .map_err(IntegrationError::Journal)?;
        match transparent::TransparentProxy::enable(config) {
            Ok(capture) => {
                self.transparent = Some(capture);
                Ok(())
            }
            Err(error) => {
                let message = error.to_string();
                if matches!(error, transparent::TransparentError::CleanupPending(_)) {
                    // Las reglas pudieron quedar activas: se conserva la marca
                    // para que el próximo intento o arranque las limpie.
                    return Err(IntegrationError::Action(message));
                }
                if let Err(clear_error) = self.set_capture_journal(false) {
                    return Err(IntegrationError::Journal(format!(
                        "{message}; {clear_error}"
                    )));
                }
                Err(IntegrationError::Action(message))
            }
        }
    }

    /// Toma la instantánea (si aún no hay), la guarda y activa el proxy del
    /// sistema. Si la activación falla, intenta volver al estado original.
    fn attempt_system_proxy(&mut self, local_addr: SocketAddr) -> Result<(), IntegrationError> {
        let snapshot = match self.journal.system_proxy.clone() {
            Some(snapshot) => snapshot,
            None => {
                let snapshot = sysproxy::snapshot().map_err(|error| {
                    IntegrationError::Action(format!("instantánea del proxy: {error}"))
                })?;
                self.set_system_proxy_journal(Some(snapshot.clone()))
                    .map_err(IntegrationError::Journal)?;
                snapshot
            }
        };

        match sysproxy::enable(local_addr) {
            Ok(()) => {
                self.system_proxy_on = true;
                Ok(())
            }
            Err(enable_error) => {
                let enable_message = enable_error.to_string();
                match sysproxy::restore(&snapshot) {
                    Ok(()) => {
                        self.system_proxy_on = false;
                        if let Err(clear_error) = self.set_system_proxy_journal(None) {
                            return Err(IntegrationError::Journal(format!(
                                "{enable_message}; {clear_error}"
                            )));
                        }
                        Err(IntegrationError::Action(enable_message))
                    }
                    Err(restore_error) => {
                        // El diario conserva la instantánea para reintentar la
                        // restauración en el próximo arranque o reintento.
                        Err(IntegrationError::Action(format!(
                            "{enable_message}; no se pudo restaurar: {restore_error}"
                        )))
                    }
                }
            }
        }
    }

    /// Activa las integraciones solicitadas tras arrancar el proxy local.
    fn activate_integrations(
        &mut self,
        config: &Config,
        local_addr: SocketAddr,
        now: Instant,
        initial: bool,
    ) -> IntegrationOutcome {
        let mut outcome = IntegrationOutcome::default();

        if self.capture_requested && self.transparent.is_none() {
            match self.attempt_capture(config) {
                Ok(()) => {
                    tracing::info!("captura transparente activada");
                    self.supervisor.capture.reset();
                }
                Err(error) => {
                    let delay = self.supervisor.capture.schedule(now);
                    let message = match &error {
                        IntegrationError::Journal(_) => guidance::recovery_storage_failed(),
                        IntegrationError::Action(_) => {
                            guidance::supervisor_capture_failed(delay.as_secs())
                        }
                    };
                    tracing::warn!(
                        error = %error.detail(),
                        retry_secs = delay.as_secs(),
                        "no se pudo activar la captura transparente"
                    );
                    outcome.capture_error = Some(message);
                }
            }
        }

        if self.system_proxy_requested {
            match self.attempt_system_proxy(local_addr) {
                Ok(()) => {
                    tracing::info!(%local_addr, "proxy del sistema activado");
                    self.supervisor.system_proxy.reset_after(now, TICK_INTERVAL);
                }
                Err(error) => {
                    let delay = self.supervisor.system_proxy.schedule(now);
                    let message = match &error {
                        IntegrationError::Journal(_) => guidance::recovery_storage_failed(),
                        IntegrationError::Action(_) if initial => {
                            guidance::system_proxy_failed(local_addr)
                        }
                        IntegrationError::Action(_) => {
                            guidance::supervisor_system_proxy_failed(delay.as_secs())
                        }
                    };
                    tracing::warn!(
                        error = %error.detail(),
                        %local_addr,
                        retry_secs = delay.as_secs(),
                        "no se pudo activar el proxy del sistema"
                    );
                    outcome.system_error = Some(message);
                }
            }
        }

        outcome
    }

    fn start_server(&mut self, config: Config) {
        let capture_wanted = self.transparent_proxy;
        let system_wanted = self.use_system_proxy;
        let proxy = ProxyServer::new(config.clone()).with_transparent_tls(capture_wanted);
        match self.runtime.block_on(proxy.start()) {
            Ok(server) => {
                let local_addr = server.local_addr();
                self.stats = server.stats();
                self.server = Some(server);
                let now = Instant::now();
                self.connection_generation = self.connection_generation.wrapping_add(1);
                self.active_config = Some(config.clone());
                self.capture_requested = capture_wanted;
                self.system_proxy_requested = system_wanted;
                self.system_proxy_on = false;
                self.local_restart_pending = false;
                self.supervisor.reset(now, SystemTime::now());
                tracing::info!(%local_addr, "proxy local iniciado");

                let outcome = self.activate_integrations(&config, local_addr, now, true);
                let base = if system_wanted {
                    if outcome.system_error.is_some() {
                        String::new()
                    } else {
                        format!("Escuchando en http://{local_addr}. Proxy del sistema activado.")
                    }
                } else {
                    tracing::info!("proxy del sistema desactivado en las preferencias");
                    format!("Escuchando en http://{local_addr}.")
                };
                let mut parts = Vec::new();
                if !base.is_empty() {
                    parts.push(base);
                }
                if let Some(failure) = outcome.failure_message() {
                    parts.push(failure);
                }
                self.status = parts.join("\n\n");
                self.status_is_error = outcome.has_failures();
                if outcome.has_failures() {
                    self.supervisor.degraded = true;
                }
                self.save_prefs();
            }
            Err(error) => {
                tracing::warn!(%error, "no se pudo arrancar el proxy local");
                self.fail(server_start_message(&error));
            }
        }
    }

    /// Restaura la instantánea del proxy del sistema y olvida el diario si se
    /// logra. Si falla, el diario conserva la instantánea para reintentar.
    fn restore_system_proxy_snapshot(&mut self) -> Result<(), String> {
        if let Some(snapshot) = self.journal.system_proxy.clone() {
            sysproxy::restore(&snapshot).map_err(|error| error.to_string())?;
            self.system_proxy_on = false;
            self.set_system_proxy_journal(None)?;
            Ok(())
        } else if self.system_proxy_on {
            sysproxy::disable().map_err(|error| error.to_string())?;
            self.system_proxy_on = false;
            Ok(())
        } else {
            Ok(())
        }
    }

    /// Detiene el proxy local y restaura el proxy del sistema.
    pub fn stop(&mut self) {
        tracing::info!("solicitud de desconexión");
        self.connect_attempt = self.connect_attempt.wrapping_add(1);
        self.connection_generation = self.connection_generation.wrapping_add(1);
        self.supervisor.reset(Instant::now(), SystemTime::now());
        self.local_restart_pending = false;
        self.busy = None;

        let mut capture_failed = false;
        let mut journal_failed = false;

        if let Some(mut capture) = self.transparent.take() {
            match capture.disable_checked() {
                Ok(()) => {
                    tracing::info!("captura transparente desactivada");
                    if let Err(error) = self.set_capture_journal(false) {
                        tracing::warn!(%error, "no se pudo actualizar el diario tras desactivar la captura");
                        journal_failed = true;
                    }
                }
                Err(error) => {
                    capture_failed = true;
                    tracing::warn!(%error, "no se pudo limpiar la captura transparente");
                    // Aunque el diario no se pueda escribir, al menos se
                    // conserva la marca en memoria para reintentar al salir.
                    self.journal.transparent_capture = true;
                    if let Err(journal_error) = self.persist_journal() {
                        tracing::warn!(%journal_error, "no se pudo marcar la captura pendiente en el diario");
                        journal_failed = true;
                    }
                }
            }
        } else if self.journal.transparent_capture {
            match transparent::cleanup_orphans() {
                Ok(()) => {
                    tracing::info!("reglas de captura transparente limpiadas");
                    if let Err(error) = self.set_capture_journal(false) {
                        tracing::warn!(%error, "no se pudo actualizar el diario tras limpiar la captura");
                        journal_failed = true;
                    }
                }
                Err(error) => {
                    capture_failed = true;
                    tracing::warn!(%error, "no se pudieron limpiar las reglas de captura transparente");
                }
            }
        }

        if let Some(server) = self.server.take() {
            self.runtime.block_on(server.shutdown());
            self.stats = ProxyStats::default();
        }

        let mut proxy_failed = false;
        if let Err(error) = self.restore_system_proxy_snapshot() {
            proxy_failed = true;
            tracing::warn!(%error, "no se pudo restaurar el proxy del sistema");
        }

        self.active_config = None;
        self.capture_requested = false;
        self.system_proxy_requested = false;

        if proxy_failed {
            self.status = guidance::system_proxy_restore_failed();
            self.status_is_error = true;
            return;
        }
        if capture_failed || journal_failed {
            self.status = guidance::recovery_incomplete();
            self.status_is_error = true;
            return;
        }

        self.status = "Detenido.".to_string();
        self.status_is_error = false;
    }

    fn allow_immediate_checks(&mut self) {
        self.supervisor.probe.allow_now();
        if self.capture_requested {
            self.supervisor.capture.allow_now();
        }
        if self.system_proxy_requested {
            self.supervisor.system_proxy.allow_now();
        }
    }

    /// Lanza un sondeo asíncrono del upstream si toca y no hay otro en vuelo.
    fn poll_upstream(&mut self, now: Instant) {
        if self.supervisor.probe_in_flight() || !self.supervisor.probe.is_due(now) {
            return;
        }
        let Some(config) = self.active_config.clone() else {
            return;
        };
        let generation = self.connection_generation;
        self.supervisor.note_probe_started(generation);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = probe::check_with(
                &config.upstream_host,
                config.upstream_port,
                config.credentials.as_ref(),
                probe::PROBE_TIMEOUT,
            )
            .await;
            let _ = tx.send(Message::SupervisorProbe { generation, result });
        });
        tracing::debug!(generation, "supervisor: comprobando el proxy de la UPR");
    }

    fn handle_supervisor_probe(&mut self, generation: u64, result: ProbeResult) {
        if generation != self.connection_generation
            || !self.supervisor.probe_matches(generation)
            || self.active_config.is_none()
        {
            tracing::debug!(
                generation,
                "supervisor: se ignora resultado de una conexión anterior"
            );
            return;
        }
        let now = Instant::now();
        self.supervisor.note_probe_finished(generation);
        if result.is_ok() {
            let was_degraded = self.supervisor.degraded || !self.supervisor.upstream_ok;
            self.supervisor.upstream_ok = true;
            self.supervisor.probe.reset_after(now, TICK_INTERVAL);
            tracing::debug!(mensaje = %result.message, "supervisor: el proxy de la UPR responde");
            if was_degraded {
                tracing::info!("supervisor: conexión con el proxy de la UPR restablecida");
                self.maybe_mark_healthy(now);
            }
        } else {
            self.supervisor.upstream_ok = false;
            self.supervisor.degraded = true;
            let delay = self.supervisor.probe.schedule(now);
            tracing::warn!(
                estado = ?result.status,
                mensaje = %result.message,
                retry_secs = delay.as_secs(),
                "supervisor: el proxy de la UPR no responde"
            );
            self.status = guidance::supervisor_proxy_failed(&result.message, delay.as_secs());
            self.status_is_error = true;
        }
    }

    fn supervisor_healthy(&self) -> bool {
        self.supervisor.all_healthy(
            self.capture_requested,
            self.transparent
                .as_ref()
                .is_some_and(transparent::TransparentProxy::is_alive),
            self.system_proxy_requested,
            self.system_proxy_on,
        )
    }

    fn maybe_mark_healthy(&mut self, _now: Instant) {
        if !self.supervisor.degraded || self.active_config.is_none() {
            return;
        }
        if self.supervisor_healthy() {
            self.supervisor.degraded = false;
            if let Some(addr) = self.local_addr() {
                self.status = guidance::supervisor_restored(addr);
                self.status_is_error = false;
                tracing::info!(%addr, "supervisor: conexión restablecida");
            }
        }
    }

    fn poll_capture(&mut self, now: Instant) {
        if !self.capture_requested || self.transparent.is_some() {
            return;
        }
        if !self.supervisor.capture.is_due(now) {
            return;
        }
        let Some(config) = self.active_config.clone() else {
            return;
        };
        match self.attempt_capture(&config) {
            Ok(()) => {
                self.supervisor.capture.reset();
                tracing::info!("supervisor: captura transparente reactivada");
                self.maybe_mark_healthy(now);
            }
            Err(error) => {
                let delay = self.supervisor.capture.schedule(now);
                self.supervisor.degraded = true;
                tracing::warn!(
                    error = %error.detail(),
                    retry_secs = delay.as_secs(),
                    "supervisor: no se pudo reactivar la captura transparente"
                );
                self.status = match &error {
                    IntegrationError::Journal(_) => guidance::recovery_storage_failed(),
                    IntegrationError::Action(_) => {
                        guidance::supervisor_capture_failed(delay.as_secs())
                    }
                };
                self.status_is_error = true;
            }
        }
    }

    fn poll_system_proxy(&mut self, now: Instant) {
        if !self.system_proxy_requested || !self.supervisor.system_proxy.is_due(now) {
            return;
        }
        let Some(local_addr) = self.local_addr() else {
            return;
        };

        if self.system_proxy_on {
            match sysproxy::points_to(local_addr) {
                Ok(true) => {
                    self.supervisor.system_proxy.reset_after(now, TICK_INTERVAL);
                    self.maybe_mark_healthy(now);
                    return;
                }
                Ok(false) => {
                    tracing::warn!(
                        %local_addr,
                        "supervisor: el proxy del sistema dejó de apuntar al proxy local"
                    );
                }
                Err(error) => {
                    tracing::warn!(
                        %error,
                        %local_addr,
                        "supervisor: no se pudo comprobar el proxy del sistema"
                    );
                }
            }
        }

        match self.attempt_system_proxy(local_addr) {
            Ok(()) => {
                self.supervisor.system_proxy.reset_after(now, TICK_INTERVAL);
                tracing::info!(%local_addr, "supervisor: proxy del sistema activado de nuevo");
                self.maybe_mark_healthy(now);
            }
            Err(error) => {
                let delay = self.supervisor.system_proxy.schedule(now);
                self.supervisor.degraded = true;
                tracing::warn!(
                    error = %error.detail(),
                    retry_secs = delay.as_secs(),
                    %local_addr,
                    "supervisor: no se pudo restablecer el proxy del sistema"
                );
                self.status = match &error {
                    IntegrationError::Journal(_) => guidance::recovery_storage_failed(),
                    IntegrationError::Action(_) => {
                        guidance::supervisor_system_proxy_failed(delay.as_secs())
                    }
                };
                self.status_is_error = true;
            }
        }
    }

    fn handle_capture_lost(&mut self, now: Instant) {
        self.transparent = None;
        tracing::warn!("la captura transparente se detuvo inesperadamente");
        if self.capture_requested && self.active_config.is_some() && self.server.is_some() {
            let delay = self.supervisor.capture.schedule(now);
            self.supervisor.degraded = true;
            self.status = guidance::supervisor_capture_failed(delay.as_secs());
            self.status_is_error = true;
        } else {
            let proxy_addr = self.local_addr();
            self.status = guidance::capture_stopped(proxy_addr);
            self.status_is_error = true;
        }
    }

    /// El proxy local murió: se restaura la red y se programa el reinicio.
    fn handle_local_failure(&mut self, now: Instant, wall: SystemTime) {
        tracing::warn!(
            "el proxy local se detuvo inesperadamente; se restaurará la red y se reintentará"
        );
        self.connection_generation = self.connection_generation.wrapping_add(1);
        self.supervisor.reset(now, wall);
        self.supervisor.degraded = true;
        if let Some(server) = self.server.take() {
            drop(server);
        }
        self.stats = ProxyStats::default();

        if let Some(mut capture) = self.transparent.take() {
            match capture.disable_checked() {
                Ok(()) => {
                    tracing::info!("captura transparente desactivada tras fallo del proxy local");
                    if let Err(error) = self.set_capture_journal(false) {
                        tracing::warn!(
                            %error,
                            "no se pudo actualizar el diario tras limpiar la captura"
                        );
                    }
                }
                Err(error) => {
                    tracing::warn!(
                        %error,
                        "no se pudo limpiar la captura transparente tras fallo del proxy local"
                    );
                    if !self.journal.transparent_capture {
                        self.journal.transparent_capture = true;
                        if let Err(journal_error) = self.persist_journal() {
                            tracing::warn!(
                                %journal_error,
                                "no se pudo marcar la captura pendiente en el diario"
                            );
                        }
                    }
                }
            }
        }

        if let Err(error) = self.restore_system_proxy_snapshot() {
            tracing::warn!(
                %error,
                "no se pudo restaurar el proxy del sistema tras fallo del proxy local"
            );
        }

        self.local_restart_pending = true;
        let delay = self.supervisor.local_restart.schedule(now);
        self.status = guidance::supervisor_local_restarting(delay.as_secs());
        self.status_is_error = true;
        self.busy = None;
    }

    /// Intenta levantar de nuevo el proxy local y reactivar sus integraciones.
    fn attempt_local_restart(&mut self, now: Instant) {
        let Some(config) = self.active_config.clone() else {
            self.local_restart_pending = false;
            return;
        };
        let proxy = ProxyServer::new(config.clone()).with_transparent_tls(self.capture_requested);
        match self.runtime.block_on(proxy.start()) {
            Ok(server) => {
                let local_addr = server.local_addr();
                self.stats = server.stats();
                self.server = Some(server);
                self.local_restart_pending = false;
                self.connection_generation = self.connection_generation.wrapping_add(1);
                self.supervisor.local_restart.reset();
                self.supervisor.probe.allow_now();
                self.supervisor.force_tick(now);
                tracing::info!(%local_addr, "proxy local reiniciado por el supervisor");

                let outcome = self.activate_integrations(&config, local_addr, now, false);
                if let Some(messages) = outcome.failure_message() {
                    self.supervisor.degraded = true;
                    self.status_is_error = true;
                    self.status = messages;
                } else {
                    self.supervisor.degraded = false;
                    self.status_is_error = false;
                    self.status = guidance::supervisor_restored(local_addr);
                }
                self.busy = None;
            }
            Err(error) => {
                let delay = self.supervisor.local_restart.schedule(now);
                self.supervisor.degraded = true;
                tracing::warn!(
                    %error,
                    retry_secs = delay.as_secs(),
                    "supervisor: no se pudo reiniciar el proxy local"
                );
                self.status = guidance::supervisor_local_restarting(delay.as_secs());
                self.status_is_error = true;
                self.busy = None;
            }
        }
    }

    fn poll_supervisor(&mut self, now: Instant, wall: SystemTime) {
        if self.active_config.is_none() && self.server.is_none() {
            return;
        }
        let resumed = self.supervisor.observe_time(now, wall);

        if self
            .server
            .as_ref()
            .is_some_and(|server| !server.is_alive())
        {
            self.handle_local_failure(now, wall);
            return;
        }

        if self.local_restart_pending {
            if resumed {
                self.supervisor.local_restart.allow_now();
            }
            if self.supervisor.local_restart.is_due(now) {
                self.attempt_local_restart(now);
            }
            return;
        }

        if self.server.is_none() || self.active_config.is_none() {
            return;
        }

        if resumed {
            tracing::info!("equipo reanudado; se revalidará la conexión");
            self.supervisor.force_tick(now);
            self.allow_immediate_checks();
        }

        if self.supervisor.tick_due(now) {
            match network::snapshot() {
                Ok(snapshot) => {
                    if self.supervisor.update_network(snapshot) {
                        tracing::info!("cambió la red local; se revalidará la conexión");
                        self.allow_immediate_checks();
                    }
                }
                Err(error) => {
                    tracing::warn!(%error, "no se pudieron leer las interfaces de red")
                }
            }
        }

        self.poll_upstream(now);
        self.poll_capture(now);
        self.poll_system_proxy(now);
        self.maybe_mark_healthy(now);
    }

    /// Alterna entre conectar y desconectar.
    pub fn toggle(&mut self) {
        if self.is_running() {
            self.stop();
        } else {
            self.start();
        }
    }

    /// Guarda las preferencias no secretas. Un fallo aquí no debe molestar al
    /// usuario: solo se registra.
    pub fn save_prefs(&self) {
        // El atajo de depuración para capturas no debe tocar las preferencias
        // reales del usuario.
        if self.skip_prefs_save {
            return;
        }

        let prefs = Prefs {
            upstream_host: self.upstream_host.trim().to_string(),
            upstream_port: self.upstream_port.trim().parse().unwrap_or(0),
            local_port: DEFAULT_LISTEN_PORT,
            use_system_proxy: self.use_system_proxy,
            transparent_proxy: self.transparent_proxy,
            portal_on_start: self.portal_on_start,
            close_to_tray: self.close_to_tray,
            light_mode: self.light_mode,
            reduce_motion: self.reduce_motion,
            last_run_version: env!("CARGO_PKG_VERSION").to_string(),
        };

        if let Err(error) = prefs.save() {
            tracing::warn!(%error, "no se pudieron guardar las preferencias");
        }
    }

    /// Prueba manual del proxy UPR sin levantar el proxy local.
    pub fn probe(&mut self) {
        let config = match self.config() {
            Ok(config) => config,
            Err(message) => return self.fail(message),
        };

        let tx = self.tx.clone();
        self.busy = Some("Probando el proxy…");
        tracing::info!(
            upstream = %format!("{}:{}", config.upstream_host, config.upstream_port),
            "prueba manual del proxy"
        );
        self.runtime.spawn(async move {
            let result = probe::check(&config).await;
            let _ = tx.send(Message::Probe(result));
        });
    }

    /// Inicia sesión manual en el portal cautivo con las credenciales actuales.
    pub fn portal_login(&mut self) {
        let on_upr = match network::is_on_upr_network() {
            Ok(value) => value,
            Err(error) => {
                tracing::warn!(%error, "no se pudieron leer las interfaces de red");
                false
            }
        };
        if !on_upr {
            return self.fail(guidance::not_on_upr_network());
        }

        let config = match self.config() {
            Ok(config) => config,
            Err(message) => return self.fail(message),
        };

        let tx = self.tx.clone();
        self.busy = Some("Iniciando sesión en el portal…");
        tracing::info!("inicio de sesión manual en el portal");
        self.runtime.spawn(async move {
            let outcome = portal::ensure_access(&config, Duration::from_secs(15)).await;
            let _ = tx.send(Message::Portal(outcome));
        });
    }

    /// Guarda las credenciales del portal en el llavero del sistema.
    pub fn save_credentials(&mut self) {
        if self.user.trim().is_empty() || self.password.is_empty() {
            return self.fail(guidance::credentials_not_entered());
        }

        let credentials = Credentials::new(self.user.trim(), self.password.clone());
        let tx = self.tx.clone();
        self.busy = Some("Guardando credenciales…");

        // El llavero puede mostrar un diálogo del sistema: no bloquear la UI.
        std::thread::spawn(move || {
            let _ = tx.send(Message::Saved(
                creds::save(&credentials).map_err(|error| error.to_string()),
            ));
        });
    }

    /// Activa o desactiva el arranque automático del sistema.
    pub fn apply_autostart(&mut self, enabled: bool) {
        let result = if enabled {
            autostart::enable()
        } else {
            autostart::disable()
        };

        match result {
            Ok(()) => {
                self.autostart = enabled;
                self.status = if enabled {
                    "Arranque automático activado.".to_string()
                } else {
                    "Arranque automático desactivado.".to_string()
                };
                self.status_is_error = false;
            }
            Err(error) => {
                tracing::warn!(%error, "no se pudo cambiar el arranque automático");
                self.fail(guidance::autostart_failed());
            }
        }
    }

    /// Marca un fallo visible para el usuario.
    pub fn fail(&mut self, message: impl Into<String>) {
        self.status = message.into();
        self.status_is_error = true;
        self.busy = None;
        tracing::warn!(motivo = %self.status, "operación fallida");
    }

    /// Cierra el proxy y guarda preferencias antes de salir.
    pub fn shutdown(&mut self) {
        if let Some(cancel) = &self.update.cancel {
            cancel.store(true, Ordering::SeqCst);
        }
        if self.is_running()
            || self.transparent.is_some()
            || self.active_config.is_some()
            || !self.journal.is_empty()
        {
            self.stop();
        }
        self.save_prefs();
    }

    /// Comprueba actualizaciones en segundo plano sin molestar si falla.
    pub fn check_updates_auto(&mut self) {
        self.start_update_check(false);
    }

    /// Comprobación manual desde «Acerca de»: muestra el resultado o el error.
    pub fn check_updates_manual(&mut self) {
        self.update.about_status = "Comprobando actualizaciones…".to_string();
        self.update.about_error = false;
        self.start_update_check(true);
    }

    fn start_update_check(&mut self, manual: bool) {
        if matches!(
            self.update.phase,
            UpdatePhase::Downloading | UpdatePhase::Installing
        ) {
            if manual {
                self.update.about_status = "Hay una actualización en curso.".to_string();
                self.update.about_error = false;
            }
            return;
        }
        if !manual && self.update.modal_open {
            return;
        }
        if self.update.checking {
            if manual {
                self.update.manual_pending = true;
            }
            return;
        }
        self.update.checking = true;
        update::spawn_check(&self.runtime, self.tx.clone(), self.local_addr(), manual);
    }

    /// URL de la release de la actualización disponible, si la hay.
    pub fn update_release_url(&self) -> Option<String> {
        self.update.release_url()
    }

    /// Acción principal del diálogo de actualización.
    ///
    /// Devuelve la URL que debe abrir el navegador cuando la instalación no
    /// admite actualización automática. En el resto de casos lanza la descarga
    /// o la instalación y devuelve `None`.
    pub fn update_primary(&mut self) -> Option<String> {
        if matches!(
            self.update.phase,
            UpdatePhase::Downloading | UpdatePhase::Installing
        ) {
            return None;
        }
        if self.update.phase == UpdatePhase::Error && !self.update.can_retry {
            return None;
        }
        let update = self.update.available.clone()?;
        if update.asset.is_none() {
            return Some(update.release_url.clone());
        }
        if let Some((cached_update, archive)) = self.update.downloaded_archive.clone()
            && cached_update.version == update.version
            && archive.is_file()
        {
            self.start_update_apply(update, archive);
            return None;
        }
        self.start_update_download(update);
        None
    }

    fn acquire_update_lock(&mut self) -> bool {
        if self.update.lock.is_some() {
            return true;
        }
        let Some(path) = update::lock_path() else {
            self.update
                .fail_action(guidance::update_prepare_failed(), false);
            return false;
        };
        match UpdateLock::acquire(&path) {
            Ok(lock) => {
                self.update.lock = Some(lock);
                true
            }
            Err(error) => {
                tracing::warn!(%error, "no se pudo bloquear la actualización");
                self.update
                    .fail_action(guidance::update_prepare_failed(), true);
                false
            }
        }
    }

    fn start_update_download(&mut self, update: AvailableUpdate) {
        if !self.acquire_update_lock() {
            return;
        }
        let Some(base) = update::updates_dir() else {
            self.update
                .fail_action(guidance::update_prepare_failed(), false);
            return;
        };
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        self.update.cancel = Some(cancel.clone());
        self.update.available = Some(update.clone());
        self.update.phase = UpdatePhase::Downloading;
        self.update.progress = 0.0;
        self.update.downloaded = 0;
        self.update.total = update.asset.as_ref().map(|asset| asset.size).unwrap_or(0);
        self.update.status = "Iniciando descarga…".to_string();
        self.update.status_error = false;
        self.update.can_retry = false;
        let dest_dir = base.join("downloads").join(&update.tag);
        update::spawn_download(
            &self.runtime,
            self.tx.clone(),
            self.local_addr(),
            update,
            dest_dir,
            cancel,
        );
    }

    fn start_update_apply(&mut self, update: AvailableUpdate, archive: std::path::PathBuf) {
        if !self.acquire_update_lock() {
            return;
        }
        let Some(base) = update::updates_dir() else {
            self.update
                .fail_action(guidance::update_prepare_failed(), false);
            return;
        };
        self.update.available = Some(update.clone());
        self.update.phase = UpdatePhase::Installing;
        self.update.status = "Instalando actualización… La aplicación se reiniciará.".to_string();
        self.update.status_error = false;
        self.update.can_retry = false;
        self.update.cancel = None;
        // Antes de tocar la instalación se cierra el proxy y se restaura el
        // proxy del sistema y la captura transparente.
        self.shutdown();
        let work_dir = base.join(format!("work-{}", std::process::id()));
        let marker_path = base.join("update-pending.json");
        update::spawn_apply(
            &self.runtime,
            self.tx.clone(),
            update,
            archive,
            work_dir,
            marker_path,
            InstallTarget::detect(),
        );
    }

    /// Descarta el aviso («Más tarde»). No interrumpe una descarga en curso.
    pub fn update_dismiss(&mut self) {
        self.update.dismiss();
    }

    /// Cancela la descarga en curso.
    pub fn update_cancel(&mut self) {
        if let Some(cancel) = &self.update.cancel {
            cancel.store(true, Ordering::SeqCst);
            if self.update.phase == UpdatePhase::Downloading {
                self.update.status = "Cancelando descarga…".to_string();
                self.update.status_error = false;
            }
        }
    }

    fn handle_update_apply_done(
        &mut self,
        result: Result<InstallResult, UpdateError>,
        marker_path: std::path::PathBuf,
    ) {
        self.update.cancel = None;
        match result {
            Ok(InstallResult::ExitForHelper) => {
                tracing::info!("actualización preparada; la app se cerrará para instalarla");
                self.update.phase = UpdatePhase::Installing;
                self.update.status =
                    "La aplicación se cerrará para completar la actualización.".to_string();
                self.update.status_error = false;
                self.update.exit_requested = true;
            }
            Ok(InstallResult::Relaunch(executable)) => match relaunch_app(&executable) {
                Ok(()) => {
                    tracing::info!(ruta = %executable.display(), "nueva versión lanzada");
                    self.update.exit_requested = true;
                }
                Err(error) => {
                    self.update.lock = None;
                    self.update.phase = UpdatePhase::Error;
                    self.update.status = guidance::update_restart_failed();
                    self.update.status_error = true;
                    self.update.can_retry = false;
                    tracing::warn!(%error, "no se pudo relanzar la app actualizada");
                }
            },
            Err(error) => {
                upr_proxy_update::clear_pending(&marker_path);
                self.update.lock = None;
                self.update.phase = UpdatePhase::Error;
                self.update.status = guidance::update_install_failed();
                self.update.status_error = true;
                self.update.can_retry = true;
                tracing::warn!(%error, "falló la instalación de la actualización");
            }
        }
    }

    /// Procesa los resultados pendientes de las tareas en segundo plano.
    ///
    /// Devuelve `true` si el sistema pidió cerrar la aplicación.
    pub fn poll(&mut self) -> bool {
        if let Some(server) = &self.server {
            self.stats = server.stats();
        }
        if let Some(capture) = &self.transparent {
            let extra = capture.stats();
            if let Some(server) = &self.server {
                let base = server.stats();
                self.stats = ProxyStats {
                    connections: base.connections + extra.connections,
                    active: base.active + extra.active,
                    bytes_up: base.bytes_up + extra.bytes_up,
                    bytes_down: base.bytes_down + extra.bytes_down,
                    uptime: base.uptime.max(extra.uptime),
                };
            }
        }

        if self
            .transparent
            .as_ref()
            .is_some_and(|capture| !capture.is_alive())
        {
            self.handle_capture_lost(Instant::now());
        }

        while let Ok(message) = self.rx.try_recv() {
            match message {
                Message::Preflight { attempt, result } => {
                    if attempt != self.connect_attempt {
                        tracing::debug!(
                            attempt,
                            actual = self.connect_attempt,
                            "se ignora un preflight de una conexión anterior"
                        );
                        continue;
                    }
                    match result {
                        Ok(config) => {
                            self.busy = None;
                            self.start_server(config);
                        }
                        Err(message) => self.fail(message),
                    }
                }
                Message::SupervisorProbe { generation, result } => {
                    self.handle_supervisor_probe(generation, result);
                }
                Message::Probe(result) => {
                    self.busy = None;
                    if result.is_ok() {
                        tracing::info!(mensaje = %result.message, "prueba manual correcta");
                    } else {
                        tracing::warn!(
                            estado = ?result.status,
                            mensaje = %result.message,
                            "prueba manual fallida"
                        );
                    }
                    self.status_is_error = !result.is_ok();
                    self.status = result.message;
                }
                Message::Portal(outcome) => {
                    self.busy = None;
                    if outcome.ok {
                        tracing::info!(mensaje = %outcome.message, "portal: acceso correcto");
                    } else {
                        tracing::warn!(
                            rechazo_credenciales = outcome.auth_rejected,
                            mensaje = %outcome.message,
                            "portal: acceso fallido"
                        );
                    }
                    self.status_is_error = !outcome.ok;
                    self.status = outcome.message;
                }
                Message::Saved(Ok(())) => {
                    self.busy = None;
                    tracing::info!("credenciales guardadas en el llavero del sistema");
                    self.status = "Credenciales guardadas en el llavero del sistema.".to_string();
                    self.status_is_error = false;
                }
                Message::Saved(Err(error)) => {
                    self.busy = None;
                    tracing::warn!(%error, "no se pudieron guardar las credenciales");
                    self.status = guidance::credentials_save_failed();
                    self.status_is_error = true;
                }
                Message::Signal => {
                    tracing::info!("señal de cierre recibida");
                    self.pending_quit = true;
                }
                Message::UpdateCheckDone { manual, result } => {
                    self.update.on_check_done(manual, result);
                }
                Message::UpdateProgress { downloaded, total } => {
                    self.update.on_progress(downloaded, total);
                }
                Message::UpdateDownloaded { update, archive } => {
                    self.update.downloaded = self.update.total;
                    self.update.progress = 1.0;
                    self.update.downloaded_archive = Some((update.clone(), archive.clone()));
                    self.start_update_apply(update, archive);
                }
                Message::UpdateDownloadFailed(error) => {
                    self.update.on_download_failed(error);
                }
                Message::UpdateApplyDone(result, marker_path) => {
                    self.handle_update_apply_done(result, marker_path);
                }
            }
        }
        self.poll_supervisor(Instant::now(), SystemTime::now());
        self.pending_quit || self.update.exit_requested
    }

    /// Aspecto del estado actual. Distingue «activo con avisos» de «conectado»
    /// y de «desconectado», para que un fallo del proxy del sistema no se
    /// disfrace de éxito.
    pub fn tone(&self) -> Tone {
        if self.busy.is_some() {
            Tone::Busy
        } else if self.is_running() {
            if self.status_is_error {
                Tone::Warning
            } else {
                Tone::Running
            }
        } else if self.status_is_error {
            Tone::Error
        } else {
            Tone::Idle
        }
    }
}

fn server_start_message(error: &ServerError) -> String {
    match error {
        ServerError::Bind { addr, source } => match source.kind() {
            io::ErrorKind::AddrInUse => guidance::local_port_in_use(addr.port()),
            io::ErrorKind::PermissionDenied => guidance::local_proxy_blocked(),
            _ => guidance::local_proxy_start_failed(),
        },
        ServerError::TransparentBind { port, source } => match source.kind() {
            io::ErrorKind::AddrInUse => guidance::transparent_port_in_use(*port),
            io::ErrorKind::PermissionDenied => guidance::local_proxy_blocked(),
            _ => guidance::capture_failed(),
        },
    }
}

impl Drop for AppCore {
    fn drop(&mut self) {
        // Último seguro: si la app se destruye sin pasar por `shutdown`,
        // el proxy del sistema y las reglas de captura no deben quedar puestos.
        if let Some(cancel) = &self.update.cancel {
            cancel.store(true, Ordering::SeqCst);
        }
        if let Some(mut capture) = self.transparent.take() {
            match capture.disable_checked() {
                Ok(()) => {
                    if let Err(error) = self.set_capture_journal(false) {
                        tracing::warn!(
                            %error,
                            "no se pudo actualizar el diario al destruir el núcleo"
                        );
                    }
                }
                Err(error) => {
                    tracing::warn!(
                        %error,
                        "no se pudo limpiar la captura transparente al destruir el núcleo"
                    );
                }
            }
        }
        if let Err(error) = self.restore_system_proxy_snapshot() {
            tracing::warn!(
                %error,
                "no se pudo restaurar el proxy del sistema al destruir el núcleo"
            );
        }
    }
}

/// Lanza el ejecutable de la versión recién instalada sin heredar consola.
fn relaunch_app(executable: &std::path::Path) -> Result<(), String> {
    use std::process::{Command, Stdio};
    Command::new(executable)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Espera `Ctrl-C` o `SIGTERM` en segundo plano y avisa al núcleo.
fn watch_signals(runtime: &tokio::runtime::Runtime, tx: Sender<Message>) {
    runtime.spawn(async move {
        wait_for_shutdown_signal().await;
        let _ = tx.send(Message::Signal);
    });
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};

        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = terminate.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }

    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_recovery_reports_to_startup_messages() {
        assert!(recovery_startup_status(&RecoveryReport::default()).is_none());
        assert!(recovery_failure_message(&RecoveryReport::default()).is_none());

        let corrupt = RecoveryReport {
            corrupt: true,
            ..RecoveryReport::default()
        };
        assert_eq!(
            recovery_startup_status(&corrupt),
            Some((guidance::recovery_journal_corrupt(), true))
        );
        assert_eq!(
            recovery_failure_message(&corrupt).as_deref(),
            Some(guidance::recovery_journal_corrupt().as_str())
        );

        let incomplete = RecoveryReport {
            pending: true,
            proxy_failed: true,
            ..RecoveryReport::default()
        };
        assert_eq!(
            recovery_startup_status(&incomplete),
            Some((guidance::recovery_incomplete(), true))
        );
        assert_eq!(
            recovery_failure_message(&incomplete).as_deref(),
            Some(guidance::recovery_incomplete().as_str())
        );

        let recovered = RecoveryReport {
            pending: true,
            proxy_restored: true,
            capture_cleaned: true,
            ..RecoveryReport::default()
        };
        assert_eq!(
            recovery_startup_status(&recovered),
            Some((guidance::recovered_after_crash(), false))
        );
        assert!(recovery_failure_message(&recovered).is_none());
    }

    #[test]
    fn joins_both_integration_failures() {
        let outcome = IntegrationOutcome {
            capture_error: Some("captura".to_string()),
            system_error: Some("proxy".to_string()),
        };
        assert!(outcome.has_failures());
        assert_eq!(
            outcome.failure_message().as_deref(),
            Some("proxy\n\ncaptura")
        );

        let ok = IntegrationOutcome::default();
        assert!(!ok.has_failures());
        assert!(ok.failure_message().is_none());
    }
}
