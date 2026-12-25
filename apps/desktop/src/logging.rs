//! Registro en consola y en memoria para la ventana.
//!
//! La ventana no siempre tiene consola a la vista (doble clic en Finder, menú
//! Inicio en Windows), así que el registro se duplica en un búfer circular que
//! la interfaz puede mostrar sin salir de la app. No se escribe ningún archivo
//! de registro: cada ejecución empieza limpia y nada se acumula en disco.

use std::collections::VecDeque;
use std::io::{self, Write};
use std::sync::{Arc, Mutex, OnceLock};

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;
use upr_proxy_core::redact::redact_sensitive;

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
    // La ayuda de la app documenta `UPR_PROXY_LOG`; `RUST_LOG` sigue valiendo
    // por compatibilidad con la convención de tracing.
    let filter = std::env::var("UPR_PROXY_LOG")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .and_then(|value| EnvFilter::try_new(value).ok())
        .or_else(|| EnvFilter::try_from_default_env().ok())
        .unwrap_or_else(|| EnvFilter::new("info"));

    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        // El visor es texto plano: nada de códigos de color.
        .with_ansi(false)
        .with_writer(MemoryWriter)
        .try_init();
}

/// Escribe a la vez en la salida de error y en el búfer en memoria.
#[derive(Clone, Copy)]
struct MemoryWriter;

impl<'a> MakeWriter<'a> for MemoryWriter {
    type Writer = MemoryWriterGuard<'a>;

    fn make_writer(&'a self) -> Self::Writer {
        MemoryWriterGuard {
            stderr: io::stderr(),
            buffer: buffer(),
        }
    }
}

struct MemoryWriterGuard<'a> {
    stderr: io::Stderr,
    buffer: &'a Arc<Mutex<LogBuffer>>,
}

impl Write for MemoryWriterGuard<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        // Se redactan patrones sensibles antes de escribir a consola o al
        // búfer: el visor, la copia y el diagnóstico leen el mismo texto.
        if let Ok(text) = std::str::from_utf8(bytes) {
            let safe = redact_sensitive(text);
            let _ = self.stderr.write_all(safe.as_bytes());
            let mut guard = self
                .buffer
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.push_chunk(&safe);
        } else {
            // La consola es opcional: si no existe, el registro sigue en memoria.
            let _ = self.stderr.write_all(bytes);
        }

        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let _ = self.stderr.flush();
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
