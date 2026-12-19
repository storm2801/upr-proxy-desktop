# AGENTS.md

Guía operativa para agentes de IA en **UPR Proxy Desktop**. Es la fuente de
verdad del flujo de trabajo. Las órdenes llegan por chat al coordinador; no se
usan GitHub Issues como cola.

Este repositorio es solo la app de escritorio (macOS, Windows y Linux). La app
Android y su APK viven en [`storm2801/upr-proxy`](https://github.com/storm2801/upr-proxy).

## Roles

- **Coordinador:** trabaja en el checkout principal (`main`). Clasifica órdenes,
  crea worktrees de Orca, lanza workers, revisa PRs, espera la CI, fusiona con
  squash y limpia. No edita código de producto.
- **Worker:** trabaja en su propio worktree de Orca y su propia rama. Solo toca
  su zona, ejecuta pruebas, hace push y abre PR. Nunca fusiona ni hace push a
  `main`.
- Máximo **3 workers simultáneos** y máximo **1 worker por zona**.
- Tareas de la misma zona van en serie. Tareas dependientes no se paralelizan.
- Un agente nunca comparte worktree, rama ni archivos con otro agente.

## Zonas y propiedad

| Zona | Archivos permitidos |
| --- | --- |
| `core` | `crates/core/**` |
| `desktop` | `apps/desktop/**`, `apps/cli/**`, `crates/app/**` |
| `platform` | `installer/**`, `scripts/**`, `docs/**`, `README.md`, `CONTRIBUTING.md`, `CHANGELOG.md`, `SECURITY.md`, `.github/**` (excepto `agent-guard.yml`) |
| `integration` | `AGENTS.md`, cualquier `AGENTS.md` de zona, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `.gitignore`, `LICENSE`, `.opencode/**`, `.github/workflows/agent-guard.yml` |

Reglas de propiedad:

- Un worker solo modifica archivos de su zona.
- Si una tarea necesita tocar otra zona, el worker se detiene y responde
  `BLOCKED`. El coordinador la divide en tareas dependientes o la ejecuta en
  serie.
- Los archivos de `integration` se tocan de forma serializada, sin workers
  concurrentes.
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

### Coordinador

1. Ejecuta `git fetch --all --prune`, `git status --short`, `git worktree list`
   y revisa PRs abiertos y ramas `agent/*`. No dupliques trabajo activo.
2. Clasifica cada orden en tareas por zona, con dependencias explícitas.
3. Crea un worktree nuevo de Orca desde `origin/main` para cada tarea y lanza un
   worker OpenCode con el rol worker y la tarea completa.
4. Comprueba que cada worker use rama `agent/<zona>/<slug>` y solo su zona.
5. Revisa diff, CI en verde y guarda de zona. Fusiona un PR a la vez con
   `gh pr merge --squash --delete-branch`.
6. Actualiza `main`, archiva el worktree, borra la rama y lanza la siguiente
   tarea.
7. Informa al terminar: tareas, PRs fusionados, pruebas y bloqueos.

CLI de Orca: `/Applications/Orca.app/Contents/Resources/bin/orca`. Antes de
orquestar, lee la guía versionada con `skills get orchestration`.

### Worker

1. Lee este archivo y el `AGENTS.md` de su zona antes de editar.
2. Comprueba worktree y rama. Si la rama no sigue `agent/<zona>/<slug>`, crea o
   renombra su propia rama desde `origin/main` antes de empezar.
3. Modifica solo archivos de su zona. Si necesita otra zona, responde `BLOCKED`
   con el motivo y no edite nada más.
4. Haz el cambio mínimo necesario con Conventional Commits.
5. Ejecuta las comprobaciones correspondientes.
6. Haz push de su rama y abre PR con `gh pr create`. Añade la etiqueta
   `lane:<zona>` si existe. No fusiones ni hagas force push.
7. Responde con estado `DONE` o `BLOCKED`, rama, URL del PR, pruebas ejecutadas,
   archivos tocados y bloqueos.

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
  otros workers estén activos.
- Nunca cambies VPN, rutas, firewall, proxy del sistema, llavero, `prefs.json`
  ni `/Applications/UPR Proxy.app`.
- Usa los atajos de depuración de `CONTRIBUTING.md` solo en tareas de interfaz
  coordinadas y sin credenciales reales.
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
- PR abierto con zona, archivos, pruebas y riesgos.
