# Zona `desktop`: `crates/app`

Propiedad: `crates/app/**`, junto con `apps/desktop/**` y `apps/cli/**`. No
toques `crates/core/**` ni archivos raíz.

Reglas:

- `AppCore` concentra estado, preferencias y tareas en segundo plano.
- La interfaz Slint solo lee `UiState` y dispara callbacks.
- Mantén los errores claros, en español y sin filtrar credenciales.
- El registro vive solo en memoria, acotado y sin contraseñas ni tokens.
- Las credenciales van siempre al llavero del sistema.
- No cambies el proxy del sistema, VPN, rutas ni `prefs.json` del usuario en
  pruebas.
- Mantén paridad con la CLI cuando aplique.
- No añadas nombres personales en la interfaz ni en artefactos públicos.

Comprobaciones antes de abrir PR:

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```
