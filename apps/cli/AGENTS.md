# Zona `desktop`: `apps/cli`

Propiedad: `apps/cli/**`, junto con `apps/desktop/**` y `crates/app/**`. No
toques `crates/core/**` ni archivos raíz.

Reglas:

- Mantén paridad funcional con la app gráfica y los flags documentados en
  `README.md` y `CONTRIBUTING.md`.
- Los errores deben ser claros, en español y sin filtrar credenciales.
- El registro vive solo en memoria; nunca en disco.
- No añadas credenciales por defecto ni las escribas en logs o artefactos.
- No cambies proxy del sistema, VPN, rutas, llavero ni `prefs.json` del usuario
  durante pruebas.

Comprobaciones antes de abrir PR:

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```
