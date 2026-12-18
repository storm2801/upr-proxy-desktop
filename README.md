# UPR Proxy Desktop

[![CI](https://github.com/storm2801/upr-proxy-desktop/actions/workflows/ci.yml/badge.svg)](https://github.com/storm2801/upr-proxy-desktop/actions/workflows/ci.yml)
[![Release](https://github.com/storm2801/upr-proxy-desktop/actions/workflows/release.yml/badge.svg)](https://github.com/storm2801/upr-proxy-desktop/actions/workflows/release.yml)
![Versión](https://img.shields.io/badge/versi%C3%B3n-0.5.1-1E7D44)
![Hecho con Slint](https://img.shields.io/badge/hecho%20con-Slint-2379F4)
![Plataformas](https://img.shields.io/badge/plataformas-macOS%20%7C%20Linux%20%7C%20Windows-1E7D44)

Proxy local para la red de la Universidad de Pinar del Río (UPR), escrito en Rust
y multiplataforma: macOS, Linux y Windows. La interfaz está hecha con
[Slint](https://slint.dev).

El proxy de la UPR pide autenticación Basic y solo permite salir por
`proxy.upr.edu.cu:8080`. Esta aplicación levanta un proxy local sin
autenticación en `127.0.0.1:8081` y encadena todo el tráfico al upstream con tus
credenciales del portal.

## Créditos

- **@storm2801** — idea, desarrollo y aplicación original para Android.

Este repositorio es la versión de escritorio. La app Android vive en
[storm2801/upr-proxy](https://github.com/storm2801/upr-proxy).

## Estado

`0.5.1`. Aplicación de escritorio completa con interfaz Slint rediseñada
(bento oscuro, tipografía Outfit, máscara de contraseña propia y haz de luz en
la tarjeta hero); el actualizador firmado queda para la siguiente versión.

- [x] Proxy local HTTP `CONNECT`
- [x] Proxy local SOCKS5 en el mismo puerto
- [x] Autenticación Basic contra el proxy de la UPR
- [x] Error de credenciales tipado, nunca un falso "conectado"
- [x] Credenciales en el llavero del sistema
- [x] Auto-login del portal cautivo
- [x] Ventana gráfica con estado, métricas y accesos rápidos
- [x] Activación y restauración del proxy del sistema
- [x] Captura transparente de todas las apps en Windows y macOS (túnel TUN con `wintun.dll`/`utun`) y en Linux (`iptables`)
- [x] Bandeja del sistema con menú rápido
- [x] Arranque automático al iniciar sesión (macOS, GNOME, Windows)
- [x] Instaladores: PKG/DMG en macOS, `.deb` en Linux y Setup `.exe` en Windows
- [x] `.app` universal, ZIP y firma ad-hoc
- [ ] Actualizador firmado

## Instalación

### macOS

**Instalación gratis, sin cuenta Apple Developer y sin avisos de Gatekeeper.**
Con el repositorio clonado:

```sh
scripts/install-macos.sh
```

El script descarga el ZIP oficial de la release, verifica su SHA-256, extrae
`UPR Proxy.app`, borra la cuarentena y la copia a `/Aplicaciones` (o a
`~/Aplicaciones` si no hay permisos). Después la registra en Launchpad/Spotlight
y la abre. No necesita firma de pago: evita el aviso porque el archivo no se
descarga desde el navegador.

Si el repo es privado, `install-macos.sh` usa `gh` autenticado
(`gh auth login`). También puedes descargar e instalar a mano sin cuarentena:

```sh
gh release download desktop-v0.5.1 --repo storm2801/upr-proxy-desktop \
  --pattern UPR-Proxy-0.5.1-macos.zip --pattern SHA256SUMS.txt
shasum -a 256 -c SHA256SUMS.txt --ignore-missing
ditto -x -k UPR-Proxy-0.5.1-macos.zip /tmp/upr-unzip
xattr -cr "/tmp/upr-unzip/UPR Proxy.app"
ditto "/tmp/upr-unzip/UPR Proxy.app" "/Applications/UPR Proxy.app"
```

Cuando el repo sea público, también vale sin `gh`:

```sh
curl -fsSL https://raw.githubusercontent.com/storm2801/upr-proxy-desktop/main/scripts/install-macos.sh | bash
```

**Instalador DMG/PKG.** Descarga `UPR-Proxy-0.5.1-macos.dmg` desde
[Releases](https://github.com/storm2801/upr-proxy-desktop/releases), ábrelo y
ejecuta el `.pkg` que contiene. El instalador copia la app a `/Aplicaciones` y
la registra en Launchpad y Spotlight; no hace falta arrastrar nada.

También se publica `UPR-Proxy-0.5.1-macos.pkg` suelto y el ZIP de la `.app`.

La firma es **ad-hoc**, no notarizada: macOS bloquea la primera apertura con
«Apple could not verify…». Pulsa **Done**, abre **Ajustes del Sistema →
Privacidad y seguridad**, baja hasta Seguridad y pulsa **Abrir de todos modos**
(en macOS 15+ ya no basta con clic derecho → Abrir). También puedes instalarlo
desde Terminal:

```sh
sudo installer -pkg "/Volumes/UPR Proxy 0.5.1/UPR-Proxy-0.5.1-macos.pkg" -target /
```

Quitar la cuarentena de la app ya instalada:

```sh
xattr -dr com.apple.quarantine "/Applications/UPR Proxy.app"
```

La versión instalada en `/Aplicaciones` funciona sin ese aviso. Las releases
firmadas con Developer ID y notarizadas por Apple se generan automáticamente
cuando el repositorio tiene configurados los secretos de firma (ver
[Empaquetado y firma](#empaquetado-y-firma)).

Otras apps de GitHub no piden cuenta de pago porque suelen distribuirse por
Homebrew, con `curl`, compiladas desde el código fuente o firmadas por un
desarrollador con cuenta Apple Developer; la nuestra se puede instalar gratis
con `scripts/install-macos.sh`.

Requiere macOS 11 o superior. El binario es universal (Apple Silicon e Intel).
Cada release incluye `SHA256SUMS.txt` para verificar las descargas.

### Windows

Descarga `UPR-Proxy-0.5.1-windows-setup.exe` y ejecútalo: instala la app y la
CLI, crea los accesos directos del menú Inicio y del escritorio, y añade un
desinstalador. El mismo instalador instala x64 en Windows de 64 bits y x86 en
Windows de 32 bits. También hay ZIP portables `upr-proxy-desktop-windows-x86_64.zip`
y `upr-proxy-desktop-windows-i686.zip`. Requiere Windows 10 u 11 (x64 o 32 bits).

El instalador y los ZIP portables incluyen `wintun.dll` (Wintun 0.14.1 de
WireGuard LLC; ver `WINTUN-LICENSE.txt`) junto al ejecutable. Es necesario para
el túnel TUN de la captura transparente. Al conectar con la captura activa,
Windows pedirá permisos de administrador (UAC). Para ejecutar desde el código
fuente, copia `wintun.dll` junto al `.exe` compilado (por ejemplo en
`target\debug\` o `target\release\`). El ayudante carga siempre la DLL desde el
directorio del ejecutable, nunca desde el directorio de trabajo.

### Linux

Descarga `upr-proxy-desktop_0.5.1_amd64.deb` e instálalo con:

```sh
sudo apt install ./upr-proxy-desktop_0.5.1_amd64.deb
```

Crea el lanzador **UPR Proxy** en el menú de aplicaciones y los comandos
`upr-proxy-desktop` y `upr-proxy-cli`. En otras distribuciones x86_64 usa el
`tar.gz`, que incluye `install.sh` para instalar en `~/.local` sin permisos de
administrador.

En Linux el icono de bandeja usa D-Bus (KSNI); en GNOME puede requerir la
extensión *AppIndicator*.

### Desde el código

```sh
cargo run -p upr-proxy-desktop
```

## Uso

Escribe el usuario y la contraseña, guarda las credenciales en el llavero y
pulsa **Conectar**. La ventana muestra el estado, las conexiones activas, los
datos transferidos y el tiempo activo.

![Interfaz de UPR Proxy](docs/captura.png)

- **Configurar el proxy del sistema al conectar**: apunta HTTP y HTTPS del SO a
  `127.0.0.1:8081` y lo restaura al detener.
- **Capturar tráfico de todas las apps** (Windows, macOS y Linux): encadena el
  tráfico de las aplicaciones y del navegador al proxy de la UPR aunque ignoren
  el proxy del sistema, como hace la app Android. En Windows y macOS crea un
  túnel TUN y pide permisos de administrador al conectar; en Linux usa
  `iptables`/`ip6tables`.
- **Iniciar sesión en el portal al conectar**: intenta el login cautivo antes de
  usar el proxy.
- **Probar**: abre un túnel real contra el proxy UPR y clasifica el resultado.
- **Portal**: login manual del portal cautivo.
- **Intranet**: abre `http://intranet.upr.edu.cu/` en el navegador.
- **Arrancar al iniciar sesión**: crea el elemento de inicio del sistema.
- **Cerrar la ventana a la bandeja**: el botón de cerrar oculta la ventana en vez
  de salir. El menú de la bandeja permite abrir, conectar, entrar al portal y
  salir.

La interfaz de escritorio comparte la identidad visual de la app móvil (logo,
verde, tarjetas), pero usa un diseño de ventana en Slint: cabecera con degradado
y estado animado, tarjetas de Cuenta, Red, Acciones rápidas y Sistema, métricas
en cuadrícula, interruptores animados, registro superpuesto en memoria y diálogo
«Acerca de» con la atribución de Slint. Si la ventana es más pequeña que
1040×820, el contenido se desplaza.

### Bandeja y arranque automático

El menú de la bandeja muestra el estado y permite conectar o desconectar sin
abrir la ventana. Al salir desde la bandeja, la app restaura el proxy del
sistema antes de cerrarse.

El arranque automático también se controla desde la CLI:

```sh
upr-proxy-cli --autostart status
upr-proxy-cli --autostart on
upr-proxy-cli --autostart off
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

Sin `--user`/`--password`, la CLI lee las credenciales del llavero del sistema.

```sh
upr-proxy-cli --save-credentials --user TU_USUARIO --password TU_CONTRASEÑA
upr-proxy-cli --test
upr-proxy-cli --diagnose
```

Las peticiones HTTP planas van directas al proxy de la UPR (no dentro de un túnel
`CONNECT`), porque Squid suele rechazar túneles al puerto 80. Para hosts de la
UPR (como `proxy.upr.edu.cu` o `upstream-proxy.upr.edu.cu`) se prueba primero la
IP de respaldo `10.2.1.80` y, si falla, el nombre configurado.

## Proxy del sistema

La casilla cambia la configuración de red de tu equipo. Si la app se cierra de
golpe mientras el proxy está activo, el sistema queda apuntando a
`127.0.0.1:8081` sin nadie escuchando y pierdes internet. Recupera la red así:

macOS:

```sh
networksetup -setwebproxystate "Wi-Fi" off
networksetup -setsecurewebproxystate "Wi-Fi" off
```

GNOME:

```sh
gsettings set org.gnome.system.proxy mode none
```

## Captura transparente

Esta opción hace lo que `VpnService` hace en la app Android: intercepta el
tráfico sin pedirle a cada app que use un proxy. No es una VPN ni evita las
restricciones de la red de la UPR: solo encadena las conexiones de todas las
apps y del navegador al proxy de la UPR, igual que el proxy del sistema.

### Windows y macOS

Al conectar con la opción activada, la app pide permisos de administrador
(UAC en Windows, contraseña de administrador en macOS) y lanza un ayudante
elevado con el mismo ejecutable. El ayudante crea un túnel TUN IPv4 y un stack
de red en espacio de usuario:

- Windows: adaptador WinTun (`wintun.dll`), rutas con `route.exe` y sockets
  atados a la interfaz física con `IP_UNICAST_IF`.
- macOS: interfaz `utun`, rutas con `route` y sockets atados a la interfaz
  física con `IP_BOUND_IF`.

El túnel captura todo el tráfico IPv4 de las apps salvo las redes locales
(`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `169.254.0.0/16` y
`224.0.0.0/4`) y rutas puntuales a los DNS del equipo y al proxy de la UPR
(para que el propio proxy no entre al túnel). Luego:

- TLS con SNI (cualquier puerto): abre un `CONNECT` al proxy de la UPR usando el
  nombre del SNI. No se descifra TLS.
- HTTP plano en el puerto 80: reenvía la petición al proxy de la UPR con
  `Proxy-Authorization`.
- IPs conocidas de Telegram en el puerto 443: abre el túnel MTProto por el proxy
  de la UPR (primero la IP literal, luego el alias del centro de datos).
- TCP que no es TLS ni HTTP (salvo el caso de Telegram): se reenvía directo por
  la interfaz física para no romper SSH, correo u otros protocolos.
- UDP: se reenvía directo por la interfaz física. UDP/443 (QUIC) se descarta a
  propósito para que el navegador vuelva a TLS sobre TCP y pase por el proxy.

Las credenciales viajan sólo por un socket TCP en `127.0.0.1` hasta el ayudante
y nunca aparecen en la línea de comandos ni en archivos. Un vigilante hijo
elevado borra las rutas si el ayudante muere de golpe. Al desconectar, el
ayudante quita las rutas en orden y cierra el TUN.

Limitaciones conocidas de esta captura:

- Sólo IPv4: el tráfico IPv6 no entra al túnel. Si la red ofrece IPv6 y una app
  lo prefiere, esa conexión puede ir directa.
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
El proxy local lee el nombre del SNI del `ClientHello`, abre un `CONNECT` al
proxy de la UPR con ese nombre y reenvía el saludo tal cual. No se descifra TLS
ni se cambia ninguna variable de entorno.

El tráfico TCP/443 que no es TLS se reenvía directo a su destino original, así
que los clientes VPN que usan ese puerto siguen funcionando. Las IPs conocidas
de Telegram (MTProto, sin SNI) se traducen al alias de su centro de datos y se
abren por `CONNECT` contra el proxy de la UPR: se prueba primero la IP literal y
el alias queda como respaldo.

La instalación de reglas pide permiso con `pkexec`. Un vigilante las retira
cuando la app termina, incluso si cerró de golpe. Para quitarlas a mano:

```sh
pkexec sh -c 'iptables -t nat -D OUTPUT -j UPR_PROXY 2>/dev/null || true; iptables -t nat -F UPR_PROXY 2>/dev/null || true; iptables -t nat -X UPR_PROXY 2>/dev/null || true; iptables -D OUTPUT -j UPR_PROXY_BLOCK 2>/dev/null || true; iptables -F UPR_PROXY_BLOCK 2>/dev/null || true; iptables -X UPR_PROXY_BLOCK 2>/dev/null || true; ip6tables -t nat -D OUTPUT -j UPR_PROXY_V6 2>/dev/null || true; ip6tables -t nat -F UPR_PROXY_V6 2>/dev/null || true; ip6tables -t nat -X UPR_PROXY_V6 2>/dev/null || true; ip6tables -D OUTPUT -j UPR_PROXY_BLOCK_V6 2>/dev/null || true; ip6tables -F UPR_PROXY_BLOCK_V6 2>/dev/null || true; ip6tables -X UPR_PROXY_BLOCK_V6 2>/dev/null || true'
```

## Desarrollo

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

Los tests no necesitan la red de la UPR: usan un proxy falso local que exige
Basic auth y devuelve `407` cuando las credenciales fallan.

Para empaquetar la app de macOS (universal, ZIP, PKG y DMG):

```sh
scripts/bundle-macos.sh
```

### Empaquetado y firma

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
ad-hoc (macOS mostrará el aviso de Gatekeeper).

Las versiones se publican con una etiqueta `desktop-v*`; el flujo
`.github/workflows/release.yml` compila macOS, Linux y Windows y crea la release.
El plan de validación en el campus está en
[docs/VALIDACION-CAMPUS.md](docs/VALIDACION-CAMPUS.md).

## Licencia

MIT. Ver [LICENSE](LICENSE).

La tipografía Inter se incluye bajo la SIL Open Font License 1.1; el texto de la
licencia está en `apps/desktop/assets/fonts/OFL.txt`.
