# AGENTS.md

Lee y sigue [`CONTRIBUTING.md`](CONTRIBUTING.md) antes de trabajar en este
repositorio.

Resumen que debes respetar siempre:

- Revisa la tabla **Estado de trabajo** en `CONTRIBUTING.md` y los PRs abiertos
  antes de editar. Actualiza solo tu fila.
- Una tarea, una rama (o worktree). No toques la rama o los archivos de otro
  agente sin coordinar.
- `main` es la rama estable. Los cambios de código entran por PR; no reescribas
  historia publicada ni hagas `push --force`.
- No hagas `reset --hard`, `clean` ni sobrescribas cambios ajenos. Sincroniza
  con `git fetch` y conserva ambos lados al resolver conflictos.
- La app Android y su APK viven en el repositorio separado
  [`storm2801/upr-proxy`](https://github.com/storm2801/upr-proxy); este
  repositorio es solo escritorio (macOS, Windows y Linux).
- Prueba sin cambiar la VPN, las rutas, el proxy del sistema ni las preferencias
  del usuario. Respalda y verifica la configuración al terminar.
- No dejes procesos de prueba, servidores, túneles ni archivos temporales
  corriendo al terminar.
- Antes de PR/release: `cargo fmt --all --check`,
  `cargo clippy --locked --workspace --all-targets -- -D warnings` y
  `cargo test --locked --workspace`.
