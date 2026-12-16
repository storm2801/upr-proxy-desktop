//! Registro en consola y en un archivo del sistema.
//!
//! La ventana no siempre tiene consola a la vista (doble clic en Finder, menú
//! Inicio en Windows), así que el registro se duplica en un archivo dentro del
//! directorio de datos del usuario. Al pasar de 1 MB se reinicia al arrancar,
//! para no crecer sin límite.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;

/// Tamaño a partir del cual el archivo de registro se reinicia al arrancar.
const MAX_LOG_BYTES: u64 = 1024 * 1024;

/// Directorio y nombre del archivo de registro.
pub const LOG_FILE: &str = "upr-proxy-desktop.log";

/// Instala el registro. Se llama una sola vez, al principio de `main`.
pub fn init() {
    let file = open_log_file();
    if file.is_none() {
        eprintln!("Aviso: no se pudo abrir el archivo de registro; solo consola.");
    }

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(Tee::new(file))
        .try_init();
}

/// Ruta del archivo de registro, si el sistema expone un directorio.
pub fn log_path() -> Option<std::path::PathBuf> {
    Some(upr_proxy_core::log_dir()?.join(LOG_FILE))
}

fn open_log_file() -> Option<File> {
    let path = log_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ok()?;
    }
    reset_if_too_big(&path);

    OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .ok()
}

fn reset_if_too_big(path: &Path) {
    let too_big = std::fs::metadata(path)
        .map(|meta| meta.len() > MAX_LOG_BYTES)
        .unwrap_or(false);

    if too_big {
        let _ = std::fs::remove_file(path);
    }
}

/// Escribe a la vez en la salida de error y en el archivo.
#[derive(Clone)]
struct Tee {
    file: Option<Arc<Mutex<File>>>,
}

impl Tee {
    fn new(file: Option<File>) -> Self {
        Self {
            file: file.map(|file| Arc::new(Mutex::new(file))),
        }
    }
}

impl<'a> MakeWriter<'a> for Tee {
    type Writer = TeeWriter<'a>;

    fn make_writer(&'a self) -> Self::Writer {
        TeeWriter {
            stderr: io::stderr(),
            file: self
                .file
                .as_ref()
                .map(|file| file.lock().unwrap_or_else(|poison| poison.into_inner())),
        }
    }
}

struct TeeWriter<'a> {
    stderr: io::Stderr,
    file: Option<MutexGuard<'a, File>>,
}

impl Write for TeeWriter<'_> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        // La consola es opcional: si no existe, el registro sigue en el archivo.
        let _ = self.stderr.write_all(buffer);

        match self.file.as_mut() {
            Some(file) => {
                file.write_all(buffer)?;
                Ok(buffer.len())
            }
            None => Ok(buffer.len()),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        let _ = self.stderr.flush();
        if let Some(file) = self.file.as_mut() {
            file.flush()?;
        }
        Ok(())
    }
}
