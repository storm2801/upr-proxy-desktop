# Zona `platform`: `installer`

Propiedad: `installer/**`, junto con `scripts/**`, `docs/**`, `README.md`,
`CONTRIBUTING.md`, `CHANGELOG.md`, `SECURITY.md` y `.github/**` (excepto
`.github/workflows/agent-guard.yml`).

Reglas:

- Mantén instaladores y desinstaladores de macOS, Windows y Linux coherentes con
  los nombres de artefacto de la release.
- No ejecutes instaladores reales ni modifiques `/Applications/UPR Proxy.app`,
  el registro de Windows ni servicios del sistema.
- No cambies proxy del sistema, VPN, rutas, llavero ni `prefs.json`.
- Verifica rutas, permisos, firmas y referencias de versión sin publicar nada.
- No incluyas credenciales ni datos personales.

Comprobaciones antes de abrir PR:

- Revisa sintaxis de scripts y archivos de configuración.
- Confirma que las rutas de artefactos coinciden con `scripts/` y
  `.github/workflows/release.yml`.
- `git diff --check` sin errores.
