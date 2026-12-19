# Zona `core`

Propiedad: `crates/core/**`. No toques `crates/app`, `apps/**` ni archivos raíz.

Reglas:

- `crates/core` no depende de Slint ni de la interfaz.
- Mantén la red, upstream, proxy local, TUN/iptables, portal, llavero y
  preferencias dentro de este crate.
- `unsafe_code` está prohibido a nivel de workspace.
- Los tests usan un proxy falso local y no necesitan red real.
- No cambies VPN, rutas, firewall, proxy del sistema, llavero ni `prefs.json`
  del usuario.
- Si un cambio de API requiere ajustar `crates/app` o `apps/**`, responde
  `BLOCKED` y pide tarea dependiente de `desktop`.

Comprobaciones antes de abrir PR:

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```
