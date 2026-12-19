# AGENTS.md

Guía operativa para agentes de IA en **UPR Proxy Desktop**. Es la fuente de
verdad del flujo de trabajo. Todas las sesiones son iguales: el usuario escribe
cada problema directamente en su pestaña de OpenCode. No hay coordinador, no hay
reparto automático de tareas y no se usan GitHub Issues como cola.

Este repositorio es solo la app de escritorio (macOS, Windows y Linux). La app
Android y su APK viven en [`storm2801/upr-proxy`](https://github.com/storm2801/upr-proxy).

## Modelo de trabajo

- Todas las pestañas usan el mismo agente `worker` y el mismo modelo
  `opencode/deepseek-v4.1-flash-free` (DeepSeek V4.1 Flash 1214 Free). Nunca
  uses OmniRoute.
- Cada pestaña vive en su propio worktree de Orca y su propia rama
  `agent/<zona>/<slug>`. Nunca comparte worktree, rama ni archivos con otra
  pestaña.
- Máximo **4 pestañas activas**: una por zona (`core`, `desktop`, `platform`,
  `integration`).
- Tareas de la misma zona van en serie. Tareas dependientes no se paralelizan:
  espera a que la primera termine y se fusione.
- El usuario escribe el problema en la pestaña. El agente lo resuelve completo:
  cambio, pruebas, commit, push, PR y fusión con squash cuando CI y
  `agent-guard` estén en verde.
- No lances subagentes ni workers adicionales.

## Zonas y propiedad

| Zona | Archivos permitidos |
| --- | --- |
| `core` | `crates/core/**` |
| `desktop` | `apps/desktop/**`, `apps/cli/**`, `crates/app/**` |
| `platform` | `installer/**`, `scripts/**`, `docs/**`, `README.md`, `CONTRIBUTING.md`, `CHANGELOG.md`, `SECURITY.md`, `.github/**` (excepto `agent-guard.yml`) |
| `integration` | `AGENTS.md`, cualquier `AGENTS.md` de zona, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `.gitignore`, `LICENSE`, `.opencode/**`, `.github/workflows/agent-guard.yml` |

Reglas de propiedad:

- Un agente solo modifica archivos de su zona.
- Si el problema cruza zonas o necesita otro archivo, detente y responde
  `BLOCKED` con el motivo. No edites fuera de tu zona ni pidas confirmación
  para hacerlo.
- Los archivos de `integration` se tocan de forma serializada: si hay otra rama
  o PR que toca `integration`, espera o responde `BLOCKED`.
- La guarda `.github/workflows/agent-guard.yml` comprueba la zona de cada PR
  según la rama `agent/<zona>/<slug>`.

Reglas de zona más detalladas:

- [`crates/core/AGENTS.md`](crates/core/AGENTS.md)
- [`crates/app/AGENTS.md`](crates/app/AGENTS.md)
- [`apps/desktop/AGENTS.md`](apps/desktop/AGENTS.md)
- [`apps/cli/AGENTS.md`](apps/cli/AGENTS.md)
- [`docs/AGENTS.md`](docs/AGENTS.md)
- [`installer/AGENTS.md`](installer/AGENTS.md)
- [`scripts/AGENTS.md`](scripts/AGENTS.md)
- [`.github/AGENTS.md`](.github/AGENTS.md)

## Flujo obligatorio

Cada agente sigue estos pasos en su pestaña:

1. Ejecuta `git fetch --all --prune`, `git status --short`,
   `git branch --show-current` y `git worktree list`. Lee este archivo y el
   `AGENTS.md` de su zona antes de editar.
2. Revisa el trabajo activo antes de tocar nada:
   `gh pr list --repo storm2801/upr-proxy-desktop --state open --json number,title,headRefName,files,labels`
   y `git branch -r --list 'origin/agent/*'`.
   - Si hay otro PR abierto o rama remota de tu zona, o con archivos solapados,
     no empieces: responde `BLOCKED` indicando el PR o la rama.
   - Si tu problema necesita otra zona, responde `BLOCKED` y pide dividirlo.
   - Si es `integration`, comprueba que ninguna otra rama o PR toque esa zona.
3. Trabaja en una rama `agent/<zona>/<slug>` creada desde `origin/main`. Si la
   rama actual no sigue ese formato, crea o cambia a tu propia rama desde
   `origin/main`; no toques ramas ajenas.
4. Haz el cambio mínimo necesario con Conventional Commits. No reformatees
   archivos ajenos al problema.
5. Ejecuta las comprobaciones correspondientes.
6. Haz commit, push de tu rama y abre un PR con `gh pr create` contra `main`.
   Añade la etiqueta `lane:<zona>` si existe. El cuerpo debe incluir zona,
   cambio, archivos, pruebas ejecutadas y riesgos. No hagas force push.
7. Espera a que la CI y la guarda estén en verde. Si algo falla, corrige y
   vuelve a subir el cambio. Si el fallo se repite o hay un conflicto, detente
   y responde `BLOCKED`.
8. Con CI y `agent-guard` en verde, fusiona tu propio PR con
   `gh pr merge <número> --repo storm2801/upr-proxy-desktop --squash --delete-branch`.
   No fusiones PRs ajenos. No borres el worktree ni la rama local mientras tu
   pestaña siga abierta; el usuario cierra la pestaña al terminar.
9. Responde con estado `DONE` o `BLOCKED`, rama, URL del PR, comprobaciones
   ejecutadas, archivos tocados y bloqueos.

Si solo hay documentación o configuración, adapta los pasos 4 y 5 sin inventar
pruebas.

## Comprobaciones

Si cambias código:

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

Si solo cambias documentación, verifica enlaces, comandos, ejemplos y formato.
Actualiza referencias de versión solo en tareas de release.

## Pruebas sin romper el equipo

- Pruebas concurrentes solo con upstream falso y datos de ejemplo.
- No lances la app real, capturas de sistema ni pruebas de red real mientras
  otras pestañas estén activas.
- Nunca cambies VPN, rutas, firewall, proxy del sistema, llavero, `prefs.json`
  ni `/Applications/UPR Proxy.app`.
- Usa los atajos de depuración de `CONTRIBUTING.md` solo cuando no haya otras
  pestañas activas y sin credenciales reales.
- No dejes procesos, servidores, túneles ni archivos temporales.

## Prohibiciones

- No hagas push directo a `main` ni force push.
- No reescribas historia publicada.
- No uses `git reset --hard`, `git clean -fd` ni sobrescribas cambios ajenos.
- No borres ramas, worktrees ni archivos de otros agentes o personas.
- No incluyas credenciales, tokens, datos personales ni logs en disco.
- No crees issues como cola de trabajo.

## Definition of done

- Cambio limitado a la zona asignada.
- Commits con Conventional Commits en rama `agent/<zona>/<slug>`.
- Comprobaciones ejecutadas y documentadas en el PR.
- PR con zona, archivos, pruebas y riesgos.
- PR fusionado con squash si CI y `agent-guard` están en verde (o `BLOCKED`
  reportado con el motivo).
