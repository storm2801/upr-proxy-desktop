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
| `crates/core::transparent` | listo | Captura transparente de TLS/443 en Linux |
| `crates/core::telegram` | listo | Traducción de IPs de Telegram a alias de data center |
| `crates/core::creds` | listo | Llavero del sistema (`keyring`) |
| `crates/core::portal` | listo | Auto-login del portal cautivo |
| `crates/core::probe` | listo | Diagnóstico de conectividad |
| `crates/core::network` | listo | Detección de la red UPR |
| `crates/core::sysproxy` | listo | Activar/restaurar proxy del SO |
| `crates/core::autostart` | listo | Arranque automático del sistema |
| `crates/app` | listo | Estado, preferencias y tareas en segundo plano sin UI |
| `apps/cli` | listo | Modo sin interfaz |
| `apps/desktop` | listo | Interfaz Slint, bandeja, estado y métricas |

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

Para cualquier host de la UPR (`proxy.upr.edu.cu`, `upstream-proxy.upr.edu.cu` o
cualquier subdominio de `upr.edu.cu`), el cliente prueba primero `10.2.1.80` con
el mismo puerto y, si falla la red, el nombre configurado. Cada candidato tiene
su propio tiempo límite. Un `407` no se reintenta: es un problema de
credenciales.

`RunningServer` publica contadores atómicos (conexiones, activas, bytes y tiempo
activo) que la ventana lee cada segundo sin bloquear la interfaz.

### Captura transparente TLS (Linux)

En Linux, la preferencia `transparent_proxy` (activada por defecto) añade un
segundo oyente en el puerto `18443`. La app instala con `pkexec` cadenas propias
en `iptables` e `ip6tables` que redirigen TCP/443 hacia ese oyente. El servidor
lee el primer registro con `wire::read_initial_record`:

- Si es TLS, saca el SNI con `wire::tls_sni` y abre un `CONNECT` al proxy de la
  UPR con ese nombre; después reenvía los bytes tal cual, sin descifrar TLS.
- Si son IPs conocidas de Telegram (MTProto), `telegram::proxy_targets` prueba
  primero la IP literal y luego el alias del centro de datos por `CONNECT`.
- El resto de tráfico no-TLS se reenvía directo al destino original leído con
  `SO_ORIGINAL_DST`, usando puertos de origen del rango `18444-18907` que
  `iptables` excluye de la redirección. Sin reutilización de puertos para no
  chocar con conexiones concurrentes.

Un vigilante lanzado con `pkexec` retira las reglas cuando la app termina,
incluso si muere de golpe. Al desconectar se quitan también desde la app sin
bloquear la interfaz, y el enganche de pánico y `AppCore::drop` limpian como
último seguro. En Windows y macOS el módulo compila como no-op y la opción no
aparece en la interfaz.

### Bandeja del sistema

La bandeja usa `SystemTrayIcon` de Slint (`AppTray` en `apps/desktop/ui/app.slint`),
con un icono SVG y un menú con Abrir, Conectar/Desconectar, Portal y Salir. Los
callbacks llegan al mismo hilo de la interfaz que el resto de la aplicación.

### Salida segura

La ventana se oculta en vez de cerrarse cuando la bandeja está disponible. La
salida real (menú **Salir** o cierre forzado por el SO) pasa por `on_exit`, que
detiene el proxy y restaura el proxy del sistema antes de terminar.

### Interfaz Slint

La lógica de aplicación vive en `crates/app` (`AppCore`) sin depender de la
interfaz. La UI solo lee el estado y llama a comandos públicos; los resultados
asíncronos llegan con `AppCore::poll`, que la interfaz consulta con un `Timer`
de 120 ms.

`apps/desktop/ui/app.slint` concentra la ventana, los componentes reutilizables
(botón, campo, interruptor, casilla, métrica, tarjeta), el panel de registro y
el diálogo «Acerca de» con `AboutSlint`. El pegamento en Rust está en
`apps/desktop/src/main.rs`: copia los campos de texto al núcleo antes de cada
acción, sincroniza estado y métricas a un global `UiState`, y atiende los
callbacks de ventana y bandeja.

En Windows se compila solo el renderizador por software de Slint (menos tamaño
y sin depender de OpenGL). En macOS y Linux se mantiene femtovg con respaldo
software (`SLINT_BACKEND=winit-software`). La feature de accesibilidad de Slint
queda desactivada para reducir el tamaño del ejecutable.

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
