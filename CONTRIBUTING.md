# Contribuir a UPR Proxy Desktop

Gracias por ayudar con **UPR Proxy Desktop**. Este proyecto es una aplicación de
escritorio para macOS, Windows y Linux escrita en **Rust** con interfaz
**Slint**. Comparte lógica de red entre la app gráfica y la CLI, y mantiene
paridad funcional con la app Android original.

- Repositorio de escritorio (este): `storm2801/upr-proxy-desktop`.
- Repositorio Android y APK: [`storm2801/upr-proxy`](https://github.com/storm2801/upr-proxy).
- Documentación técnica: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

## Código de conducta

Sé respetuoso y constructivo. Se aceptan críticas técnicas, no ataques
personales, discriminación ni acoso. Los mantenedores pueden moderar issues,
comentarios y PRs para mantener un espacio colaborativo.

## Cómo empezar

### Requisitos

- **Rust 1.91 o superior** (el repositorio fija la herramienta en
  `rust-toolchain.toml`).
- En Linux: `libdbus-1-dev`, `libfontconfig1-dev` y `pkg-config`.
- Para pruebas de interfaz: macOS, Windows o Linux con entorno gráfico.
- Para captura transparente: permisos de administrador (UAC en Windows,
  contraseña de administrador en macOS, `pkexec` en Linux).

### Preparar el entorno

```sh
sudo apt-get install -y libdbus-1-dev libfontconfig1-dev pkg-config   # solo Linux
git clone https://github.com/storm2801/upr-proxy-desktop.git
cd upr-proxy-desktop
cargo check --locked --workspace
```

Ejecutar la app y la CLI:

```sh
cargo run -p upr-proxy-desktop
cargo run -p upr-proxy-cli -- --help
```

Si la ventana no se dibuja con la GPU del equipo:

```sh
SLINT_BACKEND=winit-software cargo run -p upr-proxy-desktop
```

## Flujo de trabajo

1. Lee esta guía, [`AGENTS.md`](AGENTS.md) y los PRs abiertos antes de tocar
   archivos compartidos.
2. Abre un issue o comenta en el PR existente si el cambio es grande o afecta a
   varias plataformas.
3. Crea una rama desde `main`. Una tarea por rama. Los agentes usan
   `agent/<zona>/<slug>`.
4. Usa mensajes de commit claros con estilo
   [Conventional Commits](https://www.conventionalcommits.org/): por ejemplo
   `fix(linux): ...`, `feat(desktop): ...`, `docs: ...`, `chore(release): ...`.
5. Ejecuta las comprobaciones locales antes de abrir el PR.
6. Explica en el PR el problema, el cambio, las plataformas afectadas y cómo lo
   probaste. Adjunta capturas si cambia la interfaz.

### Ramas

- `main` es la rama estable. No se trabaja directamente en ella salvo
  documentación de coordinación o releases.
- `feat/*`, `fix/*`, `docs/*` y `release/*` son ramas de trabajo.
- `agent/core/*`, `agent/desktop/*`, `agent/platform/*` y `agent/integration/*`
  son ramas de agentes. La guarda de zona comprueba sus archivos.
- El prefijo `linux/` lo usa `m4rc3lex` para sus correcciones de Linux.
- `spike/slint` es una rama histórica de integración; la UI actual ya vive en
  `main`.

No reescribas historia publicada ni hagas `push --force` sobre `main`,
`spike/slint` ni ramas de otras personas. No borres ramas, worktrees ni
archivos de otros.

## Roles y propiedad de ramas

- **`main`** es la rama estable. Los cambios de código entran por PR.
- **`spike/slint`** es la rama histórica de la migración a Slint. Su dueño es
  `storm2801`; cualquier agente que colabore allí debe usar una rama propia
  basada en `spike/slint` o coordinar antes de tocar archivos compartidos.
- **`feat/*`, `fix/*`, `docs/*` y `linux/*`** son ramas de trabajo. El prefijo
  `linux/` lo usa `m4rc3lex` para sus correcciones.
- **Agentes:** `core` (`crates/core/**`), `desktop` (`apps/desktop/**`,
  `apps/cli/**`, `crates/app/**`), `platform` (`installer/**`, `scripts/**`,
  `docs/**`, `README.md`, `CONTRIBUTING.md`, `CHANGELOG.md`, `SECURITY.md` y
  `.github/**`) e `integration` (archivos raíz, `AGENTS.md`, `.opencode/**` y la
  guarda de zona). El detalle está en [`AGENTS.md`](AGENTS.md).
- **Windows es prioridad**: Windows 10 y 11, x64 (`x86_64-pc-windows-msvc`) y
  32 bits (`i686-pc-windows-msvc`). Cualquier cambio no debe romper esas
  compilaciones.
- Los arreglos que llegan a `main` desde `linux/*` o `fix/*` deben **portarse a
  la UI de Slint** cuando corresponda. `apps/desktop/src/main.rs` es la
  implementación Slint; no se reintroduce egui ni se sobrescribe con la versión
  antigua al resolver conflictos.

## Agentes de IA y Orca

La guía operativa completa es [`AGENTS.md`](AGENTS.md). Este archivo no duplica
sus reglas.

- Todas las sesiones OpenCode son iguales (`worker`). No hay coordinador ni
  reparto automático: el usuario escribe cada problema directamente en su
  pestaña. No se usan GitHub Issues como cola de trabajo.
- Máximo **4 pestañas activas**, una por zona (`core`, `desktop`, `platform`,
  `integration`). Tareas de la misma zona van en serie y las dependientes no se
  paralelizan.
- Cada pestaña trabaja en su propio worktree de Orca y rama
  `agent/<zona>/<slug>`, toca solo su zona, ejecuta las comprobaciones, hace
  push y abre un PR.
- Antes de editar, cada agente revisa `origin/main`, ramas `agent/*` y PRs
  abiertos. Si detecta otra tarea en su zona o archivos solapados, se detiene y
  lo indica.
- El agente espera la CI y la guarda de zona; con todo en verde fusiona su propio
  PR con squash y borra la rama remota. Si hay conflicto o fallo, se detiene y lo
  reporta.
- Las ramas humanas (`feat/*`, `fix/*`, `docs/*`, `linux/*` y `release/*`) siguen
  el flujo normal de PR.
- Si una tarea cruza zonas, se divide en tareas dependientes o se ejecuta en
  serie. Un agente nunca modifica otra zona.
- El modelo de las sesiones es `opencode/deepseek-v4.1-flash-free` (DeepSeek
  V4.1 Flash 1214 Free), fijado en `.opencode/opencode.json`. No se usa
  OmniRoute.

## Cómo contribuir (personas)

1. Abre un issue o comenta en el PR existente si el cambio es grande o toca
   archivos compartidos.
2. Crea una rama desde `main` (o desde `spike/slint` si es parte de la
   migración Slint).
3. Usa mensajes de commit claros (estilo Conventional Commits, por ejemplo
   `fix(linux): ...`, `feat(desktop): ...`, `docs: ...`).
4. Ejecuta las comprobaciones locales antes de abrir el PR.
5. Explica en el PR el problema, el cambio y cómo lo probaste. Indica si afecta
   a Windows x64/x86, macOS o Linux.

## Guía de estilo y arquitectura

- **Lógica en Rust, UI delgada:** el estado, las preferencias y las tareas en
  segundo plano viven en `crates/app` (`AppCore`). La interfaz Slint solo lee
  `UiState` y dispara callbacks; el pegamento está en
  `apps/desktop/src/main.rs`.
- **Núcleo sin UI:** `crates/core` no depende de Slint. Mantén ahí la red, el
  upstream, el proxy local, TUN/iptables, el llavero y el portal.
- **Formato y lints:** `cargo fmt` y Clippy sin advertencias (`-D warnings`).
  `unsafe_code` está prohibido a nivel de workspace.
- **Interfaz:** mantén el diseño bento oscuro, la paleta verde, la tipografía
  Outfit embebida y los textos en español. No incluyas nombres personales en la
  interfaz ni en artefactos públicos.
- **Animaciones:** deben ser ligeras y respetar `UiState.animations-active`
  (pausadas con ventana oculta o minimizada). No añadas animaciones continuas
  que suban el CPU en reposo.
- **Mensajes de error:** claros para el usuario, en español y sin filtrar
  credenciales.
- **Logs:** solo en memoria, con buffer acotado; nunca escribas logs en disco ni
  incluyas contraseñas o tokens.
- **Compatibilidad:** no rompas Windows x64/x86, macOS universal ni Linux.

## Comprobaciones antes de un PR o release

Desde la raíz del repositorio:

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

Además:

- Verifica que la CI pase en Windows x64, Windows i686, Ubuntu y macOS.
- En PRs de agentes, la guarda `agent-guard` debe estar en verde y el diff debe
  limitarse a la zona de la rama.
- En cambios de interfaz, prueba la app en tu plataforma y adjunta captura si
  aplica.
- Mantén los presupuestos de tamaño y recursos: exe x64 < 12 MB, exe x86 <
  10 MB, RAM idle < 100 MB, arranque < 1 s y CPU idle 0 %.
- No añadas archivos de registro en disco: el registro vive solo en memoria
  durante la sesión.
- Las credenciales van siempre al llavero del sistema; nunca a texto plano,
  logs, fixtures ni capturas.

## Pruebas sin romper la configuración del equipo

Las pruebas de la app pueden tocar el proxy del sistema, las preferencias o la
red. Para evitar dejar el equipo sin conexión:

1. No cambies VPN, rutas, reglas de firewall ni configuración de red para
   «hacer pasar» una prueba.
2. Antes de probar, respalda y anota el SHA-256 de las preferencias del usuario
   (`~/Library/Application Support/UPR Proxy/prefs.json` en macOS) y el estado
   del proxy del sistema.
3. Usa los atajos de depuración o un upstream simulado en vez de conectar contra
   la red real cuando sea posible.
4. Si necesitas probar la red del campus con una VPN de ruta completa, usa un
   túnel local de prueba que fije la interfaz del campus sin modificar las rutas
   del sistema; no desactives la VPN del usuario sin su permiso.
5. Al terminar, comprueba que el SHA-256 de las preferencias no cambió, que el
   proxy del sistema sigue en el estado inicial y que no quedan procesos de
   prueba.
6. Nunca borres credenciales del llavero durante una prueba automática.

Atajos de depuración útiles (solo compilación debug):

- `UPR_PROXY_SCREENSHOT=/tmp/captura.ppm`: captura la ventana y sale; no lee el
  llavero real.
- `UPR_PROXY_SCREENSHOT_DELAY_MS=1500`: espera antes de capturar.
- `UPR_PROXY_AUTOSTART=1`: arranca contra un upstream simulado en
  `127.0.0.1:18080` sin tocar el proxy del sistema y sin guardar preferencias.
- `UPR_PROXY_SHOW_LOGS=1` y `UPR_PROXY_SHOW_ABOUT=1`: abren esos overlays al
  iniciar.
- `UPR_PROXY_LIGHT=1`: arranca con el tema claro para capturas.
- `UPR_PROXY_AUTOCLOSE_MS=2500`: cierra sola tras el tiempo indicado (humo de
  CI).
- `UPR_PROXY_SIZE=1060x780`: fuerza el tamaño lógico de la ventana.

## Estado de trabajo

Esta tabla es un **registro histórico**. Las tareas activas no se anotan aquí ni
se usan GitHub Issues como cola: cada agente trabaja en su propia pestaña y rama
`agent/<zona>/...`. Solo se actualiza al cerrar una release o un lote importante
de mantenimiento.

Última actualización: 2026-12-19

| Área / rama | Responsable | Alcance | Estado | Próximo paso |
| --- | --- | --- | --- | --- |
| `release/slint-0.3.0` / `release/0.3.0-final` | `storm2801` y agentes | Migración de la UI a Slint (`apps/desktop/ui/app.slint`, `apps/desktop/src/main.rs`), `crates/app`, empaquetado y CI | PR #5 fusionado en `main` (Slint `0.3.0`). Integración final: PR #9 de `m4rc3lex` (Telegram MTProto) y arreglo de puertos de PR #8 portados, avisos de compilación corregidos y spike temporal retirado | Fusionar en `main`, publicar `desktop-v0.3.0` y validar la release en Windows 10/11 x64 y x86 |
| `feat/captura-transparente-escritorio` | `storm2801` y agentes | Captura transparente TUN en Windows y macOS (`crates/core/src/tunnel.rs`, `transparent.rs`, app, UI, instalador Windows y docs) | PR #11 fusionado en `main` y publicado en `desktop-v0.4.0`: ayudante elevado con IPC por loopback, rutas con exclusiones, TLS/HTTP/Telegram/UDP, vigilante de limpieza y `wintun.dll` en empaquetado. CI en verde (Windows x64/x86, Ubuntu, macOS) | Probar en Windows 10/11 y macOS con red UPR (permisos de administrador, tráfico de todas las apps y limpieza de rutas) |
| `release/0.5.0` | `storm2801` y agentes | Rediseño visual de la UI Slint (`apps/desktop/ui/app.slint`, fuente Outfit embebida, pausa de animaciones en `main.rs` y `UiState`) y release `0.5.0` | PR #13 y #14 fusionados en `main` y publicado `desktop-v0.5.0`: dashboard bento oscuro con paleta verde, tarjeta hero animada, overlays de registro y «Acerca de», y animaciones pausadas con la ventana oculta o minimizada. CI y release en verde (Windows x64/x86, Ubuntu, macOS) | Validar la UI y la captura transparente en Windows 10/11 x64 y x86 con la release `0.5.0` |
| `release/0.5.1` | `storm2801` y agentes | Pulido de la UI Slint (alineación, máscara de contraseña con asteriscos y cursor propio, haz de luz en la tarjeta hero) y release `0.5.1` | PR #15 y #16 fusionados en `main` y publicado `desktop-v0.5.1`: artefactos macOS universal, Windows x64/x86, Linux y `SHA256SUMS.txt`; CI y release en verde y app `0.5.1` instalada en macOS | Validar la UI y la captura transparente en Windows 10/11 x64 y x86 con la release `0.5.1` |
| `fix/ui-sin-haz-hero` | `storm2801` y agentes | Retirar el haz de luz del borde de la tarjeta hero (`apps/desktop/ui/app.slint`) | PR #17 fusionado en `main`: eliminados `BeamBorder` y `BeamPath`, halos lentos conservados y changelog actualizado | Incluido en la release `0.5.2` |
| `feat/tray-icon-estados` | `storm2801` y agentes | Icono de bandeja solo con el logo y estados conectado/desconectado en macOS, Windows y Linux (`apps/desktop/ui/app.slint`, iconos en `apps/desktop/ui/icons/`) | PR #21 fusionado en `main`: iconos `tray-connected.png` y `tray-disconnected.png` con insignia de verificación o «X», tooltip por estado y sin texto en macOS; CI en verde (Windows x64/x86, Ubuntu, macOS) y revisado en la barra de menús real de macOS | Incluido en la release `0.5.4` |
| `release/0.5.4` | `storm2801` y agentes | Icono de bandeja con estados en macOS, Windows y Linux y release `0.5.4` | PR #22 fusionado y publicado `desktop-v0.5.4`: 9 artefactos con `SHA256SUMS.txt`, hashes SHA-256 OK, macOS universal `x86_64 arm64`, Windows x64/x86 con `wintun.dll`, Linux `.deb`/`.tar.gz`, CI y release en verde | Validar la bandeja de `0.5.4` en Windows 10/11 x64/x86 y Linux x86_64 |
| `feat/ui-animaciones-y-acerca` / `release/1.0.0` | `storm2801` y agentes | Ondas de fondo y de conexión, orbe con estados, rediseño de «Acerca de», logo real y banner, capturas y GIF renovados, instalador Linux de un comando, comprobación de versión en release y documentación de `1.0.0` | Fusionado en `main` y publicado `desktop-v1.0.0`: 9 artefactos con hashes SHA-256 verificados, macOS universal `x86_64 arm64`, Windows x64/x86 con `wintun.dll`, Linux `.deb`/`.tar.gz`, CI y release en verde | Validar `1.0.0` en Windows/Linux reales y en la red del campus cuando haya acceso |
| `docs/readme-banner` | `storm2801` y agentes | README: restaura el banner animado `docs/assets/banner.svg` con el logo de la app en la cabecera | Fusionado en `main` (`9f4e116`); CI en verde | Revisar el README publicado |
| `docs/readme-compacto` | `storm2801` y agentes | README compacto: conserva lo fundamental, sustituye «Colaboradores» por «Créditos» con los creadores y elimina los aportes detallados | Fusionado en `main` (`220afe6`); CI en verde | Revisar el README publicado |
| `docs/readme-ejemplos-instalacion` | `storm2801` y agentes | README: elimina el título duplicado de instalación rápida, pone los comandos en bloques copiables y regenera capturas y GIF con `proxy.upr.edu.cu:8080` y `ejemplo.user` | Fusionado en `main` (`8afde23`); CI en verde | Revisar el README publicado y la galería de capturas |
| `release/0.5.3` | `storm2801` y agentes | Modo claro opcional con conmutador luna/sol en la cabecera, transición suave y preferencia recordada; release `0.5.3` | PR #19 fusionado en `main` y publicado `desktop-v0.5.3`: paleta `Theme` claro/oscuro (oscuro por defecto sin cambios), botón luna/sol a la izquierda del indicador de estado, `light_mode` persistido en `prefs.json`, capturas y GIF regenerados, 9 artefactos con `SHA256SUMS.txt`, CI y release en verde y app `0.5.3` instalada en macOS | Validar la UI, el conmutador de tema y la captura transparente en Windows 10/11 x64 y x86 con la release `0.5.3` |
| `release/0.5.2` | `storm2801` y agentes | Release `0.5.2` y renovación visual del repositorio: README, CONTRIBUTING, diagramas animados, galería de capturas, plantillas de issues/PR y descripción/temas del repo | PR #17 y #18 fusionados en `main` y publicado `desktop-v0.5.2`: haz retirado, documentación profesional, assets en `docs/assets/`, artefactos macOS universal/Windows x64-x86/Linux con `SHA256SUMS.txt`, CI y release en verde, y app `0.5.2` instalada en macOS | Validar la UI y la captura transparente en Windows 10/11 x64 y x86 con la release `0.5.2` |
| `main` | `storm2801` | Rama estable e integración de PRs | Incluye PR #1 a #22 (autostart Linux, fallback UPR y registro, portapapeles Wayland, captura TLS transparente Linux, Slint `0.3.0`, reenvío de tráfico no-TLS, Telegram MTProto, captura transparente TUN en Windows/macOS `0.4.0`, rediseño bento de la UI en `0.5.0`, pulido visual en `0.5.1`, retirada del haz y release `0.5.4`, modo claro en `0.5.3` e icono de bandeja con estados) y la release `1.0.0` (animaciones finales, «Acerca de» rediseñado, logo real, instalación Linux y documentación) | Mantener estable; recibir PRs pequeños y revisados |
| `linux/*` | `m4rc3lex` | Validación y arreglos de Linux (autostart, red/registro, Wayland) | PR #7 fusionado; PR #8 cerrado. En PR #9, el alias del DC tardó en Squid: se prueba la IP literal primero y el alias como respaldo | Repetir prueba de Telegram; publicar y fusionar si pasa junto con web y GitHub |
| Paquete Windows | Probador externo | ZIP de prueba y lista `docs/VALIDACION-WINDOWS.md` | Validado por el usuario en Windows 10/11 x64/x86 con releases anteriores; pendiente de confirmar la release `1.0.0` con la nueva UI | Reportar hallazgos con capturas, versión y pasos |
| Paquete Linux | Probador externo o `m4rc3lex` | `.deb`, `.tar.gz` y lista `docs/VALIDACION-LINUX.md` | Validado por el usuario en Linux x86_64 con releases anteriores; pendiente de confirmar la release `1.0.0` con la nueva UI | Reportar hallazgos con capturas, distro, versión y pasos |
| Pruebas en red del campus | `storm2801` | Validación real con proxy UPR y llavero | Núcleo y app verificados con credenciales reales antes; actualmente sin acceso a la red del campus para repetir la prueba | Validar en la red UPR cuando haya acceso; no cambiar VPN, rutas ni preferencias del equipo |

Si empiezas una tarea que no aparece en la tabla, añade una fila con tu nombre,
rama, alcance, estado y próximo paso. No borres ni reescribas filas ajenas.

## Releases

- Las versiones se etiquetan como `desktop-vX.Y.Z` y se documentan en
  `CHANGELOG.md` (formato Keep a Changelog).
- Pasos de una release:
  1. Actualizar `version` en `Cargo.toml` y `Cargo.lock`.
  2. Mover las notas de `[Unreleased]` a `[X.Y.Z] - fecha` en `CHANGELOG.md`.
  3. Actualizar referencias de versión en `README.md`,
     `docs/VALIDACION-WINDOWS.md`, `docs/VALIDACION-LINUX.md` y
     `.github/ISSUE_TEMPLATE/bug_report.yml`.
  4. Fusionar el PR de release en `main` y crear/empujar la etiqueta
     `desktop-vX.Y.Z` (debe coincidir con `version` de `Cargo.toml`).
  5. El workflow `.github/workflows/release.yml` comprueba esa coincidencia,
     compila macOS universal, Linux `.deb`/`.tar.gz` y Windows
     Setup/portables, calcula `SHA256SUMS.txt` y publica la release con notas
     clasificadas por `.github/release.yml`.
  6. Verificar los 9 artefactos, el SHA-256 del ZIP de macOS y la app instalada.
- La app Android (y su APK) se publica en el repositorio separado
  [`storm2801/upr-proxy`](https://github.com/storm2801/upr-proxy); no mezcles sus
  etiquetas con las de escritorio.
- No incluyas nombres personales en la interfaz ni en los artefactos públicos.

## Seguridad

Si encuentras una vulnerabilidad, no publiques credenciales, tokens ni datos
personales en un issue público. Usa el aviso privado de seguridad de GitHub del
repositorio o contacta al mantenedor `@storm2801` con los pasos de reproducción.
Los reportes de errores deben incluir versión, sistema operativo, pasos y
mensajes exactos, con credenciales y datos sensibles tachados.

## Colaboradores

- **[@storm2801](https://github.com/storm2801)** — Héctor Manuel: idea,
  desarrollo del núcleo y app de escritorio, empaquetado, CI y app Android.
- **[@m4rc3lex](https://github.com/m4rc3lex)** — Marcel: colaborador en Linux
  (validación de arquitectura, autostart, portapapeles Wayland, respaldo UPR,
  captura TLS transparente y Telegram MTProto).
