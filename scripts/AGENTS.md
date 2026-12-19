# Zona `platform`: `scripts`

Propiedad: `scripts/**`, junto con `installer/**`, `docs/**`, `README.md`,
`CONTRIBUTING.md`, `CHANGELOG.md`, `SECURITY.md` y `.github/**` (excepto
`.github/workflows/agent-guard.yml`).

Reglas:

- Mantén los scripts de empaquetado e instalación compatibles con macOS y Linux
  y alineados con los nombres de release.
- No descargues ni instales artefactos reales durante pruebas concurrentes.
- Verifica SHA-256, rutas de salida y manejo de errores sin publicar nada.
- No modifiques `/Applications/UPR Proxy.app`, proxy del sistema, VPN, rutas,
  llavero ni `prefs.json`.
- No dejes procesos ni archivos temporales.
- No incluyas credenciales.

Comprobaciones antes de abrir PR:

- `bash -n` o `sh -n` según el intérprete del script.
- Revisa que los nombres coincidan con `.github/workflows/release.yml`.
- `git diff --check` sin errores.
