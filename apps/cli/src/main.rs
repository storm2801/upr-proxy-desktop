use std::net::SocketAddr;
use std::process::ExitCode;
use std::time::Duration;

use clap::Parser;
use tracing_subscriber::EnvFilter;
use upr_proxy_core::{
    Config, Credentials, DEFAULT_UPSTREAM_HOST, DEFAULT_UPSTREAM_PORT, ProbeStatus, ProxyServer,
    creds, network, portal, probe,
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
}

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let args = Args::parse();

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
