# Contributing

Gracias por ayudar con UPR Proxy Desktop. El proyecto es Rust + Slint para la
interfaz y comparte lógica entre escritorio (Windows, macOS y Linux) y CLI.

## Estado de trabajo

Esta tabla es el punto de coordinación entre personas y agentes. **Léela antes
de tocar el repositorio** y actualiza solo la fila que te corresponde en el
mismo commit o PR en el que cambie tu estado.

Última actualización: 2026-12-17

| Área / rama | Responsable | Alcance | Estado | Próximo paso |
| --- | --- | --- | --- | --- |
| `fix/ui-sin-haz-hero` | `storm2801` y agentes | Retirar el haz de luz del borde de la tarjeta hero (`apps/desktop/ui/app.slint`) | En revisión: haz eliminado y changelog actualizado | Fusionar en `main` y publicar la release con el pulido visual |
| `release/slint-0.3.0` / `release/0.3.0-final` | `storm2801` y agentes | Migración de la UI a Slint (`apps/desktop/ui/app.slint`, `apps/desktop/src/main.rs`), `crates/app`, empaquetado y CI | PR #5 fusionado en `main` (Slint `0.3.0`). Integración final: PR #9 de `m4rc3lex` (Telegram MTProto) y arreglo de puertos de PR #8 portados, avisos de compilación corregidos y spike temporal retirado | Fusionar en `main`, publicar `desktop-v0.3.0` y validar la release en Windows 10/11 x64 y x86 |
| `feat/captura-transparente-escritorio` | `storm2801` y agentes | Captura transparente TUN en Windows y macOS (`crates/core/src/tunnel.rs`, `transparent.rs`, app, UI, instalador Windows y docs) | PR #11 fusionado en `main` y publicado en `desktop-v0.4.0`: ayudante elevado con IPC por loopback, rutas con exclusiones, TLS/HTTP/Telegram/UDP, vigilante de limpieza y `wintun.dll` en empaquetado. CI en verde (Windows x64/x86, Ubuntu, macOS) | Probar en Windows 10/11 y macOS con red UPR (permisos de administrador, tráfico de todas las apps y limpieza de rutas) |
| `release/0.5.0` | `storm2801` y agentes | Rediseño visual de la UI Slint (`apps/desktop/ui/app.slint`, fuente Outfit embebida, pausa de animaciones en `main.rs` y `UiState`) y release `0.5.0` | PR #13 y #14 fusionados en `main` y publicado `desktop-v0.5.0`: dashboard bento oscuro con paleta verde, tarjeta hero animada, overlays de registro y «Acerca de», y animaciones pausadas con la ventana oculta o minimizada. CI y release en verde (Windows x64/x86, Ubuntu, macOS) | Validar la UI y la captura transparente en Windows 10/11 x64 y x86 con la release `0.5.0` |
| `release/0.5.1` | `storm2801` y agentes | Pulido de la UI Slint (alineación, máscara de contraseña con asteriscos y cursor propio, haz de luz en la tarjeta hero) y release `0.5.1` | PR #15 y #16 fusionados en `main` y publicado `desktop-v0.5.1`: artefactos macOS universal, Windows x64/x86, Linux y `SHA256SUMS.txt`; CI y release en verde y app `0.5.1` instalada en macOS | Validar la UI y la captura transparente en Windows 10/11 x64 y x86 con la release `0.5.1` |
| `main` | `storm2801` | Rama estable e integración de PRs | Incluye PR #1 a #16 (autostart Linux, fallback UPR y registro, portapapeles Wayland, captura TLS transparente Linux, Slint `0.3.0`, reenvío de tráfico no-TLS, Telegram MTProto, captura transparente TUN en Windows/macOS `0.4.0` rediseño bento de la UI en `0.5.0` pulido visual con haz hero en `0.5.1` y su release `0.5.1`) | Mantener estable; recibir PRs pequeños y revisados |
| `linux/*` | `m4rc3lex` | Validación y arreglos de Linux (autostart, red/registro, Wayland) | PR #7 fusionado; PR #8 cerrado. En PR #9, el alias del DC tardó en Squid: se prueba la IP literal primero y el alias como respaldo | Repetir prueba de Telegram; publicar y fusionar si pasa junto con web y GitHub |
| Paquete Windows | Probador externo | ZIP de prueba y lista `docs/VALIDACION-WINDOWS.md` | Pendiente de resultados en Windows 10/11 x64 y x86 | Reportar hallazgos con capturas, versión y pasos |
| Pruebas en red del campus | `storm2801` | Validación real con proxy UPR y llavero | Núcleo y app verificados con credenciales reales antes; actualmente sin acceso a la red del campus para repetir la prueba | Validar en la red UPR cuando haya acceso; no cambiar VPN, rutas ni preferencias del equipo |

Si empiezas una tarea que no aparece en la tabla, añade una fila con tu nombre,
rama, alcance, estado y próximo paso. No borres ni reescribas filas ajenas.

## Roles y propiedad de ramas

- **`main`** es la rama estable. No se trabaja directamente en ella salvo
  documentación de coordinación o releases. Los cambios de código entran por PR.
- **`spike/slint`** es la rama de integración de la migración a Slint. Su dueño
  es `storm2801`; cualquier agente que colabore allí debe usar una rama propia
  basada en `spike/slint` o coordinar antes de tocar archivos compartidos.
- **`feat/*`, `fix/*`, `docs/*` y `linux/*`** son ramas de trabajo. Una rama
  por tarea. El prefijo `linux/` lo usa `m4rc3lex` para sus correcciones.
- **Windows es prioridad**: Windows 10 y 11, x64 (`x86_64-pc-windows-msvc`) y
  32 bits (`i686-pc-windows-msvc`). Cualquier cambio no debe romper esas
  compilaciones.
- Los arreglos que llegan a `main` desde `linux/*` o `fix/*` deben **portarse a
  la UI de Slint** cuando corresponda. `apps/desktop/src/main.rs` de
  `spike/slint` es la implementación Slint; no se reintroduce egui ni se
  sobrescribe con la versión antigua al resolver conflictos.

## Protocolo para agentes de IA

Antes de editar cualquier archivo:

1. Ejecuta `git fetch --all --prune`, `git status --short` y revisa
   `git worktree list`.
2. Lee la tabla de **Estado de trabajo**, los PRs abiertos y el `AGENTS.md` del
   repositorio.
3. Comprueba que no haya cambios locales ajenos. Si el árbol está sucio con
   trabajo que no es tuyo, detente y no lo descartes ni lo sobrescribas.
4. Crea una rama propia o un worktree nuevo desde la rama correcta (`main` o
   `spike/slint`). No hagas checkout de la rama de otro agente mientras esté
   activa.
5. Actualiza tu fila en la tabla de estado si empiezas, cambias de alcance o
   terminas una tarea.

Reglas para no pisarse:

- Nunca uses `git reset --hard`, `git clean -fd` ni `git checkout -- <archivo>`
  sobre cambios que no creaste.
- No reescribas historia publicada ni hagas `push --force` sobre `main`,
  `spike/slint` ni ramas de otras personas.
- No borres ramas, worktrees ni archivos de otros.
- Un agente, una tarea, una rama. Los PRs deben ser pequeños y con un objetivo
  claro.
- Antes de tocar archivos compartidos (`apps/desktop/src/main.rs`,
  `apps/desktop/ui/app.slint`, `crates/app/src/lib.rs`, `Cargo.toml`,
  `Cargo.lock`, `.github/workflows/*`, `installer/*`), comprueba si otra rama
  activa los está modificando y coordina en el PR o issue.
- Sincroniza a menudo con `git fetch origin` y `git rebase origin/main` (o
  `origin/spike/slint`). No hagas merge de `spike/slint` en `main` hasta que la
  validación de Windows esté aprobada.
- Al resolver un conflicto, entiende ambos lados y conserva el comportamiento de
  los dos. Si el conflicto está en `main.rs` entre `main` (egui antiguo) y
  `spike/slint` (Slint), conserva Slint y porta a mano el arreglo funcional.
- No dejes procesos de prueba, servidores, túneles ni archivos temporales
  corriendo al terminar.
- Al terminar una tarea, deja la rama limpia, haz push de tu rama y describe en
  el PR qué archivos tocaste y qué pruebas ejecutaste.

## Cómo contribuir (personas)

1. Abre un issue o comenta en el PR existente si el cambio es grande o toca
   archivos compartidos.
2. Crea una rama desde `main` (o desde `spike/slint` si es parte de la
   migración Slint).
3. Usa mensajes de commit claros (estilo Conventional Commits, por ejemplo
   `fix(linux): ...`, `feat(desktop): ...`, `docs: ...`).
4. Ejecuta las comprobaciones locales antes de abrir el PR.
5. Explica en el PR el problema, el cambio y cómo lo probaste. Indica si
   afecta a Windows x64/x86, macOS o Linux.

## Comprobaciones antes de un PR o release

Desde la raíz del repositorio:

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

Además:

- Verifica que la CI pase en Windows x64, Windows i686, Ubuntu y macOS.
- En cambios de interfaz, prueba la app en tu plataforma y adjunta captura si
  aplica.
- Mantén los presupuestos de tamaño y recursos: exe x64 < 12 MB, exe x86 < 10 MB,
  RAM idle < 100 MB, arranque < 1 s y CPU idle 0 %.
- No añadas archivos de registro en disco: el registro vive solo en memoria
  durante la sesión.
- Las credenciales van siempre al llavero del sistema; nunca a texto plano, logs,
  fixtures ni capturas.

## Pruebas sin romper la configuración del equipo

Las pruebas de la app pueden tocar el proxy del sistema, las preferencias o la
red. Para evitar dejar el equipo sin conexión:

1. No cambies VPN, rutas, reglas de firewall ni configuración de red para
   "hacer pasar" una prueba.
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

## Releases

- Las versiones se etiquetan como `desktop-vX.Y.Z` y se documentan en
  `CHANGELOG.md`.
- Las releases se publican desde `main` con la CI de release; la rama de
  migración Slint no se fusiona hasta completar la validación de Windows.
- No incluyas nombres personales en la interfaz ni en los artefactos públicos.
