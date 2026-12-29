# Preguntas frecuentes (FAQ)

Respuestas rápidas sobre UPR Proxy Desktop. Para instalar paso a paso,
consulta el [README](../README.md) y
[Actualizaciones firmadas](ACTUALIZACIONES.md).

## Instalación y sistemas operativos

### ¿Qué es UPR Proxy Desktop?

Es un proxy local en `127.0.0.1:8081` que encadena el tráfico al proxy de la
UPR con tus credenciales del portal. Funciona en **macOS 11+**, **Windows 10 u
11** y **Linux x86_64 o arm64**. No es la app Android; esa vive en
[storm2801/upr-proxy](https://github.com/storm2801/upr-proxy).

### ¿Cómo lo instalo?

- **macOS y Linux:** ejecuta el instalador de una línea del
  [README](../README.md#instalación-rápida); descarga la última release,
  verifica su SHA-256 y deja la app lista.
- **Windows:** usa el instalador gratuito de PowerShell de una línea del
  [README](../README.md#instalación-rápida), que verifica el SHA-256 y quita la
  marca de Internet, o descarga y ejecuta
  `UPR-Proxy-<versión>-windows-setup.exe`.
- También hay paquetes manuales: `.dmg`/`.pkg`/`.zip` en macOS, `.deb`/`.tar.gz`
  en Linux y portables `.zip` en Windows.

### macOS dice que la app no se puede abrir

La firma es **ad-hoc** y no está notarizada, para no depender de una cuenta de
pago de Apple Developer. El **método principal** es el instalador de una línea,
que no pasa por Gatekeeper porque `curl` no marca cuarentena y el script ejecuta
`xattr -cr`:

```sh
curl -fsSL https://raw.githubusercontent.com/storm2801/upr-proxy-desktop/main/scripts/install-macos.sh | bash
```

Si descargas el DMG, PKG o ZIP desde el navegador, macOS los marca en
cuarentena y Gatekeeper muestra «Apple could not verify…». Ese primer aviso
solo ofrece mover a la papelera. Para abrirlos:

1. Pulsa **Listo** (o **Done** en inglés).
2. Abre **Ajustes del Sistema → Privacidad y seguridad**.
3. En la sección **Seguridad**, pulsa **Abrir de todos modos** junto al aviso
   de UPR Proxy.
4. Autentica con Touch ID o tu contraseña y confirma **Abrir de todos modos**.
5. Vuelve a abrir el `.pkg` (o la app) e instálalo.

También puedes quitar la cuarentena desde Terminal:

```sh
xattr -dr com.apple.quarantine "/Applications/UPR Proxy.app"
```

### Windows muestra SmartScreen o no deja abrir la app

Los ejecutables no llevan firma Authenticode de pago. Usa el instalador gratuito
del [README](../README.md#instalación-rápida): descarga el ZIP portable, verifica
el SHA-256 y ejecuta `Unblock-File`, así SmartScreen no muestra el aviso.

Si usaste el `setup.exe` descargado desde el navegador, pulsa **Más información →
Ejecutar de todas formas**.

### ¿Qué necesita Linux?

- `iptables`, `ip6tables` y `pkexec` (polkit) para la captura transparente.
- `gsettings` en GNOME o `kwriteconfig` en KDE/Plasma para el proxy del sistema.
- `wl-copy` en Wayland o `xclip`/`xsel` en X11 para copiar el registro.
- D-Bus y, en GNOME, la extensión *AppIndicator* para el icono de bandeja.

### Windows pide permisos de administrador

La captura transparente crea un túnel TUN y el proxy del sistema cambia
ajustes de red. Por eso Windows muestra UAC al conectar con esa opción activa.
Si no la necesitas, desactívala en **Ajustes**.

## Uso diario

### ¿Tengo que configurar el proxy en cada aplicación?

No si activas **Usar proxy del sistema** o **Capturar tráfico de todas las
apps**. Para herramientas de terminal que respetan variables de entorno,
también puedes usar:

```sh
eval "$(upr-proxy-cli --env)"
```

Las variables solo duran esa sesión de terminal. `git` por SSH (`git@github.com:...`)
no usa el proxy HTTP; usa remotos HTTPS o la captura transparente.

### ¿Por qué SSH o algunos destinos no pasan por el proxy?

La captura transparente cubre TCP/443 y TCP/80 en Linux y TCP IPv4 en macOS y
Windows. SSH (puerto 22), UDP distinto de Telegram y TLS sin SNI no se
interceptan. Es una limitación de la red, no un fallo de la app.

### ¿Funciona con otra VPN activa?

No. Otra VPN que cambie las rutas puede chocar con la captura transparente.
Desactívala mientras uses la captura.

### ¿Dónde están mis credenciales?

Solo en el **llavero del sistema** (Keychain en macOS, Credential Manager en
Windows, Secret Service en Linux). Nunca se escriben en `prefs.json`, en el
registro ni en el diario de recuperación.

### ¿Qué pasa si la app se cierra de golpe o se suspende el equipo?

Antes de tocar la red, la app guarda una instantánea no secreta en
`recovery.json` dentro de su carpeta de configuración. Al volver a abrirla se
limpian capturas huérfanas y se restaura el proxy del sistema que había antes.
Si la restauración falla, el diario se conserva y se reintenta en el siguiente
arranque. Una segunda instancia bloqueada por `app.lock` no toca la red.

### La conexión se cayó al cambiar de WiFi o de cable

Mientras está conectada, la app comprueba cada 20 segundos el proxy de la UPR,
la captura y el proxy del sistema. Ante un cambio de red, una suspensión o una
caída del proxy local, revalida y reintenta con esperas crecientes. El detalle
técnico queda en el registro; la tarjeta muestra el siguiente paso.

### ¿Qué contiene el diagnóstico exportado?

Desde **Registro → Exportar diagnóstico** se guarda un `.txt` con el estado de
la app y el registro ya sanitizado. No incluye usuario, contraseña, tokens ni
credenciales. Aun así, puede mostrar el servidor configurado y destinos de
red: revísalo antes de compartirlo. El detalle de seguridad está en
[SECURITY.md](../SECURITY.md).

## Actualizaciones

### ¿Cómo se actualiza la app?

La app consulta un manifiesto firmado con **Ed25519**, verifica la firma con
la clave pública embebida, comprueba tamaño y SHA-256 del artefacto y lo
instala. Avisa al abrir, cada 6 horas y al pulsar **Buscar actualizaciones**
en **Acerca de**. El campo `mandatory` solo cambia el énfasis: **Más tarde**
siempre está disponible.

### Vengo de 1.0.7 o anterior

Las versiones anteriores a 1.1.0 no tienen actualizador firmado. Instala
**1.2.7** una vez de forma manual desde
[Releases](https://github.com/storm2801/upr-proxy-desktop/releases/latest)
encima de la versión anterior; las credenciales del llavero y las preferencias
se conservan. A partir de ahí, las próximas actualizaciones se avisan e
instalan desde la app.

### Acabo de instalar una versión manualmente y aparece un aviso

Es el aviso de instalación manual. Explica que la instalación se completó y
que las siguientes actualizaciones se instalarán desde la app. Se descarta con
**Entendido** y no vuelve a mostrarse mientras no cambies de versión.

### macOS vuelve a avisar de la app tras actualizar

La app se distribuye con firma ad-hoc. Tras una actualización automática,
puede ser necesario volver a permitir la apertura desde **Privacidad y
seguridad** o quitar la cuarentena con `xattr`.

## Accesibilidad

### ¿Funciona con lector de pantalla y teclado?

Sí. La interfaz expone roles y etiquetas accesibles, se opera con **Tab**,
**Espacio** o **Intro** y los diálogos se cierran con **Escape** y devuelven
el foco al control anterior.

### ¿Cómo desactivo las animaciones?

Activa **Ajustes → Reducir movimiento**. Se pausan las animaciones y los
cursores parpadeantes; la preferencia se guarda entre sesiones.

## Soporte

### ¿Dónde reporto un problema?

Abre un [issue](https://github.com/storm2801/upr-proxy-desktop/issues/new/choose)
con la versión, el sistema operativo, los pasos y el diagnóstico sanitizado.
Para vulnerabilidades, usa el aviso privado de seguridad descrito en
[SECURITY.md](../SECURITY.md); no publiques detalles en un issue.
