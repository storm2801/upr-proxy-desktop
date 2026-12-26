# Actualizaciones firmadas

UPR Proxy Desktop incorpora un actualizador propio desde la versión **1.1.0**.
La app consulta un manifiesto firmado con Ed25519, verifica la firma con una
clave pública embebida en el binario, descarga el artefacto que corresponde a
la instalación, comprueba su SHA-256 y su tamaño, y solo entonces lo instala.

Las versiones anteriores a 1.1.0 (como 1.0.7) no incluyen este actualizador:
quien tenga una de ellas debe instalar una versión 1.1.x o posterior una vez
de forma manual. A partir de ahí las actualizaciones se avisan y aplican desde
la app.

La versión **1.2.1** mantiene el mismo manifiesto, claves y reglas de
verificación. Pule la interfaz (foco sin anillo tras clic de puntero, bordes e
interruptores), simplifica «Acerca de» y añade documentos legales y avisos de
terceros.

## Cómo actualizar a mano desde 1.0.7 o anterior

1. Descarga el instalador de la última release en
   [Releases](https://github.com/storm2801/upr-proxy-desktop/releases/latest):
   `UPR-Proxy-<versión>-macos.zip`/`.dmg`/`.pkg` en macOS,
   `UPR-Proxy-<versión>-windows-setup.exe` en Windows o el `.deb`/`.tar.gz`
   correspondiente en Linux.
2. Verifica el archivo con `SHA256SUMS.txt` de esa misma release si lo
   descargaste desde el navegador.
3. Instala encima de la versión anterior con el procedimiento de tu plataforma
   (sección **Instalación** del README). Las preferencias y credenciales del
   llavero se conservan; no hace falta desinstalar primero.
4. Abre la app. Al ser una versión con actualizador propio, la primera
   comprobación automática buscará versiones más nuevas y, si existen, ofrecerá
   instalarlas. **No hace falta repetir la instalación manual en cada versión
   siguiente.**

### Aviso de instalación manual

Al detectar que la versión guardada en preferencias (`last_run_version`) es
distinta de la que se está ejecutando, la app muestra un aviso visible en la
ventana y un mensaje en **Acerca de → Actualizaciones**. El aviso explica que
la instalación manual se completó y que las próximas actualizaciones se
avisarán e instalarán desde la app. Se descarta con **Entendido** sin reabrir
el diálogo de actualización. Si el arranque confirma una actualización
automática mediante `update-pending.json`, se muestra ese resultado en su
lugar; si la versión no cambió, no se muestra nada.

## Aviso al usuario

- Al abrir la aplicación se hace una comprobación automática. Si hay una
  versión nueva, se muestra un diálogo con versión, fecha, notas, tamaño y las
  acciones **Actualizar ahora** y **Más tarde**.
- La comprobación automática se repite cada **6 horas** mientras la app sigue
  abierta. Si falla (sin red, GitHub no responde, etc.) no molesta al usuario.
- En **Acerca de → Actualizaciones** hay un botón **Buscar actualizaciones**.
  La comprobación manual sí muestra el resultado o el error.
- El campo `mandatory` del manifiesto **no bloquea la actualización**: cambia
  el título, el color y la insignia «IMPORTANTE» del diálogo. **Más tarde**
  sigue estando siempre disponible en el aviso.
- Una versión pospuesta no se vuelve a ofrecer automáticamente en la misma
  sesión. Sí se ofrece si aparece una versión más nueva o si el usuario pulsa
  «Buscar actualizaciones».
- Mientras se descarga, el diálogo muestra progreso, porcentaje y el botón
  **Cancelar descarga**. Si la descarga falla, permite **Reintentar**. Durante
  la instalación no hay acciones disponibles.
- El diálogo de actualización se cierra con **Escape** en las mismas fases en
  que está disponible **Más tarde**; durante la descarga o instalación no se
  cierra con Escape.

## Manifiesto y firma

Los archivos se publican en la última release de GitHub:

- `https://github.com/storm2801/upr-proxy-desktop/releases/latest/download/manifest.json`
- `https://github.com/storm2801/upr-proxy-desktop/releases/latest/download/manifest.json.sig`

No se usa la API de GitHub para consultar la versión, así que no se gasta el
límite de peticiones por IP. El artefacto se descarga de
`https://github.com/storm2801/upr-proxy-desktop/releases/download/<tag>/<name>`.

### `manifest.json`

```json
{
  "schema": 1,
  "product": "upr-proxy-desktop",
  "version": "1.1.0",
  "tag": "desktop-v1.1.0",
  "channel": "stable",
  "published_at": "2026-12-24T00:00:00Z",
  "mandatory": false,
  "notes": "Novedades de la versión...",
  "assets": [
    {
      "os": "macos",
      "arch": "universal",
      "kind": "app_zip",
      "name": "UPR-Proxy-1.1.0-macos.zip",
      "size": 12345678,
      "sha256": "<64 caracteres hexadecimales en minúscula>"
    }
  ]
}
```

Reglas que valida el cliente antes de confiar en el manifiesto:

- `schema` debe ser `1`; `product` debe ser `upr-proxy-desktop`; `channel` debe
  ser `stable`.
- `version` es semántica (`MAYOR.MENOR.PARCHE[-pre]`) y `tag` debe ser
  exactamente `desktop-v<version>`.
- `published_at` no vacío (máximo 64 caracteres) y `notes` de hasta 32 KiB.
- Cada activo tiene `os`, `arch`, `kind`, un `name` sin rutas ni caracteres
  fuera de `[A-Za-z0-9._-]`, un tamaño entre 1 byte y 512 MiB y un SHA-256
  hexadecimal de 64 caracteres.
- No puede haber dos activos con la misma combinación `(os, arch, kind)`.
- El instalador de Windows aparece dos veces, asociado a `x86_64` e `i686`,
  porque sirve para ambas arquitecturas.

### `manifest.json.sig`

```json
{
  "schema": 1,
  "key_id": "desktop-2026-01",
  "signature": "<64 bytes Ed25519 en base64>"
}
```

La firma cubre **los bytes exactos** de `manifest.json` tal como se publican.
Cualquier cambio en el manifiesto invalida la firma. Si `key_id` no está entre
las claves públicas embebidas en el binario, la actualización se rechaza.

### Claves

Las claves públicas viven en `crates/update/src/keys.rs`. El binario incluye
dos para permitir rotación:

| `key_id` | Uso |
| --- | --- |
| `desktop-2026-01` | Clave activa de firma. |
| `desktop-2027-01` | Clave de rotación preparada. |

Las claves privadas nunca se guardan en el repositorio. En GitHub Actions se
usan los secretos:

- `UPDATE_SIGNING_KEY`: clave privada PKCS#8 Ed25519 de `desktop-2026-01`, en
  PEM o en base64 del PEM.
- `UPDATE_SIGNING_KEY_NEXT`: reservada para la futura rotación a
  `desktop-2027-01`; el workflow actual no la usa.

Procedimiento de rotación:

1. Generar el par nuevo y añadir la clave pública a `PUBLIC_KEYS` en
   `crates/update/src/keys.rs` (con un `key_id` nuevo).
2. Publicar una release firmada todavía con la clave activa, para que los
   clientes actualizados reciban la clave nueva embebida.
3. Guardar la clave privada nueva en `UPDATE_SIGNING_KEY_NEXT` y, cuando la
   release anterior lleve tiempo publicada, moverla a `UPDATE_SIGNING_KEY` y
   cambiar `--key-id` en el workflow.
4. Conservar la clave pública antigua en el binario para seguir verificando
   manifiestos antiguos si hiciera falta.

## Proceso de actualización

1. **Comprobación.** Se descarga `manifest.json` y `manifest.json.sig` por
   HTTPS, con límites de tamaño (64 KiB y 4 KiB). Se verifica la firma, se
   valida el manifiesto y se compara la versión con la actual. Si la remota es
   igual o menor, no hay actualización (no se admiten degradaciones).
2. **Selección del activo.** Según cómo esté instalada la app:

   | Instalación | `os` / `arch` / `kind` |
   | --- | --- |
   | `.app` de macOS | `macos` / `universal` / `app_zip` |
   | Instalador de Windows | `windows` / `x86_64` o `i686` / `setup_exe` |
   | `.deb` de Linux | `linux` / `x86_64` o `aarch64` / `deb` |
   | `.tar.gz` en `PREFIX/bin` | `linux` / `x86_64` o `aarch64` / `tar_gz` |
   | Windows portable u otra ruta | sin activo: solo aviso y botón **Descargar** |

   En Windows, `wintun.dll` u otros archivos que no sean `upr-proxy-desktop.exe`
   no cuentan como instalación gestionada.
3. **Descarga.** Se escribe en un archivo `.part` dentro de
   `<config>/updates/downloads/<tag>/`. Se admiten reanudaciones con `Range`
   si el servidor responde `206`; se hacen hasta tres intentos con espera
   creciente. Si el servidor no soporta `Range`, se reinicia la descarga. Un
   archivo que excede el tamaño del manifiesto se descarta.
4. **Integridad.** Antes de instalar se comprueba el tamaño exacto y el
   SHA-256 del archivo completo. El archivo `.part` solo pasa a su nombre final
   cuando coincide.
5. **Cierre limpio.** Antes de tocar la instalación se desactiva la captura
   transparente, se detiene el proxy local, se restaura el proxy del sistema y
   se guardan las preferencias. Así no queda red apuntando a un proxy que va a
   desaparecer.
6. **Aplicación por plataforma.** Se describe abajo.
7. **Marcador `update-pending.json`.** Se escribe en
   `<config>/updates/update-pending.json` antes de lanzar el instalador. Al
   arrancar la versión nueva, la app comprueba que su versión alcanza la
   objetivo, borra el marcador y muestra «Actualizado correctamente». Si sigue
   la versión antigua, muestra un diagnóstico («La actualización… no se
   completó») que no bloquea la app y consume el marcador.

Los reintentos manuales reutilizan el archivo ya verificado si sigue en disco;
la instalación vuelve a comprobar el SHA-256 antes de aplicarlo.

### Bloqueo entre instancias

Antes de descargar o instalar se crea `<config>/updates/update.lock` con
`create_new`. Si otra ventana ya está actualizando, la segunda instancia
muestra un error y no inicia la operación. Un bloqueo con más de 30 minutos se
considera abandonado. El archivo se elimina al terminar o al cerrar la app.

### Proxy local y privacidad

Las peticiones al actualizador intentan primero la conexión directa a GitHub.
Si fallan por red, HTTP 408/429 o 5xx, y el proxy local de la app está activo,
se reintenta a través de `127.0.0.1:8081`. El cliente del actualizador no
añade credenciales del portal ni cabeceras de autenticación: si el tráfico usa
el proxy local, es el propio proxy local quien aplica las credenciales del
portal como hace con el resto del tráfico. Los enlaces se restringen a
`github.com` y `*.githubusercontent.com`; las redirecciones se limitan a 10 y
no se permiten URLs con usuario, contraseña ni esquemas distintos de HTTPS
(salvo el servidor local de pruebas en compilaciones de depuración).

Los errores y el registro de la app no incluyen contraseñas, tokens ni
credenciales. El manifiesto y la firma se validan íntegramente en memoria antes
de usarlos.

## Aplicación por plataforma

### macOS

- Se extrae el ZIP con `/usr/bin/ditto` en el directorio de trabajo del
  actualizador.
- Se exige que el contenido sea `UPR Proxy.app` y se verifica con
  `codesign --verify --deep --strict`.
- Se comprueba que el identificador sea `cu.upr.proxy.desktop`, que la versión
  de `Info.plist` coincida con el manifiesto y que el Team ID coincida con el
  de la app instalada (si la instalada lo tiene).
- Si el directorio de la app (normalmente `/Applications`) no es escribible, se
  muestra un error claro y no se intenta elevar privilegios.
- Un ayudante `/bin/sh` embebido en la app (no descargado) espera a que el
  proceso actual termine, mueve el bundle instalado a un respaldo, coloca el
  nuevo, vuelve a verificar la firma y ejecuta `open -n`. Si algo falla,
  restaura el respaldo y relanza la versión anterior.

### Windows

- Se detecta una instalación gestionada por Inno Setup consultando el
  registro (`HKCU`/`HKLM`, incluido `WOW6432Node`) por
  `{8B4E6F7A-7E2D-4C9B-A1F5-6D3C9E8A0B21}_is1` y comparando la ruta con la del
  ejecutable actual, además de las rutas habituales de instalación.
- Se copia el instalador verificado a `%TEMP%\upr-proxy-update-*` junto a un
  `apply.cmd` generado por la app. El script se ejecuta oculto
  (`CREATE_NO_WINDOW`), espera a que termine el proceso actual, ejecuta el
  instalador con `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOCANCEL` y, solo
  si termina con código 0, relanza la app instalada.
- Las instalaciones portables (ZIP) o en rutas no reconocidas no se
  autorreemplazan: el diálogo muestra **Descargar** y abre la página de la
  release.
- Si el repositorio tiene configurados los secretos `WINDOWS_CERT_PFX`
  (PKCS#12 en base64) y `WINDOWS_CERT_PASSWORD`, el workflow firma con
  Authenticode los ejecutables y el instalador antes de publicarlos. Si no
  existen, se omite la firma Authenticode; la integridad de la actualización
  sigue cubierta por la firma Ed25519 del manifiesto y el SHA-256 del
  artefacto.

### Linux

- **`.tar.gz` de usuario** (`PREFIX/bin/upr-proxy-desktop`, por defecto
  `~/.local`): se extrae con `flate2` + `tar` aplicando límites de tamaño
  (256 MiB) y número de entradas (10 000), rechazando rutas absolutas, `..`,
  enlaces simbólicos, dispositivos y cualquier entrada que no sea archivo
  regular o directorio. Se reemplazan de forma atómica `bin/upr-proxy-desktop`
  y `bin/upr-proxy-cli` (permisos `0755`). Si existen los directorios
  correspondientes en el prefijo, también se actualizan el icono y el
  `.desktop` (permisos `0644`); si no se pueden escribir, no invalidan la
  actualización. Después se relanza el binario nuevo.
- **`.deb` del sistema** (`/usr/lib/upr-proxy/...`): se copia el `.deb`
  verificado a un directorio temporal legible (`0755`/`0644`) y se ejecuta
  `pkexec env DEBIAN_FRONTEND=noninteractive apt-get install -y <deb>`. Si
  funciona, se relanza `/usr/bin/upr-proxy-desktop`. Si `pkexec` no existe, el
  usuario cancela o `apt-get` falla, se conserva el `.deb` en
  `/tmp/upr-proxy-update-<pid>/` y se muestra la orden
  `sudo apt install "<ruta>"` para completarla manualmente.
- Otras ubicaciones (por ejemplo `/opt`) se consideran instalaciones no
  gestionadas y solo muestran el aviso con enlace a la release.

## Publicación de una release

El workflow `.github/workflows/release.yml` se dispara con tags
`desktop-v*`. En el job `publicar`:

1. Se descargan todos los artefactos de macOS, Linux y Windows.
2. Se genera `SHA256SUMS.txt`.
3. Se construye `upr-proxy-manifest` y se ejecuta `generate` con la versión del
   workspace y las notas extraídas de `CHANGELOG.md`.
4. Se firma con `UPDATE_SIGNING_KEY` usando `--key-id desktop-2026-01`. La
   herramienta autoverifica la firma contra las claves públicas embebidas y
   falla si la clave no corresponde o si falta algún artefacto esperado.
5. Se adjuntan `manifest.json` y `manifest.json.sig` a la release.
6. Se descargan de nuevo desde la release publicada, se comparan byte a byte
   con los generados y se vuelve a verificar la firma.

Comandos locales equivalentes:

```sh
cargo run --locked -p upr-proxy-update --bin upr-proxy-manifest -- \
  generate --release-dir dist --version 1.1.0 --notes-file dist/release-notes.txt
UPDATE_SIGNING_KEY="$(cat ruta/clave.pem)" \
  cargo run --locked -p upr-proxy-update --bin upr-proxy-manifest -- \
  sign --manifest dist/manifest.json --key-id desktop-2026-01
cargo run --locked -p upr-proxy-update --bin upr-proxy-manifest -- \
  verify --manifest dist/manifest.json --sig dist/manifest.json.sig
```

Para pruebas locales sin publicar se puede usar `--key-file` con una clave
propia y un servidor HTTP local; el cliente solo acepta HTTP local en
compilaciones de depuración y únicamente si se define
`UPR_PROXY_UPDATE_TEST_BASE`.

## Pruebas

- `crates/update`: firma y manipulación del manifiesto, clave desconocida,
  validación de campos y nombres, comparación de versiones, selección de
  activos, descarga con servidor local simulado (200, 206 con `Range`, 503,
  tamaño incorrecto, SHA-256 incorrecto, cancelación, redirecciones),
  extracción segura de `.tar.gz`, bloqueo entre instancias, marcador pendiente
  y CLI `generate`/`sign`/`verify`.
- `crates/app`: estados del diálogo (aviso, obligatorio no bloqueante,
  pospuesto, reapertura manual, descarga, cancelación, error, reintento),
  confirmación y diagnóstico del marcador pendiente y reutilización de la
  descarga verificada.
