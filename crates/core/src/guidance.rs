//! Alertas instructivas para el usuario.
//!
//! Cada fallo de conexión explica en lenguaje sencillo qué pasó y qué pasos
//! seguir. Los errores técnicos originales se escriben solo en el registro.

/// Une un resumen con una lista numerada de pasos.
pub fn with_steps(summary: &str, steps: &[&str]) -> String {
    let mut message = String::from(summary);
    message.push_str("\n\n");
    for (index, step) in steps.iter().enumerate() {
        if index > 0 {
            message.push('\n');
        }
        message.push_str(&(index + 1).to_string());
        message.push_str(". ");
        message.push_str(step);
    }
    message
}

/// Faltan usuario o contraseña en la configuración.
pub fn missing_credentials() -> String {
    with_steps(
        "Faltan tu usuario o contraseña de la UPR.",
        &[
            "Escríbelos en la tarjeta «Conexión».",
            "Pulsa «Guardar credenciales» si quieres conservarlos.",
            "Vuelve a pulsar «Conectar».",
        ],
    )
}

/// El proxy o el portal rechazaron las credenciales (407 o formulario con error).
pub fn credentials_rejected(source: &str) -> String {
    with_steps(
        &format!("{source} rechazó tu usuario o contraseña."),
        &[
            "Revisa que estén bien escritos (respeta mayúsculas y minúsculas).",
            "Usa la misma contraseña con la que entras al portal de la UPR.",
            "Corrígelos y pulsa «Conectar» otra vez.",
        ],
    )
}

/// No hay dirección de la red de la UPR en las interfaces locales.
pub fn not_on_upr_network() -> String {
    with_steps(
        "No estás conectado a la red de la UPR.",
        &[
            "Enciende el WiFi y elige la red de la UPR (o conecta el cable).",
            "Si estás fuera de la UPR, este proxy no funciona.",
            "Vuelve a pulsar «Conectar».",
        ],
    )
}

/// El proxy de la UPR no responde y el equipo sí está en la red de la UPR.
pub fn upr_proxy_unreachable() -> String {
    with_steps(
        "No se pudo llegar al proxy de la UPR.",
        &[
            "Comprueba que sigues conectado a la red de la UPR.",
            "Abre la «Intranet» e inicia sesión si te lo pide.",
            "Si tienes una VPN activa, desconéctala y pulsa «Conectar».",
        ],
    )
}

/// El proxy de la UPR tardó demasiado en contestar.
pub fn upr_proxy_timeout() -> String {
    with_steps(
        "El proxy de la UPR tardó demasiado en responder.",
        &[
            "Comprueba que el WiFi esté encendido y conectado a la red de la UPR.",
            "Abre la «Intranet» e inicia sesión si te lo pide.",
            "Si tienes una VPN activa, desconéctala y pulsa «Conectar».",
        ],
    )
}

/// El proxy de la UPR rechazó la conexión TCP (puerto cerrado o caído).
pub fn upr_proxy_refused() -> String {
    with_steps(
        "El proxy de la UPR rechazó la conexión.",
        &[
            "Revisa que el puerto sea 8080 (o el que te haya indicado la UPR).",
            "Espera unos segundos y pulsa «Conectar» otra vez.",
            "Si sigue fallando, prueba más tarde.",
        ],
    )
}

/// El proxy de la UPR respondió con un estado HTTP de error.
pub fn upr_proxy_http_error() -> String {
    with_steps(
        "El proxy de la UPR respondió con un error.",
        &[
            "Espera unos segundos y pulsa «Conectar» otra vez.",
            "Abre la «Intranet» e inicia sesión si te lo pide.",
            "Si sigue fallando, desconecta la VPN o prueba más tarde.",
        ],
    )
}

/// El proxy de la UPR devolvió una respuesta que no se esperaba.
pub fn upr_proxy_unexpected_response() -> String {
    with_steps(
        "El proxy de la UPR respondió de forma inesperada.",
        &[
            "Comprueba que estás conectado a la red de la UPR.",
            "Desactiva la VPN u otro proxy y prueba de nuevo.",
            "Vuelve a pulsar «Conectar».",
        ],
    )
}

/// El sistema operativo bloqueó la conexión (firewall o antivirus).
pub fn connection_blocked() -> String {
    with_steps(
        "El sistema bloqueó la conexión con el proxy.",
        &[
            "Revisa que el antivirus o el firewall no bloqueen UPR Proxy.",
            "Permite que la aplicación use la red.",
            "Vuelve a pulsar «Conectar».",
        ],
    )
}

/// No se pudo conectar con un proxy configurado que no es de la UPR.
pub fn custom_proxy_unreachable() -> String {
    with_steps(
        "No se pudo conectar con el proxy configurado.",
        &[
            "Comprueba que el equipo tenga conexión a internet.",
            "Revisa que la dirección y el puerto sean correctos.",
            "Vuelve a pulsar «Conectar».",
        ],
    )
}

/// El proxy configurado (no UPR) tardó demasiado en responder.
pub fn custom_proxy_timeout() -> String {
    with_steps(
        "El proxy configurado tardó demasiado en responder.",
        &[
            "Comprueba que el equipo tenga conexión a internet.",
            "Revisa que la dirección y el puerto sean correctos.",
            "Vuelve a pulsar «Conectar».",
        ],
    )
}

/// El proxy configurado (no UPR) no acepta conexiones.
pub fn custom_proxy_refused() -> String {
    with_steps(
        "El proxy configurado no acepta conexiones.",
        &[
            "Revisa que la dirección y el puerto sean correctos.",
            "Comprueba que el otro proxy esté encendido.",
            "Vuelve a pulsar «Conectar».",
        ],
    )
}

/// El proxy configurado (no UPR) respondió con un estado HTTP de error.
pub fn custom_proxy_http_error() -> String {
    with_steps(
        "El proxy configurado respondió con un error.",
        &[
            "Espera unos segundos y pulsa «Conectar» otra vez.",
            "Revisa que la dirección y el puerto sean correctos.",
            "Si sigue fallando, prueba más tarde.",
        ],
    )
}

/// El proxy configurado (no UPR) devolvió una respuesta inesperada.
pub fn custom_proxy_unexpected_response() -> String {
    with_steps(
        "El proxy configurado respondió de forma inesperada.",
        &[
            "Revisa que la dirección y el puerto sean correctos.",
            "Desactiva la VPN u otro proxy y prueba de nuevo.",
            "Vuelve a pulsar «Conectar».",
        ],
    )
}

/// No se pudo contactar con el portal cautivo de la UPR.
pub fn portal_unreachable() -> String {
    with_steps(
        "No se pudo contactar con el portal de la UPR.",
        &[
            "Comprueba que el WiFi esté conectado a la red de la UPR.",
            "Abre la «Intranet» e intenta iniciar sesión allí.",
            "Vuelve a pulsar «Conectar».",
        ],
    )
}

/// El portal cautivo de la UPR tardó demasiado en responder.
pub fn portal_timeout() -> String {
    with_steps(
        "El portal de la UPR tardó demasiado en responder.",
        &[
            "Comprueba que el WiFi esté conectado a la red de la UPR.",
            "Abre la «Intranet» e intenta iniciar sesión allí.",
            "Vuelve a pulsar «Conectar».",
        ],
    )
}

/// El portal cautivo devolvió un estado HTTP de error.
pub fn portal_http_error() -> String {
    with_steps(
        "El portal de la UPR devolvió un error.",
        &[
            "Espera unos segundos y vuelve a pulsar «Conectar».",
            "Abre la «Intranet» e intenta iniciar sesión allí.",
            "Si sigue fallando, prueba más tarde.",
        ],
    )
}

/// El portal volvió a mostrar el formulario sin confirmar la sesión.
pub fn portal_form_returned() -> String {
    with_steps(
        "El portal volvió a pedir el inicio de sesión.",
        &[
            "Revisa que tu usuario y contraseña sean correctos.",
            "Abre la «Intranet» e inicia sesión manualmente.",
            "Vuelve a pulsar «Conectar».",
        ],
    )
}

/// El portal no confirmó la sesión dentro del tiempo de espera.
pub fn portal_not_confirmed() -> String {
    with_steps(
        "El portal no confirmó el inicio de sesión.",
        &[
            "Abre la «Intranet» e inicia sesión manualmente.",
            "Comprueba que estás conectado a la red de la UPR.",
            "Vuelve a pulsar «Conectar».",
        ],
    )
}

/// No se pudo preparar el cliente HTTP del portal.
pub fn portal_client_failed() -> String {
    with_steps(
        "No se pudo preparar la conexión con el portal de la UPR.",
        &[
            "Cierra y vuelve a abrir UPR Proxy.",
            "Si sigue fallando, actualiza la aplicación.",
        ],
    )
}

/// El puerto del proxy UPR no es un número válido.
pub fn invalid_port() -> String {
    with_steps(
        "El puerto del proxy no es válido.",
        &[
            "Escribe un número entre 1 y 65535 (normalmente 8080).",
            "Vuelve a pulsar «Conectar».",
        ],
    )
}

/// Falta la dirección del proxy UPR.
pub fn missing_upstream_host() -> String {
    with_steps(
        "Falta la dirección del proxy de la UPR.",
        &[
            "Escribe proxy.upr.edu.cu en el campo «Servidor de la UPR».",
            "Vuelve a pulsar «Conectar».",
        ],
    )
}

/// El puerto local del proxy ya está ocupado.
pub fn local_port_in_use(port: u16) -> String {
    with_steps(
        &format!("El puerto local {port} ya está en uso."),
        &[
            "Cierra otra copia de UPR Proxy si está abierta.",
            "Reinicia el equipo o cierra el programa que use ese puerto.",
            "Vuelve a pulsar «Conectar».",
        ],
    )
}

/// El sistema no permitió abrir el puerto local.
pub fn local_proxy_blocked() -> String {
    with_steps(
        "El sistema no dejó abrir el proxy local.",
        &[
            "Revisa que el antivirus o el firewall no bloqueen UPR Proxy.",
            "Permite que la aplicación use la red local.",
            "Vuelve a pulsar «Conectar».",
        ],
    )
}

/// El puerto de la captura transparente en Linux ya está ocupado.
pub fn transparent_port_in_use(port: u16) -> String {
    with_steps(
        &format!("El puerto {port} de la captura de tráfico ya está en uso."),
        &[
            "Desactiva «Capturar tráfico de todas las apps» en Ajustes.",
            "Pulsa «Conectar» otra vez.",
            "Si sigue fallando, reinicia el equipo.",
        ],
    )
}

/// No se pudo iniciar el proxy local por un error inesperado.
pub fn local_proxy_start_failed() -> String {
    with_steps(
        "No se pudo iniciar el proxy local.",
        &[
            "Cierra UPR Proxy y vuelve a abrirlo.",
            "Si sigue fallando, reinicia el equipo.",
            "Vuelve a pulsar «Conectar».",
        ],
    )
}

/// No se pudo activar la captura transparente de tráfico.
pub fn capture_failed() -> String {
    with_steps(
        "El proxy local está activo, pero no se pudo activar la captura de tráfico.",
        &[
            "Vuelve a pulsar «Conectar» y acepta el aviso de permisos del sistema.",
            "Si cancelaste el aviso, pulsa «Desconectar» y prueba otra vez.",
            "Si sigue fallando, desactiva «Capturar tráfico de todas las apps» en Ajustes.",
        ],
    )
}

/// La captura transparente dejó de estar activa de forma inesperada.
pub fn capture_stopped(proxy_addr: Option<std::net::SocketAddr>) -> String {
    let summary = match proxy_addr {
        Some(addr) => format!(
            "El proxy local sigue activo en http://{addr}, pero la captura de tráfico se detuvo inesperadamente."
        ),
        None => "La captura de tráfico se detuvo inesperadamente.".to_string(),
    };
    with_steps(
        &summary,
        &[
            "Pulsa «Desconectar» y luego «Conectar».",
            "Acepta el aviso de permisos del sistema si aparece.",
            "Si falla otra vez, desactiva «Capturar tráfico de todas las apps» en Ajustes.",
        ],
    )
}

/// El proxy local arrancó pero el sistema no aceptó el cambio de proxy.
pub fn system_proxy_failed(local_addr: std::net::SocketAddr) -> String {
    with_steps(
        &format!(
            "El proxy local está activo en http://{local_addr}, pero no se pudo activar el proxy del sistema."
        ),
        &[
            "Revisa que la VPN o el antivirus no bloqueen los cambios de red.",
            "Desactiva y vuelve a activar «Usar proxy del sistema» en Ajustes.",
            "Pulsa «Desconectar» y luego «Conectar».",
        ],
    )
}

/// Al desconectar no se pudo quitar el proxy del sistema.
pub fn system_proxy_restore_failed() -> String {
    with_steps(
        "El proxy local se detuvo, pero no se pudo restaurar el proxy del sistema.",
        &[
            "Abre los ajustes de red del sistema.",
            "Desactiva el proxy manual (127.0.0.1:8081) si sigue activo.",
            "Vuelve a pulsar «Conectar».",
        ],
    )
}

/// Faltan credenciales al intentar guardarlas en el llavero.
pub fn credentials_not_entered() -> String {
    with_steps(
        "Escribe tu usuario y contraseña antes de guardarlos.",
        &[
            "Escríbelos en la tarjeta «Conexión».",
            "Pulsa «Guardar credenciales».",
        ],
    )
}

/// El llavero del sistema no aceptó las credenciales.
pub fn credentials_save_failed() -> String {
    with_steps(
        "No se pudieron guardar las credenciales en el llavero del sistema.",
        &[
            "Revisa que el llavero del sistema esté desbloqueado.",
            "Vuelve a pulsar «Guardar credenciales».",
        ],
    )
}

/// No se pudo cambiar el arranque automático.
pub fn autostart_failed() -> String {
    with_steps(
        "No se pudo cambiar el arranque automático.",
        &[
            "Revisa los permisos de la aplicación en los ajustes del sistema.",
            "Vuelve a intentarlo.",
        ],
    )
}

/// El sistema no pudo abrir el navegador para la intranet.
pub fn browser_failed() -> String {
    with_steps(
        "No se pudo abrir el navegador.",
        &[
            "Abre tu navegador y entra en http://intranet.upr.edu.cu.",
            "Si no tienes navegador instalado, instala uno y vuelve a intentarlo.",
        ],
    )
}

/// No se pudo comprobar si hay actualizaciones.
pub fn update_check_failed() -> String {
    with_steps(
        "No se pudo comprobar si hay actualizaciones.",
        &[
            "Comprueba que el equipo tenga conexión a internet.",
            "Vuelve a pulsar «Buscar actualizaciones».",
            "Si sigue fallando, prueba más tarde.",
        ],
    )
}

/// No se pudo descargar la actualización.
pub fn update_download_failed() -> String {
    with_steps(
        "No se pudo descargar la actualización.",
        &[
            "Comprueba que el equipo tenga conexión a internet.",
            "Pulsa «Reintentar».",
            "Si sigue fallando, descarga la versión desde la página de la versión.",
        ],
    )
}

/// No se pudo preparar la actualización.
pub fn update_prepare_failed() -> String {
    with_steps(
        "No se pudo preparar la actualización.",
        &[
            "Cierra UPR Proxy y vuelve a abrirlo.",
            "Pulsa «Buscar actualizaciones» e inténtalo otra vez.",
            "Si sigue fallando, descarga la versión desde la página de la versión.",
        ],
    )
}

/// No se pudo instalar la actualización.
pub fn update_install_failed() -> String {
    with_steps(
        "No se pudo instalar la actualización.",
        &[
            "Cierra UPR Proxy si sigue abierto.",
            "Pulsa «Reintentar».",
            "Si sigue fallando, descarga e instala la versión desde la página de la versión.",
        ],
    )
}

/// La actualización se instaló pero la app no se pudo relanzar sola.
pub fn update_restart_failed() -> String {
    with_steps(
        "La actualización se instaló, pero no se pudo reiniciar automáticamente.",
        &[
            "Cierra UPR Proxy.",
            "Ábrelo de nuevo; ya tendrás la versión nueva.",
        ],
    )
}

/// La actualización pendiente no llegó a aplicarse.
pub fn update_not_completed(pending: &str, current: &str) -> String {
    with_steps(
        &format!(
            "La actualización a la versión {pending} no se completó. Sigues en la versión {current}."
        ),
        &[
            "Pulsa «Más tarde» y vuelve a intentar actualizar desde «Acerca de».",
            "Si sigue fallando, descarga la versión nueva desde la página de la versión.",
        ],
    )
}

/// Ya hay otra instancia de la app con el control de la red.
pub fn another_instance_running() -> String {
    with_steps(
        "UPR Proxy ya está abierto en otra ventana.",
        &[
            "Usa la ventana que ya está abierta (mira también la bandeja del sistema).",
            "Si no la encuentras, ciérrala desde el administrador de tareas o el monitor de actividad.",
            "Vuelve a intentarlo.",
        ],
    )
}

/// Se restauró la red tras un cierre inesperado de la app.
pub fn recovered_after_crash() -> String {
    with_steps(
        "Se recuperó la configuración de red tras un cierre inesperado de UPR Proxy.",
        &[
            "El proxy del sistema y la captura de tráfico, si estaban activos, volvieron a su estado anterior.",
            "Pulsa «Conectar» para volver a usar la app.",
        ],
    )
}

/// Quedó algo pendiente de restaurar tras un cierre inesperado.
pub fn recovery_incomplete() -> String {
    with_steps(
        "UPR Proxy no pudo terminar de restaurar la red tras un cierre inesperado.",
        &[
            "Revisa que el proxy del sistema no apunte a 127.0.0.1:8081 en los ajustes de red.",
            "Si usas Linux, acepta el aviso de permisos la próxima vez que abras la app.",
            "Reinicia el equipo si la red sigue sin funcionar y vuelve a abrir UPR Proxy.",
        ],
    )
}

/// El diario de recuperación estaba corrupto y se apartó.
pub fn recovery_journal_corrupt() -> String {
    with_steps(
        "El registro de recuperación de UPR Proxy estaba dañado y se apartó.",
        &[
            "Si la red funciona con normalidad, pulsa «Conectar».",
            "Si el proxy del sistema sigue apuntando a 127.0.0.1:8081, desactívalo en los ajustes de red.",
            "Vuelve a abrir UPR Proxy si necesitas repetir la recuperación.",
        ],
    )
}

/// No se pudo guardar el diario de recuperación en la carpeta de configuración.
pub fn recovery_storage_failed() -> String {
    with_steps(
        "No se pudo guardar la copia de seguridad de la red de UPR Proxy.",
        &[
            "Revisa que la carpeta de configuración tenga espacio libre y permisos de escritura.",
            "Cierra UPR Proxy y vuelve a abrirlo.",
            "Si sigue fallando, no uses el proxy del sistema ni la captura de tráfico.",
        ],
    )
}

/// El supervisor perdió el proxy de la UPR y volverá a probar más tarde.
pub fn supervisor_proxy_failed(detail: &str, retry_secs: u64) -> String {
    format!(
        "{detail}\n\nUPR Proxy seguirá comprobando la conexión y reintentará automáticamente en {retry_secs} segundos. Si cambiaste de red, pulsa «Desconectar» y luego «Conectar»."
    )
}

/// La captura transparente se cayó y se reintentará con espera creciente.
pub fn supervisor_capture_failed(retry_secs: u64) -> String {
    with_steps(
        "La captura de tráfico de todas las apps no está activa.",
        &[
            "Acepta el aviso de permisos del sistema si aparece.",
            "La aplicación volverá a intentarlo automáticamente en unos segundos.",
            "Si no quieres capturar todas las apps, desactiva esa opción en Ajustes.",
        ],
    )
    .replace("unos segundos", &format!("{retry_secs} segundos"))
}

/// El proxy del sistema dejó de apuntar al proxy local y se reintentará.
pub fn supervisor_system_proxy_failed(retry_secs: u64) -> String {
    with_steps(
        "El proxy del sistema no apunta al proxy local de UPR Proxy.",
        &[
            "Revisa que la VPN o el antivirus no bloqueen los cambios de red.",
            "Comprueba que la opción «Usar proxy del sistema» siga activa en Ajustes.",
            &format!(
                "La aplicación volverá a intentarlo automáticamente en {retry_secs} segundos."
            ),
        ],
    )
}

/// El proxy local se detuvo de golpe y se está reiniciando.
pub fn supervisor_local_restarting(retry_secs: u64) -> String {
    with_steps(
        "El proxy local se detuvo inesperadamente.",
        &[
            "Se restauró el proxy del sistema para no dejar el equipo sin red.",
            &format!(
                "La aplicación volverá a iniciar el proxy automáticamente en {retry_secs} segundos."
            ),
            "Si no se recupera, pulsa «Desconectar» y luego «Conectar».",
        ],
    )
}

/// El supervisor comprobó que la conexión volvió a estar bien.
pub fn supervisor_restored(local_addr: std::net::SocketAddr) -> String {
    format!("Conexión verificada de nuevo. Escuchando en http://{local_addr}.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_instructive(message: &str) {
        assert!(
            message.contains("\n\n1. "),
            "falta resumen o primer paso: {message}"
        );
        assert!(!message.contains("os error"), "{message}");
        assert!(!message.contains("UnknownHost"), "{message}");
        assert!(!message.contains("example.com"), "{message}");
    }

    #[test]
    fn formats_numbered_steps() {
        let message = with_steps("Algo falló.", &["Haz esto.", "Haz aquello."]);
        assert_eq!(message, "Algo falló.\n\n1. Haz esto.\n2. Haz aquello.");
    }

    #[test]
    fn common_alerts_are_instructive_and_plain() {
        let alerts = [
            missing_credentials(),
            credentials_rejected("El proxy"),
            not_on_upr_network(),
            upr_proxy_unreachable(),
            upr_proxy_timeout(),
            upr_proxy_refused(),
            upr_proxy_http_error(),
            upr_proxy_unexpected_response(),
            connection_blocked(),
            custom_proxy_unreachable(),
            custom_proxy_timeout(),
            custom_proxy_refused(),
            custom_proxy_http_error(),
            custom_proxy_unexpected_response(),
            portal_unreachable(),
            portal_timeout(),
            portal_http_error(),
            portal_form_returned(),
            portal_not_confirmed(),
            portal_client_failed(),
            invalid_port(),
            missing_upstream_host(),
            local_port_in_use(8081),
            local_proxy_blocked(),
            transparent_port_in_use(18443),
            local_proxy_start_failed(),
            capture_failed(),
            capture_stopped(Some("127.0.0.1:8081".parse().unwrap())),
            capture_stopped(None),
            system_proxy_failed("127.0.0.1:8081".parse().unwrap()),
            system_proxy_restore_failed(),
            credentials_not_entered(),
            credentials_save_failed(),
            autostart_failed(),
            browser_failed(),
            update_check_failed(),
            update_download_failed(),
            update_prepare_failed(),
            update_install_failed(),
            update_restart_failed(),
            update_not_completed("2.0.0", "1.1.0"),
            another_instance_running(),
            recovered_after_crash(),
            recovery_incomplete(),
            recovery_journal_corrupt(),
            recovery_storage_failed(),
            supervisor_proxy_failed(
                "Sin respuesta.\n\n1. Revisa la red.\n2. Vuelve a intentarlo.",
                10,
            ),
            supervisor_capture_failed(15),
            supervisor_system_proxy_failed(10),
            supervisor_local_restarting(5),
        ];

        for alert in &alerts {
            assert_instructive(alert);
        }
    }
}
