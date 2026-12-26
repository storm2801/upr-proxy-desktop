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

Diagrama animado del flujo completo:
[`docs/assets/flow.svg`](assets/flow.svg).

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
| `crates/core::transparent` | listo | Captura transparente: iptables TCP/80 y 443 en Linux, sesión TUN en Windows/macOS |
| `crates/core::tunnel` | listo | Ayudante TUN, stack de red, rutas, IPC y vigilante (Windows/macOS) |
| `crates/core::telegram` | listo | Traducción de IPs de Telegram a alias de data center |
| `crates/core::creds` | listo | Llavero del sistema (`keyring`) |
| `crates/core::portal` | listo | Auto-login del portal cautivo |
| `crates/core::probe` | listo | Diagnóstico de conectividad |
| `crates/core::network` | listo | Detección de la red UPR y cambios de interfaz |
| `crates/core::sysproxy` | listo | Instantánea, activación, restauración y comprobación del proxy del SO |
| `crates/core::recovery` | listo | Diario `recovery.json`, bloqueo de instancia y recuperación tras cierre inesperado |
| `crates/core::autostart` | listo | Arranque automático del sistema |
| `crates/app` | listo | Estado, preferencias, supervisor y tareas en segundo plano sin UI |
| `apps/cli` | listo | Modo sin interfaz |
| `apps/desktop` | listo | Interfaz Slint, bandeja, estado y métricas |

## Decisiones

### Un puerto para HTTP y SOCKS5

Se distingue por el primer byte: `0x05` es SOCKS5, una letra ASCII es HTTP. Así
una sola dirección sirve para `HTTP_PROXY` y `ALL_PROXY`. En ambos protocolos,
si el destino es una IP conocida de Telegram, se intenta primero la IP literal
y luego el alias del data center (`telegram::proxy_targets`).

### Nunca usar el proxy del sistema para el upstream

Cuando la app activa el proxy del SO apuntando a `127.0.0.1:8081`, cualquier
conexión HTTP que respete esa configuración vuelve al propio proxy. El cliente
del upstream usa sockets TCP directos (`tokio::net::TcpStream`) y no consulta
`HTTP_PROXY`. El servidor además rechaza destinos que apunten a su propia
dirección.

### Diario de recuperación y supervisor

Antes de tocar el proxy del sistema o la captura transparente se escribe el
diario `recovery.json` (instantánea no secreta, escritura atómica y permisos
`0600`). Al arrancar, con el bloqueo de instancia ya tomado, se limpian primero
las reglas de captura huérfanas y se restaura la instantánea del proxy; el
diario solo se borra si todo tuvo éxito. El enganche de pánico y el `Drop` del
núcleo repiten la restauración como último seguro.

El supervisor de `crates/app/src/supervisor.rs` es estado puro: tick de 20 s,
detección de suspensión por hueco monotónico o salto del reloj de pared,
huella de interfaces IPv4 para detectar cambios de WiFi/cable y esperas
crecientes (5–120 s para el upstream y el proxy local, 15–300 s para la
captura, 10–120 s para el proxy del sistema). Los sondeos al upstream son
asíncronos, con una sola comprobación en vuelo y una generación de conexión
para descartar resultados viejos. La UI solo refleja mensajes de
`crates/core/src/guidance.rs`; el detalle técnico queda en `tracing`.

### Verificación previa y errores tipados, nunca un falso conectado

Antes de activar el proxy local o tocar el proxy del sistema, la app de
escritorio hace la misma prueba que Android: `CONNECT` real al upstream con las
credenciales configuradas. Si responde `407`, muestra el error y no conecta. Si
falla por red o portal y el login automático está activo, intenta autenticar el
portal cautivo y solo entonces arranca el proxy local.

`UpstreamError::AuthRequired` se produce solo ante un `407` real del upstream.
El proxy local responde `502` con la cabecera `X-Upr-Proxy-Error: upstream-auth`
y un mensaje claro. SOCKS5 responde `0x02` (no permitido).

### Telegram y direcciones IP literales en `CONNECT`

El Squid de la UPR suele rechazar `CONNECT` a una IP literal. Para las IPs
conocidas de Telegram, el proxy local prueba la IP y, si falla, el alias del
data center (`pluto.telegram.org`, `venus.telegram.org`, etc.). Esto aplica a
`CONNECT` HTTP, SOCKS5 y a la captura transparente. Para otras IPs literales se
registra una advertencia y se reenvía el destino tal cual.

### Respaldo por IP y métricas

Para cualquier host de la UPR (`proxy.upr.edu.cu`, `upstream-proxy.upr.edu.cu` o
cualquier subdominio de `upr.edu.cu`), el cliente prueba primero `10.2.1.80` con
el mismo puerto y, si falla la red, el nombre configurado. Cada candidato tiene
su propio tiempo límite. Un `407` no se reintenta: es un problema de
credenciales.

`RunningServer` publica contadores atómicos (conexiones, activas, bytes y tiempo
activo) que la ventana lee cada segundo sin bloquear la interfaz.

### Captura transparente (Linux)

En Linux, la preferencia `transparent_proxy` (activada por defecto) añade un
segundo oyente en el puerto `18443`. Antes de instalar reglas se comprueba que
existan `iptables`, `ip6tables` y `pkexec`; si falta alguno se devuelve un
error claro y no se toca la red. La app instala con `pkexec` cadenas propias en
`iptables` e `ip6tables` que redirigen TCP/443 y TCP/80 hacia ese oyente.

- HTTP plano en el puerto 80 (petición en forma de origen y cabecera `Host`)
  se reescribe a URI absoluta y se reenvía al proxy de la UPR con
  `Proxy-Authorization`, igual que el tráfico HTTP del TUN.
- En el puerto 443 el servidor lee el primer registro con
  `wire::read_initial_record`: si es TLS, saca el SNI con `wire::tls_sni` y abre
  un `CONNECT` al proxy de la UPR con ese nombre; después reenvía los bytes tal
  cual, sin descifrar TLS. El `CONNECT` usa el puerto original (`host:80` si el
  TLS llegó por el 80).
- Si son IPs conocidas de Telegram (MTProto), `telegram::proxy_targets` prueba
  primero la IP literal y luego el alias del centro de datos por `CONNECT`.
- El resto de tráfico no-TLS se reenvía directo al destino original leído con
  `SO_ORIGINAL_DST`, usando puertos de origen del rango `18444-18907` que
  `iptables` excluye de la redirección. Sin reutilización de puertos para no
  chocar con conexiones concurrentes.
- Las herramientas que ignoran el proxy del sistema (`git`, `curl`, `gh`,
  `pacman`, `paru`, `brew`, `sudo`) quedan cubiertas mientras su tráfico use
  TCP/80 o TCP/443. SSH y otros puertos siguen directos.

Un vigilante lanzado con `pkexec` retira las reglas cuando la app termina,
incluso si muere de golpe. Al desconectar se quitan también desde la app sin
bloquear la interfaz, y el enganche de pánico y `AppCore::drop` limpian como
último seguro.

### Captura transparente TUN (Windows y macOS)

En Windows y macOS la captura sigue el modelo de la app Android: un túnel TUN
IPv4 (`10.10.10.2/24`, puerta de enlace `10.10.10.1`, MTU `1500`) recibe el
tráfico de las apps y `netstack-smoltcp` lo convierte en flujos TCP y
datagramas UDP en espacio de usuario. En Windows el TUN usa WinTun
(`wintun.dll` junto al ejecutable); en macOS usa `utun`.

El enrutado es de prefijos partidos: `0.0.0.0/1` y `128.0.0.0/1` apuntan al TUN
y tienen más prioridad que la ruta por defecto. Antes se añaden rutas de
exclusión hacia la puerta de enlace física para `10.0.0.0/8`, `172.16.0.0/12`,
`192.168.0.0/16`, `169.254.0.0/16`, `224.0.0.0/4`, los servidores DNS del
equipo y las IPs resueltas del proxy de la UPR (incluida la IP de respaldo
`10.2.1.80`). Los sockets de salida directa se atan a la interfaz física
(`IP_UNICAST_IF` en Windows, `IP_BOUND_IF` en macOS) para que no vuelvan a
entrar al TUN. Windows evita `destination` en la configuración de `tun` para
que la librería no instale su propia ruta por defecto; las rutas se gestionan
con `route.exe` y se borran en orden inverso. En macOS se usa `route` y se
elimina al final la ruta conectada `10.10.10.0/24`.

El reenvío replica la captura de Linux y añade HTTP plano:

- TLS con SNI en cualquier puerto: `CONNECT host:puerto` al proxy de la UPR y
  reenvío byte a byte sin descifrar.
- HTTP en el puerto 80: la línea de petición se reescribe a URI absoluta y se
  envía al proxy con `Proxy-Authorization`.
- MTProto de Telegram en el 443 (IPs conocidas, sin TLS): se abre por el proxy
  con `telegram::proxy_targets`.
- TCP no-TLS que no es Telegram: se reenvía directo por la interfaz física.
- UDP: se reenvía directo con un socket por flujo; UDP/443 (QUIC) se descarta
  para forzar el regreso a TLS sobre TCP.
- IPv6 no se captura; el TUN sólo configura IPv4, como en Android.

El proceso con privilegios es un ayudante separado: la interfaz abre un
listener TCP en `127.0.0.1:0`, genera un testigo aleatorio y relanza el mismo
ejecutable con `--capture-helper <puerto> <testigo>` (UAC con `ShellExecuteW
runas` en Windows; `osascript ... with administrator privileges` en macOS). El
ayudante se autentica con el testigo, recibe la `Config` (incluidas las
credenciales) como una línea JSON por ese socket y devuelve eventos JSON por
línea (`ready`, `stats`, `error`, `stopped`). Las credenciales no pasan por la
línea de comandos ni por archivos.

Al instalar las rutas, el ayudante lanza un vigilante hijo elevado con
`--capture-watchdog <spec>` y un pipe en `stdin`. Si el ayudante muere de golpe
el pipe se cierra sin aviso y el vigilante ejecuta los comandos de borrado de
rutas (idempotentes). En una parada ordenada el ayudante limpia, escribe
`clean` en el pipe y espera al vigilante. La UI lee los eventos en un hilo,
suma los contadores de captura a los del proxy local, y si el ayudante
desaparece marca la captura como detenida y muestra el error.

### Bandeja del sistema

La bandeja usa `SystemTrayIcon` de Slint (`AppTray` en `apps/desktop/ui/app.slint`),
con un menú con Abrir, Conectar/Desconectar, Portal y Salir. Los callbacks llegan
al mismo hilo de la interfaz que el resto de la aplicación. El icono muestra solo
el logo de la app y cambia según el estado: gris con insignia «X» cuando está
desconectado y verde con insignia de verificación cuando está conectado. En macOS
no se muestra texto junto al icono (`title` vacío); en Windows y Linux el icono y
el tooltip reflejan el mismo estado.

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
software (`SLINT_BACKEND=winit-software`).

La feature `accessibility` de Slint está activada en todas las plataformas para
exponer el árbol de accesibilidad nativo (AccessKit en macOS y Windows,
AT-SPI en Linux). La interfaz declara roles, etiquetas, estados y regiones
vivas; los controles personalizados reciben foco con Tab, se activan con
Espacio o Intro y muestran un anillo de foco visible. Los diálogos modales
enfocan su contenido al abrirse, se cierran con Escape cuando está permitido y
devuelven el foco al control que los abrió. El texto de estado usa contraste
AA y la preferencia **Reducir movimiento** de Ajustes (`reduce-motion` en
`prefs.json`) detiene animaciones y cursores parpadeantes.

## Empaquetado

`scripts/bundle-macos.sh` compila `aarch64-apple-darwin` y `x86_64-apple-darwin`,
los une con `lipo` y arma `UPR Proxy.app` con `Info.plist`, `AppIcon.icns`
(generado con `make-icon.swift`). Produce ZIP, PKG y DMG; usa firma Developer ID
y notarización si están configuradas, o firma ad-hoc como respaldo.
`scripts/install-macos.sh` es la instalación gratuita sin Gatekeeper: descarga
el ZIP, verifica SHA-256, quita la cuarentena y copia la app a `/Aplicaciones`.

La etiqueta `desktop-v<versión>` dispara `release.yml`: macOS universal, Linux
`.deb`/`tar.gz` para x86_64 y arm64 (compilados en Ubuntu 22.04 para glibc 2.35)
y Windows Setup/`zip`, todo adjunto a la release de GitHub.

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
