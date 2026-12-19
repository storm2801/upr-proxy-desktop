# Zona `platform`: `docs`

Propiedad: `docs/**`, junto con `installer/**`, `scripts/**`, `README.md`,
`CONTRIBUTING.md`, `CHANGELOG.md`, `SECURITY.md` y `.github/**` (excepto
`.github/workflows/agent-guard.yml`, que es de `integration`).

Reglas:

- Mantén el README corto y en español.
- Conserva el banner animado `docs/assets/banner.svg` en la cabecera.
- En ejemplos, capturas y GIF deben verse `proxy.upr.edu.cu`, puerto `8080` y
  usuario `ejemplo.user`. Nunca uses credenciales reales.
- Los comandos de instalación van en bloques `sh` copiables.
- Créditos: Héctor Manuel (@storm2801) y Marcel (@m4rc3lex), como creadores.
  No añadas listas detalladas de aportes.
- Verifica enlaces relativos, imágenes y bloques de código antes del PR.
- En tareas de release, actualiza referencias de versión solo si la tarea lo
  indica.
- No modifiques binarios de capturas sin indicación explícita.

Comprobaciones antes de abrir PR:

- Enlaces relativos e imágenes existen.
- Comandos y ejemplos son válidos.
- `git diff --check` sin errores.
