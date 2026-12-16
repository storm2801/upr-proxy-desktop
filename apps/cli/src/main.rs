use std::net::SocketAddr;
use std::process::ExitCode;

use clap::Parser;
use tracing_subscriber::EnvFilter;
use upr_proxy_core::{
    Config, Credentials, DEFAULT_UPSTREAM_HOST, DEFAULT_UPSTREAM_PORT, ProxyServer,
};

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
}

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let args = Args::parse();

    let credentials = match (args.user, args.password) {
        (Some(user), Some(password)) => Some(Credentials::new(user, password)),
        (None, None) => None,
        _ => {
            eprintln!(
                "Faltan credenciales: pasa --user y --password juntos, o define UPR_PROXY_USER y UPR_PROXY_PASSWORD."
            );
            return ExitCode::from(2);
        }
    };

    if credentials.is_none() {
        eprintln!("Aviso: sin credenciales. El proxy UPR responderá 407 y no habrá conexión.");
    }

    let config = Config {
        listen: args.listen,
        upstream_host: args.upstream_host,
        upstream_port: args.upstream_port,
        credentials,
    };

    let server = match ProxyServer::new(config).start().await {
        Ok(server) => server,
        Err(error) => {
            eprintln!("No se pudo arrancar el proxy: {error}");
            return ExitCode::from(1);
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
    ExitCode::SUCCESS
}
