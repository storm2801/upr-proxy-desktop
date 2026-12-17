//! Registro en consola, en un archivo del sistema y en memoria para la ventana.
//!
//! La ventana no siempre tiene consola a la vista (doble clic en Finder, menú
//! Inicio en Windows), así que el registro se duplica en un archivo dentro del
//! directorio de datos del usuario y en un búfer circular que la interfaz puede
//! mostrar sin salir de la app. Al pasar de 1 MB se reinicia al arrancar, para
//! no crecer sin límite.

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;

/// Tamaño a partir del cual el archivo de registro se reinicia al arrancar.
const MAX_LOG_BYTES: u64 = 1024 * 1024;

/// Directorio y nombre del archivo de registro.
pub const LOG_FILE: &str = "upr-proxy-desktop.log";

/// Líneas recientes que se conservan en memoria para el visor de la app.
const MAX_BUFFER_LINES: usize = 600;

/// Líneas visibles con el botón «Registro» de la interfaz.
static BUFFER: OnceLock<Arc<Mutex<LogBuffer>>> = OnceLock::new();

#[derive(Default)]
struct LogBuffer {
    pending: String,
    lines: VecDeque<String>,
}

impl LogBuffer {
    fn push_chunk(&mut self, chunk: &str) {
        self.pending.push_str(chunk);

        while let Some(index) = self.pending.find('\n') {
            let line = self.pending[..index].trim_end_matches('\r').to_owned();
            self.pending.drain(..=index);
            if line.is_empty() {
                continue;
            }
            if self.lines.len() == MAX_BUFFER_LINES {
                self.lines.pop_front();
            }
            self.lines.push_back(line);
        }

        // Un aviso sin salto de línea no debe crecer sin control.
        if self.pending.len() > 8 * 1024 {
            let line = std::mem::take(&mut self.pending);
            if self.lines.len() == MAX_BUFFER_LINES {
                self.lines.pop_front();
            }
            self.lines.push_back(line);
        }
    }
}

fn buffer() -> &'static Arc<Mutex<LogBuffer>> {
    BUFFER.get_or_init(|| Arc::new(Mutex::new(LogBuffer::default())))
}

/// Copia de las líneas de registro de esta ejecución, de la más antigua a la
/// más reciente.
pub fn snapshot() -> Vec<String> {
    let guard = buffer().lock().unwrap_or_else(|poison| poison.into_inner());
    guard.lines.iter().cloned().collect()
}

/// Instala el registro. Se llama una sola vez, al principio de `main`.
pub fn init() {
    let file = open_log_file();
    if file.is_none() {
        eprintln!("Aviso: no se pudo abrir el archivo de registro; solo consola.");
    }

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        // El archivo y el visor son texto plano: nada de códigos de color.
        .with_ansi(false)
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

/// Escribe a la vez en la salida de error, en el archivo y en el búfer.
#[derive(Clone)]
struct Tee {
    file: Option<Arc<Mutex<File>>>,
    buffer: Arc<Mutex<LogBuffer>>,
}

impl Tee {
    fn new(file: Option<File>) -> Self {
        Self {
            file: file.map(|file| Arc::new(Mutex::new(file))),
            buffer: Arc::clone(buffer()),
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
            buffer: &self.buffer,
        }
    }
}

struct TeeWriter<'a> {
    stderr: io::Stderr,
    file: Option<MutexGuard<'a, File>>,
    buffer: &'a Arc<Mutex<LogBuffer>>,
}

impl Write for TeeWriter<'_> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        // La consola es opcional: si no existe, el registro sigue en el archivo.
        let _ = self.stderr.write_all(buffer);

        if let Ok(text) = std::str::from_utf8(buffer) {
            let mut guard = self
                .buffer
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.push_chunk(text);
        }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_splits_lines_and_keeps_the_newest() {
        let mut log = LogBuffer::default();
        log.push_chunk("primera\nseg");
        log.push_chunk("unda\r\ntercera\n");
        let lines: Vec<&str> = log.lines.iter().map(String::as_str).collect();
        assert_eq!(lines, ["primera", "segunda", "tercera"]);
    }

    #[test]
    fn buffer_is_bounded() {
        let mut log = LogBuffer::default();
        for index in 0..(MAX_BUFFER_LINES + 5) {
            log.push_chunk(&format!("linea {index}\n"));
        }
        assert_eq!(log.lines.len(), MAX_BUFFER_LINES);
        assert_eq!(log.lines.front().map(String::as_str), Some("linea 5"));
    }
}
