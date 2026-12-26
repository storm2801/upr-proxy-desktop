# Contribuir a UPR Proxy Desktop

Gracias por ayudar con **UPR Proxy Desktop**. Este proyecto es una aplicación de
escritorio para macOS, Windows y Linux escrita en **Rust** con interfaz
**Slint**. Comparte lógica de red entre la app gráfica y la CLI, y mantiene
paridad funcional con la app Android original.

- Repositorio de escritorio (este): `storm2801/upr-proxy-desktop`.
- Repositorio Android y APK: [`storm2801/upr-proxy`](https://github.com/storm2801/upr-proxy).
- Documentación técnica: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

## Código de conducta

Al participar en el proyecto aceptas el [Código de conducta](CODE_OF_CONDUCT.md).
Sé respetuoso y constructivo. Se aceptan críticas técnicas, no ataques
personales, discriminación ni acoso. Los mantenedores pueden moderar issues,
comentarios y PRs para mantener un espacio colaborativo.

## Proyecto independiente y documentos legales

UPR Proxy Desktop es un proyecto independiente mantenido por la comunidad. No
cuenta con afiliación, patrocinio ni respaldo oficial de la Universidad de
Pinar del Río (UPR). Al contribuir aceptas que tu aportación se publique bajo
la licencia MIT del proyecto y los [Términos de
uso](TERMS.md). No incluyas credenciales, datos personales ni material de
terceros sin permiso. Los detalles sobre datos y componentes de terceros están
en [PRIVACY.md](PRIVACY.md) y [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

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

1. Revisa los PRs abiertos antes de tocar archivos compartidos.
2. Abre un issue o comenta en el PR existente si el cambio es grande o afecta a
   varias plataformas.
3. Crea una rama desde `main`. Una tarea por rama.
4. Usa mensajes de commit claros con estilo
   [Conventional Commits](https://www.conventionalcommits.org/): por ejemplo
   `fix(linux): ...`, `feat(desktop): ...`, `docs: ...`, `chore(release): ...`.
5. Ejecuta las comprobaciones locales antes de abrir el PR.
6. Explica en el PR el problema, el cambio, las plataformas afectadas y cómo lo
   probaste. Adjunta capturas si cambia la interfaz.

### Ramas

- `main` es la rama estable. Los cambios entran por PR; no se trabaja
  directamente en ella salvo documentación o releases.
- `feat/*`, `fix/*`, `docs/*` y `release/*` son ramas de trabajo.
- El prefijo `linux/` lo usa `m4rc3lex` para sus correcciones de Linux.
- `spike/slint` es una rama histórica de integración; la UI actual ya vive en
  `main`.

No reescribas historia publicada ni hagas `push --force` sobre `main`,
`spike/slint` ni ramas de otras personas. No borres ramas, worktrees ni
archivos de otros.

## Roles y propiedad de ramas

- **`main`** es la rama estable. Los cambios de código entran por PR.
- **`spike/slint`** es la rama histórica de la migración a Slint. Su dueño es
  `storm2801`; quien colabore allí debe usar una rama propia basada en
  `spike/slint` o coordinar antes de tocar archivos compartidos.
- **`feat/*`, `fix/*`, `docs/*` y `linux/*`** son ramas de trabajo. El prefijo
  `linux/` lo usa `m4rc3lex` para sus correcciones.
- **Windows es prioridad**: Windows 10 y 11, x64 (`x86_64-pc-windows-msvc`) y
  32 bits (`i686-pc-windows-msvc`). Cualquier cambio no debe romper esas
  compilaciones.
- Los arreglos que llegan a `main` desde `linux/*` o `fix/*` deben **portarse a
  la UI de Slint** cuando corresponda. `apps/desktop/src/main.rs` es la
  implementación Slint; no se reintroduce egui ni se sobrescribe con la versión
  antigua al resolver conflictos.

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
- **Compatibilidad:** no rompas Windows x64/x86, macOS universal ni Linux
  x86_64/arm64.

## Comprobaciones antes de un PR o release

Desde la raíz del repositorio:

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

Además:

- Verifica que la CI pase en Windows x64, Windows i686, Ubuntu x86_64/arm64
  y macOS.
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
     compila macOS universal, Linux x86_64/arm64 (`.deb`/`.tar.gz`) y Windows
     Setup/portables, calcula `SHA256SUMS.txt` y publica la release con notas
     clasificadas por `.github/release.yml`.
  6. Verificar los 11 artefactos (más `SHA256SUMS.txt`), el SHA-256 del ZIP de
     macOS y la app instalada.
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
