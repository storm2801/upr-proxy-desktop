## Resumen

Describe el problema y el cambio en 2-5 líneas.

## Zona

- [ ] `core` (`crates/core/**`)
- [ ] `desktop` (`apps/desktop/**`, `apps/cli/**`, `crates/app/**`)
- [ ] `platform` (`installer/**`, `scripts/**`, `docs/**`, docs raíz y `.github/**`)
- [ ] `integration` (archivos raíz, `AGENTS.md`, `.opencode/**`, guarda de zona)
- [ ] No aplica (rama humana)

## Tipo de cambio

- [ ] Corrección de error (`fix`)
- [ ] Nueva función (`feat`)
- [ ] Documentación (`docs`)
- [ ] Release (`chore(release)`)
- [ ] Refactor o mantenimiento (`refactor` / `chore`)

## Plataformas afectadas

- [ ] macOS
- [ ] Windows x64
- [ ] Windows x86
- [ ] Linux
- [ ] CLI / núcleo
- [ ] Documentación

## Pruebas realizadas

- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --locked --workspace --all-targets -- -D warnings`
- [ ] `cargo test --locked --workspace`
- [ ] Prueba manual de la interfaz (adjunta captura si aplica)
- [ ] CI en verde (Calidad, macOS, Ubuntu, Windows x64, Windows i686)
- [ ] Guarda `agent-guard` en verde (solo ramas `agent/*`)

## Seguridad y configuración

- [ ] No incluí credenciales, tokens, datos personales ni logs de disco.
- [ ] No cambié VPN, rutas, proxy del sistema ni preferencias del usuario durante las pruebas.
- [ ] Se mantienen los presupuestos de tamaño, RAM idle y CPU idle.
- [ ] Si la rama es `agent/*`, el diff se limita a su zona.
- [ ] Si la rama es `agent/*`, esperé CI y `agent-guard` en verde antes de fusionar con squash.

## Notas para revisión

Cualquier detalle sobre migraciones, compatibilidad o seguimiento.
