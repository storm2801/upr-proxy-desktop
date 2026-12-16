use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use eframe::egui;
use upr_proxy_core::{
    Config, Credentials, PortalOutcome, ProbeResult, ProxyServer, RunningServer, creds, network,
    portal, probe, sysproxy,
};

const LOCAL_LISTEN: &str = "127.0.0.1:8081";
const DEFAULT_HOST: &str = "proxy.upr.edu.cu";
const DEFAULT_PORT: &str = "8080";

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([560.0, 500.0])
            .with_min_inner_size([440.0, 420.0]),
        ..Default::default()
    };

    eframe::run_native(
        "UPR Proxy",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

enum Message {
    Probe(ProbeResult),
    Portal(PortalOutcome),
    Saved(Result<(), String>),
}

struct App {
    runtime: tokio::runtime::Runtime,
    tx: Sender<Message>,
    rx: Receiver<Message>,
    user: String,
    password: String,
    upstream_host: String,
    upstream_port: String,
    server: Option<RunningServer>,
    use_system_proxy: bool,
    system_proxy_on: bool,
    busy: Option<&'static str>,
    status: String,
    status_is_error: bool,
}

impl App {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let (tx, rx) = mpsc::channel();

        let (user, password) = match creds::load() {
            Ok(Some(saved)) => (saved.username, saved.password),
            Ok(None) => (String::new(), String::new()),
            Err(error) => {
                eprintln!("No se pudieron leer las credenciales guardadas: {error}");
                (String::new(), String::new())
            }
        };

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("no se pudo crear el runtime de tokio");

        Self {
            runtime,
            tx,
            rx,
            user,
            password,
            upstream_host: DEFAULT_HOST.to_string(),
            upstream_port: DEFAULT_PORT.to_string(),
            server: None,
            use_system_proxy: true,
            system_proxy_on: false,
            busy: None,
            status: "Detenido.".to_string(),
            status_is_error: false,
        }
    }

    fn config(&self) -> Result<Config, String> {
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
            listen: LOCAL_LISTEN.parse().expect("dirección local válida"),
            upstream_host: upstream_host.to_string(),
            upstream_port,
            credentials,
        })
    }

    fn start(&mut self) {
        let config = match self.config() {
            Ok(config) => config,
            Err(message) => return self.fail(message),
        };

        match self.runtime.block_on(ProxyServer::new(config).start()) {
            Ok(server) => {
                let local_addr = server.local_addr();
                self.server = Some(server);

                if self.use_system_proxy {
                    match sysproxy::enable(local_addr) {
                        Ok(()) => {
                            self.system_proxy_on = true;
                            self.status = format!(
                                "Escuchando en http://{local_addr}. Proxy del sistema activado."
                            );
                        }
                        Err(error) => {
                            self.status = format!(
                                "Escuchando en http://{local_addr}, pero no se pudo cambiar el proxy del sistema: {error}"
                            );
                            self.status_is_error = true;
                            return;
                        }
                    }
                } else {
                    self.status = format!("Escuchando en http://{local_addr}.");
                }

                self.status_is_error = false;
            }
            Err(error) => self.fail(format!("No se pudo arrancar el proxy: {error}")),
        }
    }

    fn stop(&mut self) {
        if let Some(server) = self.server.take() {
            self.runtime.block_on(server.shutdown());
        }

        if self.system_proxy_on {
            match sysproxy::disable() {
                Ok(()) => self.system_proxy_on = false,
                Err(error) => {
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

    fn probe(&mut self) {
        let config = match self.config() {
            Ok(config) => config,
            Err(message) => return self.fail(message),
        };

        let tx = self.tx.clone();
        self.busy = Some("Probando el proxy…");
        self.runtime.spawn(async move {
            let result = probe::check(&config).await;
            let _ = tx.send(Message::Probe(result));
        });
    }

    fn portal_login(&mut self) {
        if !matches!(network::is_on_upr_network(), Ok(true)) {
            return self.fail("No pareces estar en la red de la UPR (10.2.x.x).".to_string());
        }

        let config = match self.config() {
            Ok(config) => config,
            Err(message) => return self.fail(message),
        };

        let tx = self.tx.clone();
        self.busy = Some("Iniciando sesión en el portal…");
        self.runtime.spawn(async move {
            let outcome = portal::ensure_access(&config, Duration::from_secs(15)).await;
            let _ = tx.send(Message::Portal(outcome));
        });
    }

    fn save_credentials(&mut self) {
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

    fn fail(&mut self, message: impl Into<String>) {
        self.status = message.into();
        self.status_is_error = true;
        self.busy = None;
    }

    fn drain_messages(&mut self) {
        while let Ok(message) = self.rx.try_recv() {
            self.busy = None;
            match message {
                Message::Probe(result) => {
                    self.status_is_error = !result.is_ok();
                    self.status = result.message;
                }
                Message::Portal(outcome) => {
                    self.status_is_error = !outcome.ok;
                    self.status = outcome.message;
                }
                Message::Saved(Ok(())) => {
                    self.status = "Credenciales guardadas en el llavero del sistema.".to_string();
                    self.status_is_error = false;
                }
                Message::Saved(Err(error)) => {
                    self.status = format!("No se pudieron guardar las credenciales: {error}");
                    self.status_is_error = true;
                }
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.drain_messages();

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("UPR Proxy");
            ui.label("Proxy local para la red de la Universidad de Pinar del Río.");
            ui.add_space(8.0);

            egui::Grid::new("configuracion")
                .num_columns(2)
                .spacing([10.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Usuario");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.user)
                            .hint_text("usuario del portal")
                            .desired_width(260.0),
                    );
                    ui.end_row();

                    ui.label("Contraseña");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.password)
                            .password(true)
                            .desired_width(260.0),
                    );
                    ui.end_row();

                    ui.label("Proxy UPR");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.upstream_host)
                                .desired_width(200.0),
                        );
                        ui.label(":");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.upstream_port).desired_width(60.0),
                        );
                    });
                    ui.end_row();
                });

            ui.add_space(4.0);
            ui.checkbox(
                &mut self.use_system_proxy,
                "Configurar el proxy del sistema al iniciar",
            );
            ui.add_space(8.0);

            let running = self.server.is_some();
            let idle = self.busy.is_none();

            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(!running && idle, egui::Button::new("Iniciar"))
                    .clicked()
                {
                    self.start();
                }

                if ui
                    .add_enabled(running, egui::Button::new("Detener"))
                    .clicked()
                {
                    self.stop();
                }

                if ui.add_enabled(idle, egui::Button::new("Probar")).clicked() {
                    self.probe();
                }

                if ui
                    .add_enabled(idle && !running, egui::Button::new("Login portal"))
                    .clicked()
                {
                    self.portal_login();
                }

                if ui
                    .add_enabled(idle, egui::Button::new("Guardar credenciales"))
                    .clicked()
                {
                    self.save_credentials();
                }
            });

            ui.add_space(8.0);
            ui.separator();

            if let Some(what) = self.busy {
                ui.label(egui::RichText::new(what).italics());
            }

            let color = if self.status_is_error {
                egui::Color32::from_rgb(200, 60, 60)
            } else {
                egui::Color32::from_rgb(40, 140, 70)
            };
            ui.colored_label(color, &self.status);

            ui.add_space(6.0);
            ui.label("También puedes usar:");
            ui.monospace("curl -x http://127.0.0.1:8081 https://example.com");
        });

        if self.busy.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if let Some(server) = self.server.take() {
            self.runtime.block_on(server.shutdown());
        }

        if self.system_proxy_on {
            let _ = sysproxy::disable();
        }
    }
}
