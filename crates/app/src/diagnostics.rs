//! Reporte de diagnóstico de escritorio, sanitizado y exportable a archivo.
//!
//! El reporte no incluye usuario, contraseña, tokens ni credenciales. Los
//! campos que podrían contener datos libres (estado y registro) pasan por el
//! redactor; el resultado final se redacta otra vez como defensa adicional.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use upr_proxy_core::redact::{PLACEHOLDER, Redactor, redact_sensitive};

use crate::AppCore;

/// Datos no secretos que resumen el estado de la aplicación.
#[derive(Debug, Clone)]
pub struct DiagnosticFacts {
    pub generated_at: SystemTime,
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub running: bool,
    pub busy: Option<String>,
    pub tone: String,
    pub status: String,
    pub status_is_error: bool,
    pub use_system_proxy: bool,
    pub system_proxy_on: bool,
    pub transparent_proxy: bool,
    pub portal_on_start: bool,
    pub autostart: bool,
    pub close_to_tray: bool,
    pub light_mode: bool,
    pub reduce_motion: bool,
    pub upstream_host: String,
    pub upstream_port: String,
    pub local_addr: Option<String>,
    pub connections: u64,
    pub active: u64,
    pub bytes_up: u64,
    pub bytes_down: u64,
    pub uptime: Duration,
}

impl DiagnosticFacts {
    /// Toma una instantánea del estado actual sin leer el llavero ni la red.
    pub fn from_core(core: &AppCore) -> Self {
        Self {
            generated_at: SystemTime::now(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            running: core.is_running(),
            busy: core.busy.map(str::to_string),
            tone: core.tone().title().to_string(),
            status: core.status.clone(),
            status_is_error: core.status_is_error,
            use_system_proxy: core.use_system_proxy,
            system_proxy_on: core.system_proxy_on,
            transparent_proxy: core.transparent_proxy,
            portal_on_start: core.portal_on_start,
            autostart: core.autostart,
            close_to_tray: core.close_to_tray,
            light_mode: core.light_mode,
            reduce_motion: core.reduce_motion,
            upstream_host: core.upstream_host.clone(),
            upstream_port: core.upstream_port.clone(),
            local_addr: core.local_addr().map(|address| address.to_string()),
            connections: core.stats.connections,
            active: core.stats.active,
            bytes_up: core.stats.bytes_up,
            bytes_down: core.stats.bytes_down,
            uptime: core.stats.uptime,
        }
    }
}

/// Genera el texto del diagnóstico con el registro ya redactado.
pub fn render_report(
    facts: &DiagnosticFacts,
    logs: &[String],
    username: &str,
    password: &str,
) -> String {
    let redactor = Redactor::for_credentials(username, password);
    let mut report = String::new();

    report.push_str("UPR Proxy Desktop — Reporte de diagnóstico\n");
    report.push_str("==========================================\n");
    report.push_str(&format!(
        "Generado: {} UTC\n",
        format_utc(facts.generated_at, false)
    ));
    report.push_str(&format!(
        "Aplicación: UPR Proxy Desktop {} · {} / {}\n",
        facts.app_version, facts.os, facts.arch
    ));
    report.push_str(&format!(
        "Estado: {} ({})\n",
        facts.tone,
        if facts.status_is_error {
            "con error"
        } else {
            "normal"
        }
    ));
    if let Some(busy) = &facts.busy {
        report.push_str(&format!("Operación en curso: {busy}\n"));
    }
    report.push_str(&format!("Detalle: {}\n", facts.status));
    report.push_str(&format!(
        "Proxy local: {} · conexiones {} activas / {} totales · ↑ {} B · ↓ {} B · uptime {:.1} s\n",
        facts.local_addr.as_deref().unwrap_or("detenido"),
        facts.active,
        facts.connections,
        facts.bytes_up,
        facts.bytes_down,
        facts.uptime.as_secs_f64()
    ));
    report.push_str(&format!(
        "Servidor configurado: {}:{}\n",
        facts.upstream_host, facts.upstream_port
    ));
    report.push_str("Preferencias:\n");
    report.push_str(&format!(
        "  - proxy del sistema: {}\n",
        yes_no(facts.use_system_proxy)
    ));
    report.push_str(&format!(
        "  - proxy del sistema activo ahora: {}\n",
        yes_no(facts.system_proxy_on)
    ));
    report.push_str(&format!(
        "  - captura transparente: {}\n",
        yes_no(facts.transparent_proxy)
    ));
    report.push_str(&format!(
        "  - portal al iniciar: {}\n",
        yes_no(facts.portal_on_start)
    ));
    report.push_str(&format!(
        "  - arranque automático: {}\n",
        yes_no(facts.autostart)
    ));
    report.push_str(&format!(
        "  - cerrar a bandeja: {}\n",
        yes_no(facts.close_to_tray)
    ));
    report.push_str(&format!("  - tema claro: {}\n", yes_no(facts.light_mode)));
    report.push_str(&format!(
        "  - reducir movimiento: {}\n",
        yes_no(facts.reduce_motion)
    ));
    report.push_str(&format!(
        "\nPrivacidad: usuario, contraseña, tokens y secretos se sustituyen por {PLACEHOLDER}.\n"
    ));
    report.push_str("Este archivo puede contener nombres de servidores y destinos de red.\n\n");
    report.push_str(&format!(
        "Registro de la sesión ({} líneas, sanitizado)\n",
        logs.len()
    ));
    report.push_str("----------------------------------------------------------\n");
    for line in logs {
        report.push_str(&redactor.sanitize(line));
        report.push('\n');
    }
    report.push_str("----------------------------------------------------------\n");
    report.push_str("Fin del reporte\n");

    redactor.sanitize(&report)
}

impl AppCore {
    /// Instantánea de estado para el reporte de diagnóstico.
    pub fn diagnostic_facts(&self) -> DiagnosticFacts {
        DiagnosticFacts::from_core(self)
    }

    /// Genera el reporte de diagnóstico sanitizado de la sesión actual.
    pub fn diagnostic_report(&self, logs: &[String]) -> String {
        render_report(&self.diagnostic_facts(), logs, &self.user, &self.password)
    }

    /// Sanitiza líneas de registro antes de mostrarlas, copiarlas o exportarlas.
    pub fn sanitize_logs(&self, logs: &[String]) -> Vec<String> {
        let redactor = Redactor::for_credentials(&self.user, &self.password);
        logs.iter().map(|line| redactor.sanitize(line)).collect()
    }

    /// Sanitiza un texto libre con las credenciales activas y patrones conocidos.
    pub fn sanitize_text(&self, text: &str) -> String {
        Redactor::for_credentials(&self.user, &self.password).sanitize(text)
    }
}

fn yes_no(value: bool) -> &'static str {
    if value { "sí" } else { "no" }
}

/// Directorio de exportación: `Downloads` o `Documents` del usuario, con
/// respaldo en el directorio de configuración.
pub fn export_directory() -> Option<PathBuf> {
    if let Some(home) = home_dir() {
        for candidate in ["Downloads", "Documents"] {
            let directory = home.join(candidate);
            if directory.is_dir() {
                return Some(directory.join("UPR Proxy"));
            }
        }
        return Some(home.join("UPR Proxy"));
    }
    upr_proxy_core::config_dir().map(|directory| directory.join("diagnosticos"))
}

/// Exporta el reporte a un archivo con nombre visible y devuelve su ruta.
pub fn export_report(directory: &Path, report: &str, stamp: &str) -> io::Result<PathBuf> {
    std::fs::create_dir_all(directory)?;
    let path = directory.join(format!("diagnostico-{stamp}.txt"));
    std::fs::write(&path, redact_sensitive(report))?;
    Ok(path)
}

/// Exporta el reporte al directorio del usuario y devuelve la ruta final.
pub fn export_to_default(report: &str) -> Result<PathBuf, String> {
    let directory = export_directory().ok_or_else(|| {
        "no se encontró una carpeta de Descargas, Documentos o configuración".to_string()
    })?;
    let stamp = format_utc(SystemTime::now(), true);
    export_report(&directory, report, &stamp).map_err(|error| error.to_string())
}

#[cfg(unix)]
fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

#[cfg(target_os = "windows")]
fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

#[cfg(not(any(unix, target_os = "windows")))]
fn home_dir() -> Option<PathBuf> {
    None
}

/// Fecha UTC en formato legible o compacto para el nombre del archivo.
pub fn format_utc(time: SystemTime, compact: bool) -> String {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let days = (seconds / 86_400) as i64;
    let rem = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;
    if compact {
        format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}")
    } else {
        format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
    }
}

/// Convierte días desde 1970-01-01 a año, mes y día del calendario gregoriano.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    let year = year + if month <= 2 { 1 } else { 0 };
    (year, month as u32, day as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_facts() -> DiagnosticFacts {
        DiagnosticFacts {
            generated_at: SystemTime::UNIX_EPOCH,
            app_version: "1.2.0".to_string(),
            os: "macos".to_string(),
            arch: "aarch64".to_string(),
            running: true,
            busy: None,
            tone: "Conectado".to_string(),
            status: "Proxy local activo y listo.".to_string(),
            status_is_error: false,
            use_system_proxy: true,
            system_proxy_on: true,
            transparent_proxy: false,
            portal_on_start: true,
            autostart: false,
            close_to_tray: true,
            light_mode: false,
            reduce_motion: true,
            upstream_host: "proxy.upr.edu.cu".to_string(),
            upstream_port: "8080".to_string(),
            local_addr: Some("127.0.0.1:8081".to_string()),
            connections: 12,
            active: 2,
            bytes_up: 1_024,
            bytes_down: 4_096,
            uptime: Duration::from_secs(65),
        }
    }

    #[test]
    fn formato_utc_conocido() {
        let time = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        assert_eq!(format_utc(time, false), "2023-11-14 22:13:20");
        assert_eq!(format_utc(time, true), "20231114-221320");
        assert_eq!(
            format_utc(SystemTime::UNIX_EPOCH, false),
            "1970-01-01 00:00:00"
        );
    }

    #[test]
    fn reporte_omite_credenciales_y_redacta_logs() {
        let facts = sample_facts();
        let logs = vec![
            "usuario=alumno contraseña=s3cr3t en http://alumno:s3cr3t@proxy.upr.edu.cu".to_string(),
            "Authorization: Basic YWx1bW5vOnMzY3IzdA==".to_string(),
            "fallo de sesión para alumno con s3cr3t".to_string(),
            "el proxy local está activo".to_string(),
        ];

        let report = render_report(&facts, &logs, "alumno", "s3cr3t");

        for secret in ["s3cr3t", "alumno", "YWx1bW5v"] {
            assert!(
                !report.contains(secret),
                "el reporte filtró {secret}:\n{report}"
            );
        }
        assert!(report.contains("el proxy local está activo"));
        assert!(report.contains("UPR Proxy Desktop 1.2.0"));
        assert!(report.contains(PLACEHOLDER));
        assert!(report.contains("proxy.upr.edu.cu:8080"));
        assert!(report.contains("reducir movimiento: sí"));
    }

    #[test]
    fn exportacion_escribe_archivo_con_nombre_visible() {
        let base = std::env::temp_dir().join(format!(
            "upr-proxy-diagnostico-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let path = export_report(&base, "contenido de prueba", "20261225-120000")
            .expect("debe escribir el reporte");
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("diagnostico-20261225-120000.txt")
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "contenido de prueba"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
