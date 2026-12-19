<div align="center">

<img src="docs/assets/logo.png" alt="Logo de UPR Proxy Desktop" width="112">

# UPR Proxy Desktop

**Tu red universitaria, sin fricción.**<br>
Proxy local para la red de la Universidad de Pinar del Río (UPR), escrito en Rust y con interfaz Slint.

<br>

[![CI](https://github.com/storm2801/upr-proxy-desktop/actions/workflows/ci.yml/badge.svg)](https://github.com/storm2801/upr-proxy-desktop/actions/workflows/ci.yml)
[![Release](https://github.com/storm2801/upr-proxy-desktop/actions/workflows/release.yml/badge.svg)](https://github.com/storm2801/upr-proxy-desktop/actions/workflows/release.yml)
[![Última versión](https://img.shields.io/github/v/release/storm2801/upr-proxy-desktop?label=release&color=2cc295)](https://github.com/storm2801/upr-proxy-desktop/releases/latest)
[![Licencia MIT](https://img.shields.io/github/license/storm2801/upr-proxy-desktop?color=2cc295)](LICENSE)
[![Rust 1.91+](https://img.shields.io/badge/Rust-1.91%2B-2cc295?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![UI Slint](https://img.shields.io/badge/UI-Slint-2379F4)](https://slint.dev)
[![Plataformas](https://img.shields.io/badge/plataformas-macOS%20%7C%20Windows%20%7C%20Linux-2cc295)](#instalación)

</div>

## Instalación rápida

## Instalación rápida

Descargas oficiales: [Releases · última versión](https://github.com/storm2801/upr-proxy-desktop/releases/latest).
Cada release incluye `SHA256SUMS.txt` para verificar la integridad.

| Plataforma | Instalación simplificada |
| --- | --- |
| **macOS 11+** (Apple Silicon e Intel) | `curl -fsSL https://raw.githubusercontent.com/storm2801/upr-proxy-desktop/main/scripts/install-macos.sh \| bash` |
| **Windows 10/11** (x64 y x86) | Descarga [`UPR-Proxy-1.0.0-windows-setup.exe`](https://github.com/storm2801/upr-proxy-desktop/releases/download/desktop-v1.0.0/UPR-Proxy-1.0.0-windows-setup.exe) y ejecútalo. |
| **Linux x86_64** | `curl -fsSL https://raw.githubusercontent.com/storm2801/upr-proxy-desktop/main/scripts/install-linux.sh \| bash` |

Los instaladores de macOS y Linux descargan la última release, verifican su
SHA-256 y dejan la app lista sin pedir permisos de administrador. Más opciones
(manual, DMG/PKG, `.deb`, portables y compilación desde el código) en
[Instalación](#instalación).

## ¿Qué es?

<img src="docs/assets/banner.svg" alt="UPR Proxy Desktop: tu red universitaria, sin fricción" width="100%">

La red de la UPR obliga a salir por `proxy.upr.edu.cu:8080` con autenticación
Basic del portal. Muchas herramientas (git, cargo, npm, algunas apps) no
manejan bien proxies autenticados o ignoran el proxy del sistema.

**UPR Proxy Desktop** levanta un proxy local sin autenticación en
`127.0.0.1:8081` y encadena todo el tráfico al proxy de la UPR con tus
credenciales del portal. Funciona en **macOS, Windows y Linux** y comparte
lógica con la app Android original.

> **¿Buscas la app móvil o el APK?**
> La aplicación Android vive en otro repositorio:
> **[storm2801/upr-proxy](https://github.com/storm2801/upr-proxy)**. El APK
> firmado se descarga desde sus
> [Releases](https://github.com/storm2801/upr-proxy/releases/latest). Este
> repositorio es solo la versión de escritorio.

**Estado actual:** versión estable **1.0.0**. La aplicación de escritorio está
completa y validada en macOS, Windows 10/11 (x64/x86) y Linux x86_64. El
actualizador firmado queda para una versión posterior (ver
[Validación](#validación)).

### Funciones principales

- Proxy local **HTTP `CONNECT` + SOCKS5** en el mismo puerto `127.0.0.1:8081`.
- Autenticación **Basic** contra el proxy de la UPR, con respaldo por IP
  `10.2.1.80`.
- **Verificación previa real** antes de conectar: si el upstream responde
  `407`, se muestra el error y nunca aparece un falso «Conectado».
- Credenciales guardadas únicamente en el **llavero del sistema** (Keychain,
  Credential Manager, Secret Service).
- **Auto-login del portal cautivo** cuando la red aún no autoriza la salida.
- **Proxy del sistema** activado y restaurado automáticamente.
- **Captura transparente** de todas las apps: túnel TUN con `wintun.dll`/`utun`
  en Windows y macOS, y reglas `iptables`/`ip6tables` en Linux.
- Enrutado de **Telegram MTProto** por el proxy de la UPR.
- **Bandeja del sistema** con solo el logo y estados visibles (insignia «X»
  desconectado, marca de verificación conectado), arranque automático y modo
  oculto `--hidden`.
- Interfaz Slint con estética bento, **tema oscuro por defecto** y modo claro
  opcional con conmutador luna/sol en la cabecera, métricas en vivo, registro
  en memoria y diálogo «Acerca de».
- **Animaciones ligeras**: halos y contornos de fondo, onda luminosa al
  conectar, orbe con estados de color y transición verde de la tarjeta hero.
  Se pausan cuando la ventana está oculta o minimizada.
- Instaladores: **PKG/DMG/ZIP** en macOS, **Setup `.exe` y ZIP portables** en
  Windows, **`.deb` y `.tar.gz`** en Linux, además de scripts de instalación
  con un comando para macOS y Linux.

## Tecnologías

| Tecnología | Uso en el proyecto |
| --- | --- |
| **Rust 1.91+** (edición 2024) | Núcleo, app de escritorio, CLI y lógica de aplicación. Workspace de cuatro paquetes: `upr-proxy-core`, `upr-proxy-app`, `upr-proxy-desktop` y `upr-proxy-cli`. `unsafe_code` prohibido en el workspace (solo se permite en la llamada FFI mínima a WinINet). |
| **Slint 1.19** | Interfaz declarativa (`apps/desktop/ui/app.slint`): renderizadores FemtoVG y software, `SystemTrayIcon`, `AboutSlint`, animaciones y temas claro/oscuro. |
| **Outfit** (SIL OFL 1.1) | Tipografía embebida en la interfaz. |
| **Tokio 1** | Runtime asíncrono multihilo para el proxy local, el upstream, el portal y la captura transparente. |
| **Red y protocolos** | Servidor HTTP `CONNECT` + SOCKS5 propio sobre `tokio` y `socket2`; cliente upstream con Basic auth; `base64`; `getrandom` para testigos IPC; `reqwest` con `rustls-tls` en macOS/Linux y `native-tls` en Windows. |
| **Captura transparente** | `tun` 0.8 + `netstack-smoltcp` 0.2 para el túnel TUN en macOS/Windows; **WinTun 0.14.1** (`wintun.dll`) en Windows; `windows-sys` para WinINet/WinSock/UAC; `libc` y `iptables`/`ip6tables` con `pkexec` en Linux. |
| **Seguridad** | `keyring` 3 con Keychain (macOS), Credential Manager (Windows) y Secret Service (Linux). Sin credenciales en disco, logs ni línea de comandos. |
| **Datos y CLI** | `serde` + `serde_json` para preferencias y protocolo del ayudante; `clap` 4 para la CLI; `tracing` + `tracing-subscriber` para registro solo en memoria. |
| **Integración con el sistema** | `networksetup` (macOS), `gsettings`/KDE `kwriteconfig` (Linux), registro WinINET (Windows), LaunchAgent/`launchctl`, `.desktop` XDG y clave `Run` de Windows. |
| **Empaquetado** | Bash (`bundle-macos.sh`, `install-macos.sh`, `install-linux.sh`, `package-linux.sh`), Swift (`make-icon.swift`), `pkgbuild`/`productsign`/`pkgutil`/`hdiutil`, Inno Setup 6, `dpkg-deb`, `tar`. |
| **CI y release** | GitHub Actions: matriz Ubuntu/macOS/Windows, Windows i686, comprobación de versión, publicación de artefactos, `SHA256SUMS.txt` y notas de versión clasificadas. |
| **Calidad** | `rustfmt`, `cargo clippy -- -D warnings`, pruebas con upstream falso local y presupuestos de tamaño/RAM/CPU. |

## Cómo funciona

<div align="center">
  <img src="docs/assets/flow.svg" alt="Diagrama animado del flujo de tráfico de UPR Proxy Desktop" width="100%">
</div>

```mermaid
flowchart LR
    A["Aplicaciones<br/>navegador · git · Telegram"] -->|"HTTP · HTTPS · SOCKS5"| B["Proxy local<br/>127.0.0.1:8081"]
    B -->|"CONNECT + Basic auth"| C["Proxy UPR<br/>proxy.upr.edu.cu:8080"]
    C --> D["Internet<br/>red UPR"]
    T["Captura transparente<br/>TUN / iptables"] -->|"TLS SNI · HTTP · MTProto"| B
    P["Portal cautivo"] -.->|"auto-login si hace falta"| B
    S["Proxy del sistema"] -.->|"HTTP y HTTPS"| A
```

1. **Tus apps hablan con `127.0.0.1:8081` sin autenticación.** Un solo puerto
   atiende HTTP `CONNECT` y SOCKS5: se distinguen por el primer byte (`0x05` es
   SOCKS5; una letra ASCII es HTTP).
2. **Primero se prueba el upstream de verdad.** La app abre un `CONNECT` real
   al proxy de la UPR con las credenciales configuradas. Si responde `407`, se
   muestra un error tipado y no se activa ni el proxy local ni el del sistema.
   Si falla la red o el portal y el auto-login está activo, intenta autenticar
   el portal cautivo y solo entonces arranca.
3. **El proxy local encadena al upstream con Basic auth.** Las peticiones HTTPS
   se abren como túneles `CONNECT` sin descifrar TLS. Las peticiones HTTP planas
   se reenvían directas al proxy con `Proxy-Authorization` y URI absoluta.
4. **La captura transparente recoge lo que ignora el proxy.** En Windows y
   macOS un ayudante elevado crea un túnel TUN IPv4 y un stack en espacio de
   usuario; en Linux se redirige TCP/443 con `iptables`. El TLS se clasifica
   por SNI, el HTTP plano se reenvía con autenticación, Telegram MTProto se
   traduce a su centro de datos y el resto de TCP/UDP se reenvía directo.
5. **El proxy del sistema se restaura siempre.** Al desconectar, salir o
   incluso ante un pánico, la app revierte la configuración de red. En TUN, un
   vigilante elevado borra las rutas si el ayudante muere de golpe.

```mermaid
stateDiagram-v2
    state "Sin conexión" as Idle
    state "Procesando" as Busy
    state "Conectado" as Running
    state "Error de conexión" as Error
    [*] --> Idle
    Idle --> Busy: Conectar
    Busy --> Running: prueba OK
    Busy --> Error: 407 / sin red / permiso denegado
    Running --> Idle: Desconectar
    Error --> Busy: corregir y reintentar
```

Más detalle técnico en [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Interfaz

<div align="center">
  <img src="docs/assets/demo.gif" alt="Demostración animada: inicio, onda de conexión, conectado, Acerca de y modo claro" width="820">
</div>

| Sin conexión (tema oscuro) | Conectado |
| --- | --- |
| ![Interfaz sin conexión](docs/assets/screenshots/inicio.webp) | ![Interfaz conectada con métricas](docs/assets/screenshots/conectado.webp) |

| Modo claro | Modo claro conectado |
| --- | --- |
| ![Interfaz en modo claro](docs/assets/screenshots/claro.webp) | ![Interfaz en modo claro conectada](docs/assets/screenshots/claro-conectado.webp) |

| «Acerca de» (oscuro) | «Acerca de» (claro) |
| --- | --- |
| ![Diálogo Acerca de en tema oscuro](docs/assets/screenshots/acerca-de.webp) | ![Diálogo Acerca de en tema claro](docs/assets/screenshots/acerca-de-claro.webp) |

La ventana está pensada como un panel de control:

- **Tarjeta hero** con el estado actual, orbe animado, botón Conectar/Desconectar
  y onda luminosa al conectar.
- **Conexión** con servidor, puerto, usuario, contraseña enmascarada con
  asteriscos, botón «Mostrar contraseña» y acciones rápidas **Probar**,
  **Portal** e **Intranet**.
- **Métricas en vivo**: solicitudes, tráfico transferido y tiempo activo.
- **Ajustes** claros: proxy del sistema, captura transparente, portal al
  conectar, cerrar a la bandeja y arranque automático.
- **Registro de la sesión** superpuesto, en memoria y sin escritura en disco.
- **Bandeja del sistema** con Abrir, Conectar/Desconectar, Portal y Salir.
- **«Acerca de»** minimalista: versión, creadores con enlace a sus perfiles de
  GitHub, enlace al repositorio y atribución de Slint.
- **Animaciones ligeras** pausadas cuando la ventana está oculta o minimizada.
- Si la ventana baja de `1040×820`, el contenido se desplaza.

## Instalación

Todas las descargas oficiales están en
[Releases](https://github.com/storm2801/upr-proxy-desktop/releases/latest) e
incluyen `SHA256SUMS.txt` para verificar la integridad.

| Plataforma | Artefacto principal | Otros artefactos |
| --- | --- | --- |
| macOS 11+ (universal) | `UPR-Proxy-1.0.0-macos.zip` | `UPR-Proxy-1.0.0-macos.dmg`, `UPR-Proxy-1.0.0-macos.pkg` |
| Windows 10/11 x64 | `UPR-Proxy-1.0.0-windows-setup.exe` | `upr-proxy-desktop-windows-x86_64.zip` |
| Windows 10/11 x86 | `UPR-Proxy-1.0.0-windows-setup.exe` | `upr-proxy-desktop-windows-i686.zip` |
| Linux x86_64 | `upr-proxy-desktop_1.0.0_amd64.deb` | `upr-proxy-desktop-linux-x86_64.tar.gz` |

### macOS

**Instalación recomendada, sin cuenta Apple Developer.** El repositorio es
público, así que funciona sin `gh` ni autenticación:

```sh
curl -fsSL https://raw.githubusercontent.com/storm2801/upr-proxy-desktop/main/scripts/install-macos.sh | bash
```

O con el repositorio clonado:

```sh
scripts/install-macos.sh
```

El script descarga la última release (o la indicada con `UPR_PROXY_TAG`),
verifica su SHA-256, extrae `UPR Proxy.app`, elimina la cuarentena y la copia a
`/Applications` (o a `~/Applications` si no hay permisos). Después la registra
en Launchpad/Spotlight y la abre. Opciones: `--local` para usar un ZIP de
`dist/`, `--no-open` para no abrirla al terminar.

**Instalación manual con ZIP:**

```sh
gh release download desktop-v1.0.0 --repo storm2801/upr-proxy-desktop \
  --pattern UPR-Proxy-1.0.0-macos.zip --pattern SHA256SUMS.txt
shasum -a 256 -c SHA256SUMS.txt --ignore-missing
ditto -x -k UPR-Proxy-1.0.0-macos.zip /tmp/upr-unzip
xattr -cr "/tmp/upr-unzip/UPR Proxy.app"
ditto "/tmp/upr-unzip/UPR Proxy.app" "/Applications/UPR Proxy.app"
```

Si no tienes `gh`, descarga el ZIP desde la página de Releases y repite los
últimos tres comandos.

**Instalador DMG/PKG.** Descarga `UPR-Proxy-1.0.0-macos.dmg`, ábrelo y ejecuta
el `.pkg` que contiene; copia la app a `/Applications` y la registra en
Launchpad/Spotlight. También se publican el `.pkg` suelto y el ZIP de la
`.app`.

```sh
sudo installer -pkg "/Volumes/UPR Proxy 1.0.0/UPR-Proxy-1.0.0-macos.pkg" -target /
```

**Gatekeeper.** La firma es **ad-hoc**, no notarizada. Si descargas el DMG/PKG
desde el navegador, macOS puede bloquear la primera apertura con «Apple could
not verify…». Pulsa **Done**, abre **Ajustes del Sistema → Privacidad y
seguridad**, baja hasta Seguridad y pulsa **Abrir de todos modos** (en macOS
15+ ya no basta con clic derecho → Abrir). También puedes quitar la cuarentena:

```sh
xattr -dr com.apple.quarantine "/Applications/UPR Proxy.app"
```

Con `scripts/install-macos.sh` no aparece ese aviso porque el archivo no se
descarga desde el navegador. Las releases firmadas con Developer ID y
notarizadas por Apple se generan automáticamente si el repositorio tiene
configurados los secretos de firma (ver [Empaquetado y firma](#empaquetado-y-firma)).

Requiere **macOS 11 o superior**. El binario es universal (Apple Silicon e
Intel).

### Windows

Descarga **[`UPR-Proxy-1.0.0-windows-setup.exe`](https://github.com/storm2801/upr-proxy-desktop/releases/download/desktop-v1.0.0/UPR-Proxy-1.0.0-windows-setup.exe)**
y ejecútalo. El instalador:

- instala la app gráfica y la CLI;
- elige x64 en Windows de 64 bits y x86 en Windows de 32 bits;
- crea accesos directos en el menú Inicio y el escritorio;
- incluye `wintun.dll` (Wintun 0.14.1 de WireGuard LLC, ver
  `WINTUN-LICENSE.txt`) y un desinstalador.

También hay versiones portables sin instalador:
`upr-proxy-desktop-windows-x86_64.zip` y
`upr-proxy-desktop-windows-i686.zip`. Ambas incluyen `wintun.dll` junto al
ejecutable.

Al conectar con la captura transparente activa, Windows pedirá permisos de
administrador (UAC). Para ejecutar desde el código fuente, copia `wintun.dll`
junto al `.exe` compilado (`target\debug\` o `target\release\`); el ayudante
carga siempre la DLL desde el directorio del ejecutable, nunca desde el
directorio de trabajo.

Requiere **Windows 10 u 11** (x64 o 32 bits).

### Linux

**Instalación con un comando:**

```sh
curl -fsSL https://raw.githubusercontent.com/storm2801/upr-proxy-desktop/main/scripts/install-linux.sh | bash
```

El script descarga `upr-proxy-desktop-linux-x86_64.tar.gz`, verifica su
SHA-256 y lo instala en `~/.local` (o en el prefijo indicado con
`UPR_PROXY_INSTALL_PREFIX`) sin permisos de administrador. El lanzador aparece
en el menú de aplicaciones; si `~/.local/bin` no está en tu `PATH`, añádelo
para usar la CLI por nombre:

```sh
export PATH="$HOME/.local/bin:$PATH"
```

**Paquete `.deb` para Debian/Ubuntu:**

```sh
sudo apt install ./upr-proxy-desktop_1.0.0_amd64.deb
```

Crea el lanzador en el menú de aplicaciones y los comandos
`upr-proxy-desktop` y `upr-proxy-cli`.

**Paquete `.tar.gz` manual:**

```sh
tar -xzf upr-proxy-desktop-linux-x86_64.tar.gz
cd upr-proxy-desktop-linux-x86_64
./install.sh
```

El icono de bandeja usa D-Bus (KSNI); en GNOME puede requerir la extensión
*AppIndicator*. La captura transparente usa `iptables`/`ip6tables` y pide
permisos con `pkexec`.

### Desde el código

Requisitos: **Rust 1.91 o superior** (el repositorio fija la herramienta con
`rust-toolchain.toml`). En Linux instala antes las dependencias del sistema:

```sh
sudo apt-get install -y libdbus-1-dev libfontconfig1-dev pkg-config
```

Compila y ejecuta la app de escritorio:

```sh
git clone https://github.com/storm2801/upr-proxy-desktop.git
cd upr-proxy-desktop
cargo run -p upr-proxy-desktop
```

Si la ventana no se dibuja en un equipo con tarjeta gráfica antigua o máquina
virtual, prueba el renderizador por software:

```sh
SLINT_BACKEND=winit-software cargo run -p upr-proxy-desktop
```

La CLI se ejecuta con `cargo run -p upr-proxy-cli -- --help`.

## Uso

1. Abre la app y escribe tu **usuario** y **contraseña** del portal.
2. Pulsa **Guardar credenciales** para guardarlas en el llavero del sistema.
3. Deja activas las opciones que necesites y pulsa **Conectar**.
4. La tarjeta hero muestra el estado, las métricas y el botón
   **Desconectar**. Si las credenciales son incorrectas verás un error claro y
   la app **no** se marcará como conectada.

Opciones de **Ajustes**:

| Opción | Qué hace |
| --- | --- |
| **Usar proxy del sistema** | Apunta HTTP y HTTPS del SO a `127.0.0.1:8081` y lo restaura al detener. |
| **Capturar tráfico de todas las apps** | Túnel TUN en Windows/macOS o `iptables` en Linux para apps que ignoran el proxy del sistema. Pide permisos de administrador al conectar. |
| **Portal al conectar** | Si el proxy no responde en la red UPR, intenta el login cautivo antes de arrancar. |
| **Cerrar a la bandeja** | El botón de cerrar oculta la ventana en vez de salir; la app sigue en la bandeja. |
| **Arranque automático** | Inicia la app oculta con el proxy conectado al iniciar sesión. |

Acciones rápidas de la tarjeta **Conexión**:

- **Probar**: abre un túnel real contra el proxy UPR y clasifica el resultado
  (OK, credenciales rechazadas, sin red/portal).
- **Portal**: login manual del portal cautivo.
- **Intranet**: abre `http://intranet.upr.edu.cu/` en el navegador.

### Bandeja y arranque automático

El menú de la bandeja muestra el estado y permite **Abrir**,
**Conectar/Desconectar**, **Portal** y **Salir** sin abrir la ventana. Al salir
desde la bandeja se restaura el proxy del sistema antes de cerrarse.

El arranque automático también se controla desde la CLI:

```sh
upr-proxy-cli --autostart status
upr-proxy-cli --autostart on
upr-proxy-cli --autostart off
```

## Captura transparente

La captura transparente intercepta el tráfico de todas las apps sin pedirle a
cada una que use un proxy. **No es una VPN ni evita las restricciones de la red
de la UPR:** solo encadena las conexiones al proxy de la UPR, igual que el
proxy del sistema y que `VpnService` en la app Android.

### Windows y macOS

Al conectar con la opción activada, la app pide permisos de administrador (UAC
en Windows, contraseña de administrador en macOS) y lanza un ayudante elevado
con el mismo ejecutable. El ayudante crea un túnel TUN IPv4 y un stack de red en
espacio de usuario:

- **Windows:** adaptador WinTun (`wintun.dll`), rutas con `route.exe` y sockets
  atados a la interfaz física con `IP_UNICAST_IF`.
- **macOS:** interfaz `utun`, rutas con `route` y sockets atados a la interfaz
  física con `IP_BOUND_IF`.

El túnel captura el tráfico IPv4 salvo redes locales (`10.0.0.0/8`,
`172.16.0.0/12`, `192.168.0.0/16`, `169.254.0.0/16`, `224.0.0.0/4`) y rutas
puntuales a los DNS del equipo y al proxy de la UPR. Luego:

- **TLS con SNI** (cualquier puerto): abre un `CONNECT` al proxy de la UPR con
  el nombre del SNI, sin descifrar TLS.
- **HTTP plano en el puerto 80**: reenvía la petición al proxy con
  `Proxy-Authorization` y URI absoluta.
- **Telegram MTProto en el 443**: abre el túnel por el proxy de la UPR probando
  primero la IP literal y luego el alias del centro de datos.
- **TCP no-TLS** que no es Telegram: se reenvía directo por la interfaz física
  para no romper SSH, correo u otros protocolos.
- **UDP**: se reenvía directo; UDP/443 (QUIC) se descarta a propósito para que
  el navegador vuelva a TLS sobre TCP y pase por el proxy.
- **IPv6** no se captura: el TUN solo configura IPv4, como en Android.

Las credenciales viajan solo por un socket TCP en `127.0.0.1` hasta el ayudante,
nunca por la línea de comandos ni por archivos. Un vigilante hijo elevado borra
las rutas si el ayudante muere de golpe. Al desconectar, el ayudante quita las
rutas en orden y cierra el TUN.

Limitaciones conocidas:

- Solo IPv4; si la red ofrece IPv6 y una app lo prefiere, esa conexión puede ir
  directa.
- TLS sin SNI (por ejemplo, `https://` con IP literal) y TCP no-TLS que no sea
  Telegram siguen directo.
- Si otra VPN o configuración cambia las rutas por defecto, la captura puede
  rechazarse o dejar de funcionar; desconecta esa VPN antes de usarla.
- Al conectar se pide permiso de administrador cada vez que se inicia la
  captura.

Si algo queda a medias tras un cierre forzado, el vigilante lo limpia. En macOS
puedes comprobar las rutas con `netstat -rn | grep 10.10.10` y en Windows con
`route print -4`; las rutas del túnel usan `10.10.10.1`/`10.10.10.2`.

### Linux

`iptables` e `ip6tables` redirigen TCP al puerto 443 hacia `127.0.0.1:18443`.
El proxy local lee el SNI del `ClientHello`, abre un `CONNECT` al proxy de la
UPR con ese nombre y reenvía el saludo tal cual, sin descifrar TLS ni cambiar
variables de entorno. El TCP/443 que no es TLS se reenvía directo a su destino
original. Las IPs conocidas de Telegram (MTProto, sin SNI) se traducen al alias
de su centro de datos y se abren por `CONNECT`.

La instalación de reglas pide permiso con `pkexec`. Un vigilante las retira
cuando la app termina, incluso si cerró de golpe. Para quitarlas a mano:

```sh
pkexec sh -c 'iptables -t nat -D OUTPUT -j UPR_PROXY 2>/dev/null || true; iptables -t nat -F UPR_PROXY 2>/dev/null || true; iptables -t nat -X UPR_PROXY 2>/dev/null || true; iptables -D OUTPUT -j UPR_PROXY_BLOCK 2>/dev/null || true; iptables -F UPR_PROXY_BLOCK 2>/dev/null || true; iptables -X UPR_PROXY_BLOCK 2>/dev/null || true; ip6tables -t nat -D OUTPUT -j UPR_PROXY_V6 2>/dev/null || true; ip6tables -t nat -F UPR_PROXY_V6 2>/dev/null || true; ip6tables -t nat -X UPR_PROXY_V6 2>/dev/null || true; ip6tables -D OUTPUT -j UPR_PROXY_BLOCK_V6 2>/dev/null || true; ip6tables -F UPR_PROXY_BLOCK_V6 2>/dev/null || true; ip6tables -X UPR_PROXY_BLOCK_V6 2>/dev/null || true'
```

## Línea de comandos

```sh
cargo run -p upr-proxy-cli -- --user TU_USUARIO --password TU_CONTRASEÑA
```

La contraseña también se puede pasar por variable de entorno:

```sh
export UPR_PROXY_PASSWORD='...'
cargo run -p upr-proxy-cli -- --user TU_USUARIO
```

Luego apunta el proxy del sistema a `127.0.0.1:8081` o prueba directo:

```sh
curl -x http://127.0.0.1:8081 https://example.com
```

Opciones:

| Opción | Por defecto | Descripción |
| --- | --- | --- |
| `--listen` | `127.0.0.1:8081` | Dirección local del proxy |
| `--upstream-host` | `proxy.upr.edu.cu` | Host del proxy de la UPR |
| `--upstream-port` | `8080` | Puerto del proxy de la UPR |
| `--user` | — | Usuario del portal |
| `--password` | — | Contraseña del portal |
| `--save-credentials` | — | Guarda las credenciales en el llavero y sigue |
| `--forget-credentials` | — | Borra las credenciales y sale |
| `--test` | — | Prueba el proxy y sale (`0` ok, `3` credenciales, `4` sin red) |
| `--diagnose` | — | Diagnóstico paso a paso de red, DNS, TCP y proxy |
| `--portal-login` | — | Inicia sesión en el portal antes de arrancar |
| `--autostart` | — | `on`, `off` o `status` del arranque automático |

Sin `--user`/`--password`, la CLI lee las credenciales del llavero del sistema:

```sh
upr-proxy-cli --save-credentials --user TU_USUARIO --password TU_CONTRASEÑA
upr-proxy-cli --test
upr-proxy-cli --diagnose
```

Las peticiones HTTP planas van directas al proxy de la UPR (no dentro de un
túnel `CONNECT`), porque Squid suele rechazar túneles al puerto 80. Para hosts
de la UPR (`proxy.upr.edu.cu`, `upstream-proxy.upr.edu.cu` o cualquier subdominio
de `upr.edu.cu`) se prueba primero la IP de respaldo `10.2.1.80` y, si falla, el
nombre configurado. Un `407` no se reintenta: es un problema de credenciales.

## Seguridad y privacidad

- **Credenciales solo en el llavero del sistema:** Keychain en macOS,
  Credential Manager en Windows y Secret Service en Linux. Nunca se escriben en
  texto plano en disco, logs, fixtures ni capturas.
- **Sin falsos positivos:** un `407` real del upstream produce un error tipado,
  visible en la interfaz y en la CLI, y bloquea la conexión.
- **Registro solo en memoria:** el buffer está acotado y se pierde al cerrar la
  app; el botón **Copiar** copia el texto de la sesión al portapapeles.
- **Ayudante elevado sin secretos en la línea de comandos:** la UI abre un
  socket en `127.0.0.1:0`, genera un testigo aleatorio y envía la configuración
  por ese socket.
- **Red segura:** el cliente del upstream usa sockets TCP directos y no consulta
  el proxy del sistema; el servidor local rechaza destinos hacia sí mismo.
- **Restauración garantizada:** el proxy del sistema se restaura al desconectar,
  al salir y en el enganche de pánico. En TUN, un vigilante borra las rutas si
  el ayudante muere de golpe.
- **Preferencias no secretas:** `prefs.json` solo guarda opciones de red y UI en
  el directorio de configuración del usuario (`~/Library/Application Support/UPR
  Proxy` en macOS, `%APPDATA%\UPR Proxy` en Windows, `~/.config/upr-proxy` en
  Linux).

### Si la app se cierra de golpe con el proxy del sistema activo

El sistema quedaría apuntando a `127.0.0.1:8081` sin nadie escuchando. Recupera
la red así:

macOS:

```sh
networksetup -setwebproxystate "Wi-Fi" off
networksetup -setsecurewebproxystate "Wi-Fi" off
```

GNOME:

```sh
gsettings set org.gnome.system.proxy mode none
```

## Desarrollo y arquitectura

```text
apps/
  desktop/        Interfaz Slint, bandeja, estado y métricas
  cli/            Modo sin interfaz
crates/
  core/           Red, upstream, proxy local, TUN/iptables, llavero, portal...
  app/            AppCore: estado, preferencias y tareas en segundo plano
installer/        Recursos de instalación (Windows, macOS, Linux)
scripts/          Empaquetado e instalación (macOS, Linux, iconos)
docs/             Arquitectura, validación y assets visuales
```

| Componente | Responsabilidad |
| --- | --- |
| `crates/core` | Configuración, upstream `CONNECT` + Basic auth, servidor local HTTP `CONNECT` + SOCKS5, captura transparente (TUN/iptables), ayudante elevado, Telegram MTProto, llavero, portal cautivo, diagnóstico y proxy del sistema |
| `crates/app` | `AppCore`, estado, preferencias y tareas en segundo plano sin depender de la UI |
| `apps/desktop` | UI Slint (`ui/app.slint`), pegamento Rust (`src/main.rs`), bandeja y renderizado |
| `apps/cli` | Cliente de línea de comandos con las mismas capacidades del núcleo |
| `scripts/` | `bundle-macos.sh`, `install-macos.sh`, `install-linux.sh`, `package-linux.sh`, `make-icon.swift` |

Las decisiones de diseño están documentadas en
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). En resumen:

- Toda la lógica de negocio vive en `crates/`; la UI solo lee estado y dispara
  callbacks.
- Un solo puerto local multiplexa HTTP `CONNECT` y SOCKS5 por el primer byte.
- El upstream nunca usa el proxy del sistema, para no crear bucles.
- Los tests no necesitan red: usan un proxy falso local que exige Basic auth y
  devuelve `407` cuando las credenciales fallan.

### Comprobaciones locales

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

La CI (`.github/workflows/ci.yml`) ejecuta formato, Clippy y tests en Ubuntu,
macOS y Windows, además de compilar y arrancar la app en Windows i686 con
renderizador software.

### Presupuestos

- `upr-proxy-desktop.exe` x64 < 12 MB, x86 < 10 MB.
- RAM en reposo < 100 MB, arranque < 1 s, CPU en reposo cerca de 0 %.
- Las animaciones se pausan cuando la ventana está oculta o minimizada.

### Empaquetado y firma

Para empaquetar la app de macOS (universal, ZIP, PKG y DMG):

```sh
scripts/bundle-macos.sh
```

`scripts/bundle-macos.sh` usa firma **ad-hoc** si no encuentra identidades
Developer ID. Para generar instaladores sin avisos de Gatekeeper, importa en el
llavero un certificado **Developer ID Application** y otro **Developer ID
Installer** (con sus claves privadas) y define:

| Variable | Uso |
| --- | --- |
| `MACOS_NOTARY_APPLE_ID` | Apple ID de la cuenta Apple Developer |
| `MACOS_NOTARY_TEAM_ID` | Team ID de 10 caracteres |
| `MACOS_NOTARY_PASSWORD` | Contraseña de aplicación de Apple ID |

Con esas tres variables el script firma app y PKG, notariza y grapalea la app,
el PKG y el DMG (`xcrun notarytool` + `xcrun stapler`). Para pruebas locales sin
notarizar: `MACOS_SKIP_NOTARY=1`.

En GitHub Actions, el job de macOS importa automáticamente los certificados si
existen estos secretos del repositorio:

- `MACOS_CERTIFICATES_P12`: archivo `.p12` con ambos certificados y sus claves
  privadas, codificado en base64 (`base64 -i certs.p12`).
- `MACOS_CERTIFICATES_PASSWORD`: contraseña del `.p12`.
- `MACOS_NOTARY_APPLE_ID`, `MACOS_NOTARY_TEAM_ID`, `MACOS_NOTARY_PASSWORD`.

Si los secretos no existen, el workflow sigue produciendo artefactos con firma
ad-hoc (macOS mostrará el aviso de Gatekeeper). Las etiquetas `desktop-v*`
disparan `.github/workflows/release.yml`, que comprueba que la etiqueta coincide
con la versión del workspace, compila macOS, Linux y Windows, calcula
`SHA256SUMS.txt` y publica la release en GitHub.

## Validación

- **Pruebas automáticas:** `cargo test --locked --workspace` cubre núcleo,
  app, CLI, proxy falso, HTTP `CONNECT`, SOCKS5, credenciales, túnel y
  utilidades. La CI compila en macOS, Ubuntu, Windows x64 e i686.
- **Presupuesto de recursos:** comprobado en macOS con la app de depuración
  usando upstream simulado (sin tocar proxy del sistema ni preferencias).
- **Red del campus en macOS:** probada con la release `0.5.3` en la red de la
  UPR (conexión, prueba del proxy, proxy local `127.0.0.1:8081`, captura
  transparente, proxy del sistema y copia del registro). Resultados en
  [docs/VALIDACION-CAMPUS.md](docs/VALIDACION-CAMPUS.md).
- **Validación real:** el usuario confirmó el funcionamiento completo en
  Windows 10 y 11 (x64/x86) y en Linux x86_64, incluida la bandeja. En macOS se
  verificó la bandeja `0.5.4` con el logo y los estados conectado/desconectado,
  y la interfaz `1.0.0` con las animaciones y el diálogo «Acerca de». Las
  listas de comprobación están en
  [docs/VALIDACION-WINDOWS.md](docs/VALIDACION-WINDOWS.md),
  [docs/VALIDACION-LINUX.md](docs/VALIDACION-LINUX.md) y
  [docs/VALIDACION-CAMPUS.md](docs/VALIDACION-CAMPUS.md).

Para pruebas seguras: usa el upstream simulado cuando sea posible, no cambies
VPN, rutas ni configuración de red para «hacer pasar» una prueba y respalda el
SHA-256 de `prefs.json` antes de ejecutar la app.

## Aplicación móvil (Android)

La app Android original **no está en este repositorio**. Vive en:

- Código fuente: **[storm2801/upr-proxy](https://github.com/storm2801/upr-proxy)**
- APK firmado y releases:
  **[storm2801/upr-proxy/releases/latest](https://github.com/storm2801/upr-proxy/releases/latest)**

Allí encontrarás la VPN local `VpnService`, el login automático del portal, las
actualizaciones firmadas y el APK listo para instalar. UPR Proxy Desktop comparte
la misma idea y el mismo flujo de red, adaptado a macOS, Windows y Linux.

## Colaboradores

| Colaborador | Aportes |
| --- | --- |
| **[@storm2801](https://github.com/storm2801)** — Héctor Manuel | Idea, desarrollo del núcleo y de la app de escritorio en Rust + Slint, empaquetado multiplataforma, CI y aplicación original para Android. |
| **[@m4rc3lex](https://github.com/m4rc3lex)** — Marcel | Colaborador en Linux: validación de arquitectura, corrección del arranque automático, portapapeles en Wayland, respaldo del proxy UPR, captura TLS transparente con `iptables` y enrutado de Telegram MTProto por el proxy. |

¿Quieres aparecer aquí? Los PRs revisados y fusionados se reconocen en esta
tabla y en el historial de git.

## Contribuir

Las contribuciones son bienvenidas. Antes de abrir un PR:

1. Lee [CONTRIBUTING.md](CONTRIBUTING.md), incluida la tabla de coordinación y
   las reglas de pruebas seguras.
2. Abre un issue (o usa la plantilla correspondiente) si el cambio es grande o
   toca archivos compartidos.
3. Crea una rama desde `main`, haz commits con Conventional Commits y ejecuta
   `cargo fmt`, `cargo clippy` y `cargo test`.
4. Explica en el PR qué cambia, cómo lo probaste y si afecta a Windows x64/x86,
   macOS o Linux.

Los cambios de código entran por PR; no se hace `push --force` ni se reescribe
historia publicada. `main` es la rama estable.

## Licencia

[MIT](LICENSE). La tipografía **Outfit** se incluye bajo la SIL Open Font
License 1.1; el texto de la licencia está en
[`apps/desktop/assets/fonts-outfit/OFL.txt`](apps/desktop/assets/fonts-outfit/OFL.txt).
El logotipo y el icono de la aplicación forman parte de este repositorio.
