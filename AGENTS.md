# AGENTS.md

Lee y sigue [`CONTRIBUTING.md`](CONTRIBUTING.md) antes de trabajar en este
repositorio.

Resumen que debes respetar siempre:

- Revisa la tabla **Estado de trabajo** en `CONTRIBUTING.md` y los PRs abiertos
  antes de editar. Actualiza solo tu fila.
- Una tarea, una rama (o worktree). No toques la rama o los archivos de otro
  agente sin coordinar.
- `main` es la rama estable; `spike/slint` es la migración a Slint en curso y no
  se fusiona en `main` hasta validar Windows 10/11 x64 y x86.
- No hagas `reset --hard`, `clean`, `push --force` ni sobrescribas cambios
  ajenos. Sincroniza con `git fetch` y conserva ambos lados al resolver
  conflictos.
- Prueba sin cambiar la VPN, las rutas, el proxy del sistema ni las preferencias
  del usuario. Respalda y verifica la configuración al terminar.
- Antes de PR/release: `cargo fmt --all --check`,
  `cargo clippy --locked --workspace --all-targets -- -D warnings` y
  `cargo test --locked --workspace`.
