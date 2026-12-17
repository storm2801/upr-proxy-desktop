# Arquitectura

## Problema

La red de la UPR obliga a salir por `proxy.upr.edu.cu:8080` con autenticación
Basic del portal. Muchas herramientas (git, cargo, npm, algunas apps) no manejan
bien proxies autenticados, y menos cuando el proxy del sistema cambia según el
lugar.

Además el Squid de la UPR rechaza destinos con IP literal en `CONNECT`: hay que
enviar siempre el nombre de host.

## Solución

```
aplicación  ->  127.0.0.1:8081  ->  proxy.upr.edu.cu:8080  ->  internet
             (proxy local,        (Basic auth del portal)     (solo red UPR)
              sin auth)
```

El proxy local escucha solo en loopback. Las peticiones HTTPS se abren como
túneles `CONNECT` contra el upstream. Las peticiones HTTP planas se reenvían
directas al proxy (con `Proxy-Authorization`), porque Squid suele rechazar
`CONNECT` al puerto 80.

## Componentes

| Componente | Estado | Responsabilidad |
| --- | --- | --- |
| `crates/core::config` | listo | Configuración y valores por defecto |
| `crates/core::prefs` | listo | Preferencias no secretas persistentes |
| `crates/core::upstream` | listo | `CONNECT` + Basic auth, errores tipados |
| `crates/core::server` | listo | Servidor local HTTP `CONNECT` + SOCKS5 |
| `crates/core::creds` | listo | Llavero del sistema (`keyring`) |
| `crates/core::portal` | listo | Auto-login del portal cautivo |
| `crates/core::probe` | listo | Diagnóstico de conectividad |
| `crates/core::network` | listo | Detección de la red UPR |
| `crates/core::sysproxy` | listo | Activar/restaurar proxy del SO |
| `crates/core::autostart` | listo | Arranque automático del sistema |
| `apps/cli` | listo | Modo sin interfaz |
| `apps/desktop` | listo | `eframe`, bandeja, estado y métricas |

## Decisiones

### Un puerto para HTTP y SOCKS5

Se distingue por el primer byte: `0x05` es SOCKS5, una letra ASCII es HTTP. Así
una sola dirección sirve para `HTTP_PROXY` y `ALL_PROXY`.

### Nunca usar el proxy del sistema para el upstream

Cuando la app activa el proxy del SO apuntando a `127.0.0.1:8081`, cualquier
conexión HTTP que respete esa configuración vuelve al propio proxy. El cliente
del upstream usa sockets TCP directos (`tokio::net::TcpStream`) y no consulta
`HTTP_PROXY`. El servidor además rechaza destinos que apunten a su propia
dirección.

### Verificación previa y errores tipados, nunca un falso conectado

Antes de activar el proxy local o tocar el proxy del sistema, la app de
escritorio hace la misma prueba que Android: `CONNECT` real al upstream con las
credenciales configuradas. Si responde `407`, muestra el error y no conecta. Si
falla por red o portal y el login automático está activo, intenta autenticar el
portal cautivo y solo entonces arranca el proxy local.

`UpstreamError::AuthRequired` se produce solo ante un `407` real del upstream.
El proxy local responde `502` con la cabecera `X-Upr-Proxy-Error: upstream-auth`
y un mensaje claro. SOCKS5 responde `0x02` (no permitido).

### Sin IP literal en `CONNECT`

El servidor registra una advertencia si el destino es una IP literal, porque el
Squid de la UPR puede rechazarlo. En el futuro el core podría resolver nombres
con los DNS de la UPR y usar un mapa tipo `198.18.0.0/16` como en Android.

### Respaldo por IP y métricas

Si `proxy.upr.edu.cu` no resuelve o no acepta la conexión, el cliente reintenta
contra `10.2.1.80` con el mismo puerto. Un `407` no se reintenta: es un problema
de credenciales.

`RunningServer` publica contadores atómicos (conexiones, activas, bytes y tiempo
activo) que la ventana lee cada segundo sin bloquear la interfaz.

### Bandeja sin bloquear la interfaz

`tray-icon` exige crear el icono en el hilo principal con el bucle de eventos ya
en marcha, así que la app lo construye en el primer fotograma de `eframe`. Los
eventos del menú se recogen cada 250 ms con `request_repaint_after`. Si el
sistema no soporta bandeja, la ventana sigue funcionando igual.

En macOS el icono va como plantilla: se genera una silueta negra desde el alfa
del logo y el sistema la colorea. En Linux se usa el backend KSNI (D-Bus puro)
para no exigir GTK ni `libappindicator` al compilar.

### Salida segura

La ventana se oculta en vez de cerrarse cuando la bandeja está disponible. La
salida real (menú **Salir** o cierre forzado por el SO) pasa por `on_exit`, que
detiene el proxy y restaura el proxy del sistema antes de terminar.

### Interfaz adaptable

La interfaz de escritorio vive en tres módulos: `theme.rs` concentra la paleta,
la tipografía (Inter en tres pesos) y los puntos de ruptura; `widgets.rs` define
las tarjetas, campos, botones e interruptores con el mismo dibujo en macOS, Linux
y Windows; `main.rs` conserva el estado de la app y las vistas.

El ancho de la ventana decide la disposición: por debajo de 900 px se usa una
columna con márgenes de 16 px; a partir de 900 px se usan dos columnas (estado y
sistema a la izquierda, cuenta y red a la derecha) con márgenes de 24 px y un
contenido máximo de 1180 px centrado. La cabecera acorta la píldora de estado y
oculta el subtítulo si no cabe, de modo que la ventana mínima de 460 px no
solapa texto. Las tarjetas de métricas y los interruptores calculan su altura a
partir del texto ajustado, no de valores fijos.

## Empaquetado

`scripts/bundle-macos.sh` compila `aarch64-apple-darwin` y `x86_64-apple-darwin`,
los une con `lipo` y arma `UPR Proxy.app` con `Info.plist`, `AppIcon.icns`
(generado con `make-icon.swift`). Produce ZIP, PKG y DMG; usa firma Developer ID
y notarización si están configuradas, o firma ad-hoc como respaldo.
`scripts/install-macos.sh` es la instalación gratuita sin Gatekeeper: descarga
el ZIP, verifica SHA-256, quita la cuarentena y copia la app a `/Aplicaciones`.

La etiqueta `desktop-v<versión>` dispara `release.yml`: macOS universal, Linux
`.deb`/`tar.gz` y Windows Setup/`zip`, todo adjunto a la release de GitHub.

## Datos de la red UPR

| Dato | Valor |
| --- | --- |
| Proxy | `proxy.upr.edu.cu:8080` |
| Respaldo | `10.2.1.80` |
| DNS | `10.2.144.1`, `10.2.1.8` |
| Portal | `https://upr-wifi.upr.edu.cu:8003/index.php?zone=upr_wifi&redirurl=http%3A%2F%2Fintranet.upr.edu.cu%2F` |
| MTU | `1280` |
| Rango de red | `10.2.0.0/16` |

## Riesgos conocidos

1. **Gatekeeper en macOS.** Un `.app` sin notarizar descargado desde el
   navegador se bloquea. Mitigación aplicada: firma ad-hoc en CI e instalador
   gratuito `scripts/install-macos.sh`, que evita la cuarentena. Para DMG/PKG
   descargados del navegador: Ajustes del Sistema → Privacidad y seguridad →
   Abrir de todos modos (macOS 15+). Notarización opcional después.
2. **`networksetup` puede pedir admin.** Plan B: archivo PAC local apuntando a
   `127.0.0.1:8081`.
3. **Red real no disponible en desarrollo.** Los tests usan un upstream falso.
   El plan de validación está en [VALIDACION-CAMPUS.md](VALIDACION-CAMPUS.md).
