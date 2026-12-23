//! Lógica de aplicación de UPR Proxy Desktop.
//!
//! Mantiene el estado de conexión, las preferencias y las tareas en segundo
//! plano sin depender de ninguna interfaz. La UI solo lee el estado y llama a
//! los comandos públicos; los resultados asíncronos llegan con [`AppCore::poll`].

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use upr_proxy_core::{
    Config, Credentials, DEFAULT_LISTEN_PORT, PortalOutcome, Prefs, ProbeResult, ProbeStatus,
    ProxyServer, ProxyStats, RunningServer, autostart, creds, network, portal, probe, sysproxy,
    transparent,
};

/// Recuerda si el proxy del sistema quedó puesto por nosotros.
static SYSTEM_PROXY_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Recuerda si la captura transparente de Linux quedó activa.
static TRANSPARENT_ACTIVE: AtomicBool = AtomicBool::new(false);

fn set_system_proxy_active(active: bool) {
    SYSTEM_PROXY_ACTIVE.store(active, Ordering::SeqCst);
}

/// Restaura el proxy del sistema si todavía estaba activo.
///
/// Se usa al salir y en el enganche de pánico: si la app muere de golpe, el
/// equipo no puede quedarse apuntando a un proxy que ya no existe.
pub fn restore_system_proxy() {
    if SYSTEM_PROXY_ACTIVE.swap(false, Ordering::SeqCst) {
        let _ = sysproxy::disable();
    }
}

/// Restaura las reglas de captura transparente si quedaron activas.
///
/// Se usa al salir y en el enganche de pánico de la interfaz.
pub fn cleanup_transparent_tls() {
    if TRANSPARENT_ACTIVE.swap(false, Ordering::SeqCst) {
        transparent::cleanup_sync();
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

enum Message {
    /// Resultado del preflight antes de activar el proxy local.
    Preflight(Result<Config, String>),
    Probe(ProbeResult),
    Portal(PortalOutcome),
    Saved(Result<(), String>),
    /// El sistema pidió cerrar: Ctrl-C o SIGTERM.
    Signal,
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
    pub quitting: bool,
    pub pending_quit: bool,
    pub started_hidden: bool,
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

        let prefs = Prefs::load();
        tracing::info!(
            ruta = ?Prefs::path(),
            captura_transparente = prefs.transparent_proxy,
            "preferencias cargadas"
        );
        tracing::info!(version = env!("CARGO_PKG_VERSION"), "aplicación iniciada");

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("no se pudo crear el runtime de tokio");

        watch_signals(&runtime, tx.clone());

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
            stats: ProxyStats::default(),
            use_system_proxy: prefs.use_system_proxy,
            transparent_proxy: prefs.transparent_proxy,
            portal_on_start: prefs.portal_on_start,
            system_proxy_on: false,
            busy: None,
            status: "Pulsa Conectar para empezar.".to_string(),
            status_is_error: false,
            autostart: autostart::is_enabled().unwrap_or(false),
            close_to_tray: prefs.close_to_tray,
            light_mode: prefs.light_mode,
            quitting: false,
            pending_quit: false,
            started_hidden: options.hidden,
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
            .map_err(|_| "El puerto del proxy UPR no es válido.".to_string())?;

        let upstream_host = self.upstream_host.trim();
        if upstream_host.is_empty() {
            return Err("Falta el host del proxy UPR.".to_string());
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

    /// Inicia el flujo de conexión: preflight, portal si toca y proxy local.
    pub fn start(&mut self) {
        let config = match self.config() {
            Ok(config) => config,
            Err(message) => return self.fail(message),
        };

        // Igual que la app móvil: primero se verifica el proxy con las
        // credenciales reales. Un 407 nunca debe dejar el proxy local activo
        // ni mostrar el estado como conectado.
        if config.credentials.is_none() {
            return self.fail("Faltan el usuario o la contraseña.".to_string());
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
                        Err(format!(
                            "{} Prueba del proxy: {}",
                            outcome.message, first.message
                        ))
                    }
                }
                _ => {
                    let mut message = first.message;
                    if !on_upr && first.status == ProbeStatus::Unreachable {
                        message.push_str(
                            " Comprueba que estás conectado a la red de la UPR (10.2.x.x).",
                        );
                    }
                    Err(message)
                }
            };
            let _ = tx.send(Message::Preflight(result));
        });
    }

    fn start_server(&mut self, config: Config) {
        let capture_config = config.clone();
        let proxy = ProxyServer::new(config).with_transparent_tls(self.transparent_proxy);
        match self.runtime.block_on(proxy.start()) {
            Ok(server) => {
                let local_addr = server.local_addr();
                self.stats = server.stats();
                self.server = Some(server);
                tracing::info!(%local_addr, "proxy local iniciado");

                let mut capture_note = String::new();
                let mut capture_failed = false;
                if self.transparent_proxy {
                    match transparent::TransparentProxy::enable(&capture_config) {
                        Ok(capture) => {
                            self.transparent = Some(capture);
                            TRANSPARENT_ACTIVE.store(true, Ordering::SeqCst);
                            capture_note = " Captura transparente activada.".to_string();
                            tracing::info!("captura transparente activada");
                        }
                        Err(error) => {
                            capture_note =
                                format!(" No se pudo activar la captura transparente: {error}.");
                            capture_failed = true;
                            tracing::warn!(%error, "no se pudo activar la captura transparente");
                        }
                    }
                }

                if self.use_system_proxy {
                    match sysproxy::enable(local_addr) {
                        Ok(()) => {
                            set_system_proxy_active(true);
                            self.system_proxy_on = true;
                            tracing::info!(%local_addr, "proxy del sistema activado");
                            self.status = format!(
                                "Escuchando en http://{local_addr}. Proxy del sistema activado.{capture_note}"
                            );
                            self.status_is_error = capture_failed;
                        }
                        Err(error) => {
                            tracing::warn!(%error, %local_addr, "no se pudo activar el proxy del sistema");
                            self.status = format!(
                                "Escuchando en http://{local_addr}, pero no se pudo cambiar el proxy del sistema: {error}.{capture_note}"
                            );
                            self.status_is_error = true;
                            self.save_prefs();
                            return;
                        }
                    }
                } else {
                    tracing::info!("proxy del sistema desactivado en las preferencias");
                    self.status = format!("Escuchando en http://{local_addr}.{capture_note}");
                    self.status_is_error = capture_failed;
                }

                self.save_prefs();
            }
            Err(error) => self.fail(format!("No se pudo arrancar el proxy: {error}")),
        }
    }

    /// Detiene el proxy local y restaura el proxy del sistema.
    pub fn stop(&mut self) {
        tracing::info!("solicitud de desconexión");
        if let Some(mut capture) = self.transparent.take() {
            capture.disable();
            TRANSPARENT_ACTIVE.store(false, Ordering::SeqCst);
            tracing::info!("captura transparente desactivada");
        }
        if let Some(server) = self.server.take() {
            self.runtime.block_on(server.shutdown());
            self.stats = ProxyStats::default();
        }

        if self.system_proxy_on {
            match sysproxy::disable() {
                Ok(()) => {
                    set_system_proxy_active(false);
                    self.system_proxy_on = false;
                    tracing::info!("proxy del sistema restaurado");
                }
                Err(error) => {
                    tracing::warn!(%error, "no se pudo restaurar el proxy del sistema");
                    self.status =
                        format!("Proxy detenido, pero no se pudo restaurar el sistema: {error}");
                    self.status_is_error = true;
                    return;
                }
            }
        }

        self.status = "Detenido.".to_string();
        self.status_is_error = false;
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
            return self.fail("No pareces estar en la red de la UPR (10.2.x.x).".to_string());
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
            return self
                .fail("Escribe el usuario y la contraseña antes de guardarlos.".to_string());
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
                self.fail(format!(
                    "No se pudo cambiar el arranque automático: {error}"
                ));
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
        if self.is_running() || self.transparent.is_some() {
            self.stop();
        }
        self.save_prefs();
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
            self.transparent = None;
            TRANSPARENT_ACTIVE.store(false, Ordering::SeqCst);
            self.status = match &self.server {
                Some(server) => format!(
                    "Escuchando en http://{}. La captura transparente se detuvo inesperadamente.",
                    server.local_addr()
                ),
                None => "La captura transparente se detuvo inesperadamente.".to_string(),
            };
            self.status_is_error = true;
            tracing::warn!("la captura transparente se detuvo inesperadamente");
        }

        while let Ok(message) = self.rx.try_recv() {
            self.busy = None;
            match message {
                Message::Preflight(Ok(config)) => self.start_server(config),
                Message::Preflight(Err(message)) => self.fail(message),
                Message::Probe(result) => {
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
                    tracing::info!("credenciales guardadas en el llavero del sistema");
                    self.status = "Credenciales guardadas en el llavero del sistema.".to_string();
                    self.status_is_error = false;
                }
                Message::Saved(Err(error)) => {
                    tracing::warn!(%error, "no se pudieron guardar las credenciales");
                    self.status = format!("No se pudieron guardar las credenciales: {error}");
                    self.status_is_error = true;
                }
                Message::Signal => {
                    tracing::info!("señal de cierre recibida");
                    self.pending_quit = true;
                }
            }
        }
        self.pending_quit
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

impl Drop for AppCore {
    fn drop(&mut self) {
        // Último seguro: si la app se destruye sin pasar por `shutdown`,
        // el proxy del sistema y las reglas de captura no deben quedar puestos.
        if let Some(mut capture) = self.transparent.take() {
            capture.disable();
            TRANSPARENT_ACTIVE.store(false, Ordering::SeqCst);
        }
        restore_system_proxy();
    }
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
