<div align="center">

<img src="docs/assets/banner.svg" alt="UPR Proxy Desktop: tu red universitaria, sin fricción" width="100%">

<br>

[![CI](https://github.com/storm2801/upr-proxy-desktop/actions/workflows/ci.yml/badge.svg)](https://github.com/storm2801/upr-proxy-desktop/actions/workflows/ci.yml)
[![Release](https://github.com/storm2801/upr-proxy-desktop/actions/workflows/release.yml/badge.svg)](https://github.com/storm2801/upr-proxy-desktop/actions/workflows/release.yml)
[![Última versión](https://img.shields.io/github/v/release/storm2801/upr-proxy-desktop?label=release&color=1F9D55)](https://github.com/storm2801/upr-proxy-desktop/releases/latest)
[![Licencia MIT](https://img.shields.io/github/license/storm2801/upr-proxy-desktop?color=1F9D55)](LICENSE)
[![Rust 1.91+](https://img.shields.io/badge/Rust-1.91%2B-1F9D55?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![UI Slint](https://img.shields.io/badge/UI-Slint-2379F4)](https://slint.dev)
[![Plataformas](https://img.shields.io/badge/plataformas-macOS%20%7C%20Windows%20%7C%20Linux-1F9D55)](#instalación)

</div>

## Instalación rápida

Descargas oficiales: [Releases · última versión](https://github.com/storm2801/upr-proxy-desktop/releases/latest).
Cada release incluye `SHA256SUMS.txt` para verificar la integridad.

### macOS 11+ (Apple Silicon e Intel)

```sh
curl -fsSL https://raw.githubusercontent.com/storm2801/upr-proxy-desktop/main/scripts/install-macos.sh | bash
```

### Windows 10/11 (x64 y x86)

Instalador gratuito de una línea para x64 (PowerShell):

```powershell
powershell -ExecutionPolicy Bypass -Command "irm https://raw.githubusercontent.com/storm2801/upr-proxy-desktop/main/scripts/install-windows.ps1 | iex"
```

O descarga [`UPR-Proxy-1.2.7-windows-setup.exe`](https://github.com/storm2801/upr-proxy-desktop/releases/download/desktop-v1.2.7/UPR-Proxy-1.2.7-windows-setup.exe) y ejecútalo.

### Linux (x86_64 y arm64)

```sh
curl -fsSL https://raw.githubusercontent.com/storm2801/upr-proxy-desktop/main/scripts/install-linux.sh | bash
```

Los instaladores de macOS, Windows y Linux descargan la última release,
verifican su SHA-256 y dejan la app lista sin pedir permisos de administrador.
Más opciones en [Instalación](#instalación).

## ¿Qué es?

La red de la UPR obliga a salir por `proxy.upr.edu.cu:8080` con autenticación
Basic del portal. Muchas herramientas (git, cargo, npm, algunas apps) no
manejan bien proxies autenticados o ignoran el proxy del sistema.

**UPR Proxy Desktop** levanta un proxy local sin autenticación en
`127.0.0.1:8081` y encadena todo el tráfico al proxy de la UPR con tus
credenciales del portal. Funciona en **macOS, Windows y Linux**.

> **¿Buscas la app móvil o el APK?**
> Vive en **[storm2801/upr-proxy](https://github.com/storm2801/upr-proxy)**.
> Este repositorio es solo la versión de escritorio.

**Estado actual:** versión estable **1.2.7**. Incluye el actualizador firmado:
la app avisa de nuevas versiones al abrir y las instala tras verificar la firma
Ed25519 del manifiesto y el SHA-256 del artefacto. Quien venga de 1.0.7 o
anterior debe instalar 1.2.7 una vez de forma manual; desde ahí las siguientes
actualizaciones se avisan e instalan desde la app. Si acabas de instalar a mano,
verás un aviso en la ventana que lo explica. La 1.2.7 activa el LinkedIn de
Héctor en «Acerca de», estrena capturas y un GIF renovados y documenta paso a
paso cómo abrir la app si Gatekeeper la bloquea.

### Funciones principales

- Proxy local **HTTP `CONNECT` + SOCKS5** en `127.0.0.1:8081`.
- Autenticación **Basic** contra el proxy de la UPR, con respaldo por IP
  `10.2.1.80`.
- **Verificación previa real** antes de conectar: si el upstream responde
  `407`, se muestra el error y nunca aparece un falso «Conectado».
- Credenciales guardadas únicamente en el **llavero del sistema** (Keychain,
  Credential Manager, Secret Service).
- **Auto-login del portal cautivo** cuando la red aún no autoriza la salida.
- **Proxy del sistema** activado y restaurado automáticamente.
- **Captura transparente** de todas las apps con túnel TUN en Windows/macOS y
  `iptables`/`ip6tables` en Linux (TCP/80 y TCP/443).
- Enrutado de **Telegram MTProto** por el proxy de la UPR (captura transparente,
  `CONNECT` HTTP y SOCKS5), con alias de data center cuando el proxy rechaza IPs
  literales.
- **Variables de terminal** listas para `eval "$(upr-proxy-cli --env)"` en
  bash/zsh, fish, PowerShell y `cmd.exe`.
- **Bandeja del sistema** con estados visibles, arranque automático y modo
  oculto `--hidden`.
- Interfaz Slint con estética bento, **tema oscuro por defecto** y modo claro
  opcional, métricas en vivo, registro en memoria y diálogo «Acerca de».
- Instaladores: **PKG/DMG/ZIP** en macOS, **Setup `.exe` y ZIP portables** en
  Windows, **`.deb` y `.tar.gz`** en Linux (x86_64 y arm64).
- **Accesibilidad**: roles y etiquetas para lector de pantalla, foco por
  teclado, **Reducir movimiento** en Ajustes y contrastes AA.
- **Diagnóstico sanitizado** exportable desde **Registro**, sin usuario,
  contraseña ni tokens.
- **Recuperación de red**: diario `recovery.json`, bloqueo de instancia única y
  supervisor cada 20 s ante cambios de WiFi/cable, suspensión o cierres.
- **Actualizador firmado** con manifiesto Ed25519 y SHA-256: aviso al abrir,
  comprobación manual en «Acerca de» y actualización automática por plataforma.
  Detalles en [docs/ACTUALIZACIONES.md](docs/ACTUALIZACIONES.md).
- **Preguntas frecuentes** en [docs/FAQ.md](docs/FAQ.md) y en «Acerca de».

## Interfaz

<div align="center">
  <img src="docs/assets/demo.gif" alt="Vista animada: inicio sin conexión, cambio a modo claro y «Acerca de» con los creadores" width="820">
</div>

| Sin conexión (tema oscuro) | Modo claro |
| --- | --- |
| ![Interfaz sin conexión](docs/assets/screenshots/inicio.webp) | ![Interfaz en modo claro](docs/assets/screenshots/claro.webp) |

| «Acerca de» (oscuro) | «Acerca de» (claro) |
| --- | --- |
| ![Diálogo Acerca de en tema oscuro](docs/assets/screenshots/acerca-de.webp) | ![Diálogo Acerca de en tema claro](docs/assets/screenshots/acerca-de-claro.webp) |

Capturas de la app real apuntando a `proxy.upr.edu.cu:8080` fuera de la red de
la UPR: muestran el estado «Sin conexión» real. La imagen de una conexión real
al campus se añadirá cuando haya acceso a la red de la UPR; el estado
«Conectado» no se simula.

La ventana incluye tarjeta de estado con botón Conectar/Desconectar, ajustes
de conexión, métricas en vivo, registro de sesión en memoria y menú en la
bandeja del sistema. La ventana abre a `1060×780`; en tamaños menores el
contenido puede recortarse.

## Instalación

Todas las descargas oficiales están en
[Releases](https://github.com/storm2801/upr-proxy-desktop/releases/latest) e
incluyen `SHA256SUMS.txt`.

| Plataforma | Artefacto principal | Otros artefactos |
| --- | --- | --- |
| macOS 11+ (universal) | `UPR-Proxy-1.2.7-macos.zip` | `UPR-Proxy-1.2.7-macos.dmg`, `UPR-Proxy-1.2.7-macos.pkg` |
| Windows 10/11 x64 | `UPR-Proxy-1.2.7-windows-setup.exe` | `upr-proxy-desktop-windows-x86_64.zip` |
| Windows 10/11 x86 | `UPR-Proxy-1.2.7-windows-setup.exe` | `upr-proxy-desktop-windows-i686.zip` |
| Linux x86_64 | `upr-proxy-desktop_1.2.7_amd64.deb` | `upr-proxy-desktop-linux-x86_64.tar.gz` |
| Linux arm64 | `upr-proxy-desktop_1.2.7_arm64.deb` | `upr-proxy-desktop-linux-aarch64.tar.gz` |

### macOS

```sh
curl -fsSL https://raw.githubusercontent.com/storm2801/upr-proxy-desktop/main/scripts/install-macos.sh | bash
```

**Este es el método principal y recomendado en macOS.** El script descarga la
última release, verifica su SHA-256, copia `UPR Proxy.app` a `/Applications` (o
`~/Applications`), quita la cuarentena y la registra en Launchpad/Spotlight.
Opciones: `--local` y `--no-open`.

La firma es **ad-hoc** y no está notarizada, para no depender de una cuenta de
pago de Apple Developer. Como el comando `curl` no marca el archivo en
cuarentena y el instalador ejecuta `xattr -cr`, este método abre la app sin
avisos de Gatekeeper.

Si prefieres instalar a mano con `UPR-Proxy-1.2.7-macos.dmg`, `.pkg` o el ZIP
descargado desde el navegador, macOS puede bloquearlo con «Apple could not
verify…». Para abrirlo:

1. En el aviso de Gatekeeper, pulsa **Listo** (o **Done** en inglés). Ese
   aviso solo ofrece mover a la papelera; no permite abrir la app directamente.
2. Abre **Ajustes del Sistema → Privacidad y seguridad**.
3. Baja hasta la sección **Seguridad** y pulsa **Abrir de todos modos** junto al
   aviso de UPR Proxy.
4. Autentica con Touch ID o tu contraseña y confirma **Abrir de todos modos**.
5. Vuelve a abrir el `.pkg` (o la app) e instálalo.

Como alternativa en Terminal, quita la cuarentena:

```sh
xattr -dr com.apple.quarantine "/Applications/UPR Proxy.app"
```

Requiere **macOS 11 o superior**. Binario universal (Apple Silicon e Intel).

### Windows

Instalación gratuita sin permisos de administrador para x64. Descarga el ZIP
portable oficial, verifica su SHA-256, quita la marca de Internet con
`Unblock-File` y copia la app a `%LOCALAPPDATA%\Programs\UPR Proxy` con acceso
directo en el menú Inicio:

```powershell
powershell -ExecutionPolicy Bypass -Command "irm https://raw.githubusercontent.com/storm2801/upr-proxy-desktop/main/scripts/install-windows.ps1 | iex"
```

Opciones del script local: `-Local`, `-NoOpen` y `-Help`. Variables:
`UPR_PROXY_TAG`, `UPR_PROXY_LOCAL_ZIP` y `UPR_PROXY_INSTALL_DIR`.

También puedes descargar
**[`UPR-Proxy-1.2.7-windows-setup.exe`](https://github.com/storm2801/upr-proxy-desktop/releases/download/desktop-v1.2.7/UPR-Proxy-1.2.7-windows-setup.exe)**
y ejecútalo. Instala app gráfica y CLI, elige x64/x86, crea accesos directos e
incluye `wintun.dll` y desinstalador. Hay portables para x64 y x86.

Los ejecutables no llevan firma Authenticode de pago. Si SmartScreen avisa con
el `setup.exe` descargado desde el navegador, pulsa **Más información →
Ejecutar de todas formas**. El instalador gratuito evita ese aviso al quitar la
marca de Internet.

Con la captura transparente activa, Windows pide permisos de administrador
(UAC). Requiere **Windows 10 u 11**.

### Linux

```sh
# x86_64
sudo apt install ./upr-proxy-desktop_1.2.7_amd64.deb
# arm64
sudo apt install ./upr-proxy-desktop_1.2.7_arm64.deb
```

O con el paquete portable (`x86_64` o `aarch64`):

```sh
tar -xzf upr-proxy-desktop-linux-x86_64.tar.gz
cd upr-proxy-desktop-linux-x86_64
./install.sh
```

Los `.deb` se compilan sobre Ubuntu 22.04 (glibc 2.35) para ambas
arquitecturas. El icono de bandeja usa D-Bus (KSNI); en GNOME puede requerir la
extensión *AppIndicator*. El proxy del sistema usa `gsettings` en GNOME y
`kwriteconfig` en KDE/Plasma. La captura transparente usa
`iptables`/`ip6tables` y pide permisos con `pkexec`; requiere un agente de
polkit y esos comandos disponibles. En Arch/derivadas:

```sh
sudo pacman -S iptables polkit
```

Si falta alguna dependencia, la app muestra un error claro y no activa la
captura. «Copiar» en el registro funciona en Wayland (`wl-copy`) y en X11
(`xclip` o `xsel`).

### Desde el código

Requiere **Rust 1.91 o superior**. En Linux instala antes las dependencias:

```sh
sudo apt-get install -y libdbus-1-dev libfontconfig1-dev pkg-config
```

```sh
git clone https://github.com/storm2801/upr-proxy-desktop.git
cd upr-proxy-desktop
cargo run -p upr-proxy-desktop
```

La CLI se ejecuta con `cargo run -p upr-proxy-cli -- --help`.

## Uso

1. Abre la app y escribe tu **usuario** y **contraseña** del portal.
2. Pulsa **Guardar credenciales** para guardarlas en el llavero del sistema.
3. Deja activas las opciones que necesites y pulsa **Conectar**.
4. La tarjeta muestra el estado y las métricas. Si las credenciales son
   incorrectas verás un error claro y la app **no** se marcará como conectada.

| Opción | Qué hace |
| --- | --- |
| **Usar proxy del sistema** | Apunta HTTP y HTTPS del SO a `127.0.0.1:8081` y lo restaura al detener. |
| **Capturar tráfico de todas las apps** | Túnel TUN en Windows/macOS o `iptables`/`ip6tables` (TCP/80 y 443) en Linux. Pide permisos de administrador al conectar. |
| **Portal al conectar** | Si el proxy no responde en la red UPR, intenta el login cautivo antes de arrancar. |
| **Cerrar a la bandeja** | El botón de cerrar oculta la ventana en vez de salir. |
| **Arranque automático** | Inicia la app oculta con el proxy conectado al iniciar sesión. |

Acciones rápidas: **Probar** (túnel real contra el proxy UPR), **Portal** (login
manual) e **Intranet** (`http://intranet.upr.edu.cu/`).

La bandeja permite **Abrir**, **Conectar/Desconectar**, **Portal** y **Salir**.
El arranque automático también se controla con:

```sh
upr-proxy-cli --autostart status
upr-proxy-cli --autostart on
upr-proxy-cli --autostart off
```

### Recuperación y conexión estable

Antes de cambiar el proxy del sistema o activar la captura transparente, la
app guarda en `recovery.json` (dentro de su carpeta de configuración) una
instantánea de los ajustes de red anteriores. Ese diario no contiene usuario,
contraseña ni tokens.

- Si la app se cierra de golpe (`kill -9`, corte de luz, reinicio) o se
  suspende el equipo, al volver a abrirla se limpian las reglas de captura
  huérfanas y se restaura el proxy del sistema que había antes. Si la
  restauración falla, el diario se conserva y se reintenta en el siguiente
  arranque, con un aviso claro.
- Solo puede haber una instancia activa. Una segunda ventana no restaura el
  diario ni toca la red y muestra un aviso.
- Mientras está conectada, la app comprueba cada 20 segundos el proxy de la
  UPR, la captura transparente y el proxy del sistema. Al cambiar de WiFi o
  cable, al reanudar tras una suspensión o si el proxy local se cae, revalida
  y reintenta con esperas crecientes. El detalle técnico queda en el registro
  y en el diagnóstico exportado; la tarjeta muestra un aviso comprensible y
  el siguiente paso.
- Si el proxy local se reinicia solo, se restaura primero la red y se vuelve a
  activar el proxy del sistema y la captura cuando el nuevo proxy local está
  listo.

## Captura transparente

Intercepta el tráfico de todas las apps sin configurar cada una. **No es una
VPN ni evita las restricciones de la red de la UPR:** solo encadena las
conexiones al proxy de la UPR.

- **Windows y macOS:** túnel TUN IPv4 (`wintun.dll` / `utun`) con TLS por SNI,
  HTTP plano con autenticación, Telegram MTProto y UDP directo (QUIC se
  descarta).
- **Linux:** `iptables`/`ip6tables` redirigen TCP/443 y TCP/80 a
  `127.0.0.1:18443`; el proxy lee el SNI sin descifrar TLS y reenvía HTTP plano
  con autenticación. Requiere `iptables`, `ip6tables` y `pkexec`/polkit; si
  faltan, se muestra el error sin activar la captura.
- Solo IPv4. TLS sin SNI y TCP no-TLS que no sea Telegram van directo.
- Al conectar se pide permiso de administrador cada vez. Si hay otra VPN que
  cambia las rutas, desconéctala antes.
- En macOS se puede comprobar con `netstat -rn | grep 10.10.10` y en Windows con
  `route print -4` (rutas del túnel: `10.10.10.1`/`10.10.10.2`).

Más detalle técnico en [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Terminal: git, curl, paquetes y Telegram

La terminal puede salir por el proxy de la UPR de dos formas. Elige una según
el caso; no hace falta configurar cada herramienta.

### 1. Captura transparente (recomendado)

Con **«Capturar tráfico de todas las apps»** activado, los comandos de terminal
salen por el proxy sin exportar variables:

- **macOS y Windows:** el TUN captura el TCP IPv4 de la terminal. Funcionan
  `git` con remotos HTTPS, `curl`, `gh`, `brew`, `npm`, `cargo`, `sudo` y
  clientes de Telegram.
- **Linux:** `iptables`/`ip6tables` capturan TCP/443 y TCP/80. Funcionan
  `git` con remotos HTTPS, `curl`, `gh`, `pacman`, `paru`/`yay`, `brew`,
  `npm`, `cargo` y `sudo pacman` sin configurar nada más. Instala antes
  `iptables` y `polkit` (`pkexec`) si tu distribución no los trae.
- `sudo` no pierde la conexión porque la captura es a nivel de red.
- **SSH no va por el proxy HTTP:** `git@github.com:...` usa el puerto 22.
  Configura tus remotos con HTTPS (`https://github.com/...`) o reescríbelos
  con `git config --global url."https://github.com/".insteadOf "git@github.com:"`.
- En Linux solo se capturan TCP/80 y TCP/443. Otros puertos siguen directos.
- Si hay otra VPN activa que cambie las rutas, desconéctala mientras uses la
  captura transparente.

### 2. Proxy por variables de entorno

Útil sin permisos de administrador, en CI/contenedores o cuando otra VPN
impide la captura transparente. Arranca el proxy local en una terminal:

```sh
upr-proxy-cli --user TU_USUARIO --password TU_CONTRASEÑA
```

En cada terminal donde quieras usar herramientas que respetan las variables de
proxy (`curl`, `git`, `gh` y la mayoría de CLIs) carga las variables apuntando
al proxy local:

```sh
# bash / zsh
eval "$(upr-proxy-cli --env)"
```

```fish
# fish
upr-proxy-cli --env fish | source
```

```powershell
# PowerShell
upr-proxy-cli --env powershell | Invoke-Expression
```

```bat
:: cmd.exe
for /f "delims=" %i in ('upr-proxy-cli --env cmd') do %i
```

El comando imprime `HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY` y `NO_PROXY` (y sus
variantes en minúsculas) con `http://127.0.0.1:8081`. Las variables solo duran
esa sesión de terminal.

Comprobaciones rápidas en otra terminal:

```sh
curl -I https://github.com
curl -I http://example.com
git ls-remote https://github.com/storm2801/upr-proxy-desktop.git HEAD
```

Para `git`, `curl`, `gh`, `brew`, `pacman`, `paru`/`yay`, `npm`, `cargo` y
`sudo`, usa la captura transparente. El modo por variables depende de que cada
herramienta lea `HTTP_PROXY`/`HTTPS_PROXY`; si una la ignora, no pasa por el
proxy local.

Notas importantes del modo por variables:

- **`sudo` suele borrar las variables de entorno.** Usa `sudo -E` si tu
  política de `sudoers` lo permite; si no, usa la captura transparente, que no
  depende de variables.
- **Git:** usa remotos HTTPS. `git@github.com:...` (SSH) no lee `HTTPS_PROXY`.
- **Telegram:** los clientes que permiten proxy HTTP o SOCKS5 pueden apuntar a
  `127.0.0.1:8081`. Las IPs MTProto conocidas se traducen al alias del data
  center cuando el proxy de la UPR rechaza la IP literal. Con captura
  transparente funciona sin configurar nada.
- `NO_PROXY` excluye `localhost`, `127.0.0.1` y `::1` para no enviar tráfico
  local al proxy.

## Línea de comandos

```sh
upr-proxy-cli --user TU_USUARIO --password TU_CONTRASEÑA
```

Sin `--user`/`--password`, la CLI lee las credenciales del llavero:

```sh
upr-proxy-cli --save-credentials --user TU_USUARIO --password TU_CONTRASEÑA
upr-proxy-cli --test
upr-proxy-cli --diagnose
```

Opciones principales:

| Opción | Descripción |
| --- | --- |
| `--listen` | Dirección local del proxy (`127.0.0.1:8081` por defecto) |
| `--upstream-host` / `--upstream-port` | Proxy de la UPR (`proxy.upr.edu.cu`, `8080`) |
| `--user` / `--password` | Usuario y contraseña del portal |
| `--save-credentials` / `--forget-credentials` | Guarda o borra credenciales en el llavero |
| `--test` / `--diagnose` | Prueba el proxy o muestra un diagnóstico |
| `--portal-login` | Inicia sesión en el portal antes de arrancar |
| `--autostart` | `on`, `off` o `status` del arranque automático |
| `--env [shell]` | Imprime variables de proxy para `sh` (por defecto), `fish`, `powershell` o `cmd` y sale |

## Seguridad y privacidad

- **Credenciales solo en el llavero del sistema**, nunca en disco, logs ni
  argumentos de línea de comandos.
- **Sin falsos positivos:** un `407` real del upstream produce un error visible
  y bloquea la conexión.
- **Registro solo en memoria**, acotado y perdido al cerrar la app.
- **Red segura:** el cliente upstream no usa el proxy del sistema y el servidor
  local rechaza destinos hacia sí mismo.
- **Restauración garantizada** del proxy del sistema al desconectar, salir o
  ante un pánico. `recovery.json` solo guarda ajustes de red no secretos
  (servidores, puertos, exclusiones y estados), se escribe de forma atómica con
  permisos `0600` en Unix y se conserva hasta que la restauración tiene éxito.
- `prefs.json` solo guarda opciones de red y UI en el directorio de
  configuración del usuario.
- Sin telemetría ni analíticas. Los datos que salen del equipo van solo al
  proxy de la UPR, al portal cautivo y a GitHub Releases para comprobar
  actualizaciones. Detalles en [PRIVACY.md](PRIVACY.md) y [SECURITY.md](SECURITY.md).

## Desarrollo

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

La lógica de negocio vive en `crates/`; la UI Slint solo lee estado y dispara
callbacks. Los tests usan un proxy falso local que exige Basic auth y no
necesitan red.

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

Guía de contribución, empaquetado y firma: [CONTRIBUTING.md](CONTRIBUTING.md).
Código de conducta: [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
Preguntas frecuentes: [docs/FAQ.md](docs/FAQ.md).
Decisiones técnicas: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
Términos, privacidad y avisos de terceros: [TERMS.md](TERMS.md),
[PRIVACY.md](PRIVACY.md), [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Validación

- **Pruebas automáticas:** `cargo test --locked --workspace` cubre núcleo, app,
  CLI, proxy falso, HTTP `CONNECT`, SOCKS5, credenciales y túnel. La CI compila
  en macOS, Ubuntu, Windows x64 e i686.
- **Red del campus en macOS:** probada en la red de la UPR con resultados en
  [docs/VALIDACION-CAMPUS.md](docs/VALIDACION-CAMPUS.md).
- **Validación real de versiones anteriores:** Windows 10/11 (x64/x86) y
  Linux x86_64 confirmados; en macOS se verificaron bandeja, interfaz y
  «Acerca de». La lista de comprobaciones para **1.2.7** está en
  [docs/VALIDACION-WINDOWS.md](docs/VALIDACION-WINDOWS.md),
  [docs/VALIDACION-LINUX.md](docs/VALIDACION-LINUX.md) y
  [docs/VALIDACION-CAMPUS.md](docs/VALIDACION-CAMPUS.md); la prueba manual en
  dispositivo real de 1.2.7 queda pendiente.

## Aplicación móvil (Android)

La app Android original vive en **[storm2801/upr-proxy](https://github.com/storm2801/upr-proxy)**.
Su APK firmado se descarga desde
[Releases](https://github.com/storm2801/upr-proxy/releases/latest).

## Contribuir

Las contribuciones son bienvenidas. Lee [CONTRIBUTING.md](CONTRIBUTING.md),
crea una rama desde `main`, usa Conventional Commits y ejecuta `cargo fmt`,
`cargo clippy` y `cargo test`. `main` es la rama estable; no se hace
`push --force` ni se reescribe historia publicada.

## Créditos

Creadores:

- **Héctor Manuel Gutiérrez** — [@storm2801](https://github.com/storm2801)
- **Marcel Expósito del Collado** — [@m4rc3lex](https://github.com/m4rc3lex)

## Licencia

Código bajo licencia [MIT](LICENSE) © 2026 storm2801. Traducción de referencia
en [LICENSE.es.md](LICENSE.es.md).

La tipografía **Outfit** y la tipografía **Inter** se incluyen bajo la SIL Open
Font License 1.1; los textos están en
[`apps/desktop/assets/fonts-outfit/OFL.txt`](apps/desktop/assets/fonts-outfit/OFL.txt)
y [`apps/desktop/assets/fonts/OFL.txt`](apps/desktop/assets/fonts/OFL.txt).
**Slint** se usa bajo sus licencias GPL-3.0-only, Royalty-free 2.0 o comercial,
y **Wintun** bajo la licencia de binarios precompilados de WireGuard LLC. El
detalle está en [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Al usar, compilar o distribuir el proyecto aceptas [TERMS.md](TERMS.md); el
tratamiento de datos se describe en [PRIVACY.md](PRIVACY.md).
