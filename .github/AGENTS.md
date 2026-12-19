# Zona `platform`: `.github`

Propiedad: `.github/**` (excepto `.github/workflows/agent-guard.yml`, que
pertenece a `integration`), junto con `installer/**`, `scripts/**`, `docs/**`,
`README.md`, `CONTRIBUTING.md`, `CHANGELOG.md` y `SECURITY.md`.

Reglas:

- No modifiques `.github/workflows/agent-guard.yml`; es configuración de agentes
  de la zona `integration`.
- Mantén la CI en macOS, Ubuntu, Windows x64 y Windows i686.
- No publiques releases ni etiquetas sin aprobación explícita del usuario.
- No añadas secretos, tokens ni datos personales.
- No cambies nombres de jobs ni checks obligatorios sin coordinar con
  `integration`.
- Verifica sintaxis YAML y permisos mínimos.

Comprobaciones antes de abrir PR:

- YAML válido.
- Jobs y nombres de check coherentes con la protección de `main`.
- `git diff --check` sin errores.
