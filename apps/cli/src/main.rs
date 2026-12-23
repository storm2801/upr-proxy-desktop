use std::net::SocketAddr;
use std::process::ExitCode;
use std::time::Duration;

use clap::Parser;
use tracing_subscriber::EnvFilter;
use upr_proxy_core::{
    Config, Credentials, DEFAULT_UPSTREAM_HOST, DEFAULT_UPSTREAM_PORT, FALLBACK_HOST, ProbeStatus,
    ProxyServer, autostart, creds, network, portal, probe,
};

/// Códigos de salida.
const EXIT_OK: u8 = 0;
const EXIT_FAILURE: u8 = 1;
const EXIT_USAGE: u8 = 2;
const EXIT_AUTH: u8 = 3;
const EXIT_UNREACHABLE: u8 = 4;

#[derive(Debug, Parser)]
#[command(
    name = "upr-proxy-cli",
    about = "Proxy local de UPR Proxy Desktop (modo sin interfaz)",
    version
)]
struct Args {
    /// Dirección local donde escucha el proxy.
    #[arg(long, default_value = "127.0.0.1:8081")]
    listen: SocketAddr,

    /// Host del proxy de la UPR.
    #[arg(long, default_value = DEFAULT_UPSTREAM_HOST)]
    upstream_host: String,

    /// Puerto del proxy de la UPR.
    #[arg(long, default_value_t = DEFAULT_UPSTREAM_PORT)]
    upstream_port: u16,

    /// Usuario del portal de la UPR.
    #[arg(long, env = "UPR_PROXY_USER")]
    user: Option<String>,

    /// Contraseña del portal de la UPR.
    #[arg(long, env = "UPR_PROXY_PASSWORD", hide_env_values = true)]
    password: Option<String>,

    /// Guarda las credenciales en el llavero del sistema.
    #[arg(long)]
    save_credentials: bool,

    /// Borra las credenciales guardadas y sale.
    #[arg(long)]
    forget_credentials: bool,

    /// Prueba el proxy, informa el resultado y sale.
    #[arg(long)]
    test: bool,

    /// Intenta iniciar sesión en el portal cautivo antes de arrancar.
    #[arg(long)]
    portal_login: bool,

    /// Muestra o cambia el arranque automático al iniciar sesión y sale.
    #[arg(long, value_enum, value_name = "accion")]
    autostart: Option<AutostartAction>,

    /// Diagnóstico paso a paso: red, DNS, TCP, proxy y credenciales.
    #[arg(long)]
    diagnose: bool,

    /// Imprime las variables de proxy para la terminal y sale.
    ///
    /// Con `sh` el resultado se carga con `eval "$(upr-proxy-cli --env)"`.
    #[arg(
        long,
        value_enum,
        value_name = "shell",
        num_args = 0..=1,
        default_missing_value = "sh"
    )]
    env: Option<EnvShell>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum EnvShell {
    Sh,
    Fish,
    Powershell,
    Cmd,
}

/// Variables de proxy para la terminal, en la sintaxis de cada shell.
fn env_lines(listen: SocketAddr, shell: EnvShell) -> Vec<String> {
    let proxy = format!("http://{listen}");
    let no_proxy = "localhost,127.0.0.1,::1";
    let vars = [
        ("HTTP_PROXY", proxy.as_str()),
        ("HTTPS_PROXY", proxy.as_str()),
        ("ALL_PROXY", proxy.as_str()),
        ("NO_PROXY", no_proxy),
        ("http_proxy", proxy.as_str()),
        ("https_proxy", proxy.as_str()),
        ("all_proxy", proxy.as_str()),
        ("no_proxy", no_proxy),
    ];

    vars.into_iter()
        .map(|(name, value)| match shell {
            EnvShell::Sh => format!("export {name}=\"{value}\""),
            EnvShell::Fish => format!("set -gx {name} \"{value}\""),
            EnvShell::Powershell => format!("$env:{name} = \"{value}\""),
            EnvShell::Cmd => format!("set {name}={value}"),
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum AutostartAction {
    On,
    Off,
    Status,
}

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let args = Args::parse();

    if let Some(shell) = args.env {
        for line in env_lines(args.listen, shell) {
            println!("{line}");
        }
        return ExitCode::from(EXIT_OK);
    }

    if let Some(action) = args.autostart {
        return run_autostart(action);
    }

    if args.forget_credentials {
        return match creds::clear() {
            Ok(()) => {
                println!("Credenciales borradas del llavero.");
                ExitCode::from(EXIT_OK)
            }
            Err(error) => {
                eprintln!("No se pudieron borrar las credenciales: {error}");
                ExitCode::from(EXIT_FAILURE)
            }
        };
    }

    let credentials = match (args.user, args.password) {
        (Some(user), Some(password)) => Some(Credentials::new(user, password)),
        (None, None) => match creds::load() {
            Ok(credentials) => credentials,
            Err(error) => {
                eprintln!("No se pudieron leer las credenciales guardadas: {error}");
                None
            }
        },
        _ => {
            eprintln!(
                "Faltan credenciales: pasa --user y --password juntos, o define UPR_PROXY_USER y UPR_PROXY_PASSWORD."
            );
            return ExitCode::from(EXIT_USAGE);
        }
    };

    if args.save_credentials {
        let Some(credentials) = credentials.as_ref() else {
            eprintln!("No hay credenciales que guardar.");
            return ExitCode::from(EXIT_USAGE);
        };
        match creds::save(credentials) {
            Ok(()) => println!("Credenciales guardadas en el llavero del sistema."),
            Err(error) => {
                eprintln!("No se pudieron guardar las credenciales: {error}");
                return ExitCode::from(EXIT_FAILURE);
            }
        }
    }

    if credentials.is_none() {
        eprintln!("Aviso: sin credenciales. El proxy UPR responderá 407 y no habrá conexión.");
    }

    let config = Config {
        listen: args.listen,
        upstream_host: args.upstream_host,
        upstream_port: args.upstream_port,
        credentials,
    };

    if args.test {
        return run_test(&config).await;
    }

    if args.diagnose {
        return run_diagnose(&config).await;
    }

    if args.portal_login {
        match network::is_on_upr_network() {
            Ok(true) => {}
            Ok(false) => {
                eprintln!("No pareces estar en la red de la UPR (10.2.x.x).");
                return ExitCode::from(EXIT_UNREACHABLE);
            }
            Err(error) => eprintln!("No se pudo comprobar la red local: {error}"),
        }

        let outcome = portal::ensure_access(&config, Duration::from_secs(15)).await;
        println!("{}", outcome.message);
        if !outcome.ok {
            let code = if outcome.auth_rejected {
                EXIT_AUTH
            } else {
                EXIT_FAILURE
            };
            return ExitCode::from(code);
        }
    }

    let server = match ProxyServer::new(config).start().await {
        Ok(server) => server,
        Err(error) => {
            eprintln!("No se pudo arrancar el proxy: {error}");
            return ExitCode::from(EXIT_FAILURE);
        }
    };

    println!(
        "UPR Proxy escuchando en http://{}\nPrueba: curl -x http://{} https://example.com",
        server.local_addr(),
        server.local_addr()
    );

    if let Err(error) = tokio::signal::ctrl_c().await {
        eprintln!("No se pudo esperar la señal de salida: {error}");
    }

    server.shutdown().await;
    ExitCode::from(EXIT_OK)
}

async fn run_test(config: &Config) -> ExitCode {
    let result = probe::check(config).await;
    println!("{}", result.message);

    match result.status {
        ProbeStatus::Ok => ExitCode::from(EXIT_OK),
        ProbeStatus::AuthFailed => ExitCode::from(EXIT_AUTH),
        ProbeStatus::Unreachable | ProbeStatus::Rejected => ExitCode::from(EXIT_UNREACHABLE),
        ProbeStatus::Error => ExitCode::from(EXIT_FAILURE),
    }
}

fn run_autostart(action: AutostartAction) -> ExitCode {
    let result = match action {
        AutostartAction::Status => autostart::is_enabled().map(|enabled| {
            println!(
                "Arranque automático: {}.",
                if enabled { "activado" } else { "desactivado" }
            );
        }),
        AutostartAction::On => autostart::enable().map(|()| {
            println!("Arranque automático activado.");
        }),
        AutostartAction::Off => autostart::disable().map(|()| {
            println!("Arranque automático desactivado.");
        }),
    };

    match result {
        Ok(()) => ExitCode::from(EXIT_OK),
        Err(error) => {
            eprintln!("No se pudo cambiar el arranque automático: {error}");
            ExitCode::from(EXIT_FAILURE)
        }
    }
}

/// Diagnóstico pensado para el día de la validación en el campus.
async fn run_diagnose(config: &Config) -> ExitCode {
    println!("Diagnóstico de UPR Proxy\n");

    println!(
        "1. Red de la UPR (10.2.0.0/16): {}",
        match network::is_on_upr_network() {
            Ok(true) => "sí",
            Ok(false) => "no",
            Err(_) => "no se pudo comprobar",
        }
    );

    println!(
        "2. Credenciales: {}",
        if config.credentials.is_some() {
            "configuradas"
        } else {
            "no configuradas"
        }
    );

    let mut hosts = vec![("principal", config.upstream_host.as_str())];
    if config.upstream_host != FALLBACK_HOST {
        hosts.push(("respaldo", FALLBACK_HOST));
    }

    let mut tcp_ok = false;
    for (label, host) in hosts {
        let lookup = tokio::time::timeout(
            Duration::from_secs(5),
            tokio::net::lookup_host((host, config.upstream_port)),
        )
        .await;

        let addrs = match lookup {
            Ok(Ok(addrs)) => addrs.map(|addr| addr.ip()).collect::<Vec<_>>(),
            Ok(Err(error)) => {
                println!("3. DNS {label} ({host}): error: {error}");
                continue;
            }
            Err(_) => {
                println!("3. DNS {label} ({host}): tiempo agotado");
                continue;
            }
        };

        if addrs.is_empty() {
            println!("3. DNS {label} ({host}): sin direcciones");
            continue;
        }

        let list = addrs
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        println!("3. DNS {label} ({host}): {list}");

        for ip in addrs.iter().take(3) {
            let connected = tokio::time::timeout(
                Duration::from_secs(4),
                tokio::net::TcpStream::connect((*ip, config.upstream_port)),
            )
            .await
            .map(|result| result.is_ok())
            .unwrap_or(false);

            println!(
                "4. TCP {ip}:{}: {}",
                config.upstream_port,
                if connected {
                    "abierto"
                } else {
                    "sin respuesta"
                }
            );
            tcp_ok |= connected;
        }
    }

    let result = probe::check(config).await;
    println!("5. Proxy (CONNECT + Basic): {}", result.message);

    if !tcp_ok {
        println!(
            "\nSugerencia: no hay ruta al proxy. Comprueba que estás en la WiFi de la UPR o conecta el cable."
        );
    } else if result.status == ProbeStatus::AuthFailed {
        println!(
            "\nSugerencia: la red llega al proxy, pero el usuario o la contraseña no son válidos."
        );
    }

    match result.status {
        ProbeStatus::Ok => ExitCode::from(EXIT_OK),
        ProbeStatus::AuthFailed => ExitCode::from(EXIT_AUTH),
        ProbeStatus::Unreachable | ProbeStatus::Rejected => ExitCode::from(EXIT_UNREACHABLE),
        ProbeStatus::Error => ExitCode::from(EXIT_FAILURE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_sh_exports() {
        let listen: SocketAddr = "127.0.0.1:8081".parse().unwrap();
        let lines = env_lines(listen, EnvShell::Sh);

        assert!(lines.contains(&"export HTTP_PROXY=\"http://127.0.0.1:8081\"".to_string()));
        assert!(lines.contains(&"export HTTPS_PROXY=\"http://127.0.0.1:8081\"".to_string()));
        assert!(lines.contains(&"export ALL_PROXY=\"http://127.0.0.1:8081\"".to_string()));
        assert!(lines.contains(&"export http_proxy=\"http://127.0.0.1:8081\"".to_string()));
        assert!(lines.contains(&"export NO_PROXY=\"localhost,127.0.0.1,::1\"".to_string()));
    }

    #[test]
    fn prints_windows_and_fish_syntax() {
        let listen: SocketAddr = "127.0.0.1:8081".parse().unwrap();

        let fish = env_lines(listen, EnvShell::Fish);
        assert!(fish.contains(&"set -gx HTTPS_PROXY \"http://127.0.0.1:8081\"".to_string()));

        let powershell = env_lines(listen, EnvShell::Powershell);
        assert!(powershell.contains(&"$env:HTTPS_PROXY = \"http://127.0.0.1:8081\"".to_string()));

        let cmd = env_lines(listen, EnvShell::Cmd);
        assert!(cmd.contains(&"set HTTPS_PROXY=http://127.0.0.1:8081".to_string()));
    }
}
