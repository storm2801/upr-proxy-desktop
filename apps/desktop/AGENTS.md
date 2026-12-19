# Zona `desktop`: `apps/desktop`

Propiedad: `apps/desktop/**`, junto con `apps/cli/**` y `crates/app/**`. No
toques `crates/core/**` ni archivos raíz.

Reglas:

- Mantén el diseño bento oscuro, la paleta verde, la tipografía Outfit embebida
  y los textos en español.
- Las animaciones deben ser ligeras y respetar `UiState.animations-active`.
- No añadas animaciones continuas que suban el CPU en reposo.
- No incluyas nombres personales en la interfaz ni en artefactos públicos.
- «Conectado» solo aparece tras verificación real; un `407` debe mostrar error.
- Capturas y GIF se generan con datos de ejemplo:
  `proxy.upr.edu.cu:8080` y `ejemplo.user`. Nunca uses credenciales reales.
- Durante trabajo concurrente no lances la app real, capturas ni pruebas de red.
  Usa los atajos de depuración de `CONTRIBUTING.md` solo cuando no haya otras
  pestañas activas.
- No cambies proxy del sistema, VPN, rutas, llavero, `prefs.json` ni
  `/Applications/UPR Proxy.app`.

Comprobaciones antes de abrir PR:

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```
