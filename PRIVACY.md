# Política de privacidad

Última actualización: 25 de diciembre de 2026.

Esta política describe qué datos trata **UPR Proxy Desktop** (la «app»), su CLI
y este repositorio, y con qué finalidad.

## 1. Responsable

UPR Proxy Desktop es un proyecto independiente mantenido por la comunidad. No
cuenta con afiliación, patrocinio ni respaldo oficial de la Universidad de
Pinar del Río (UPR) ni de sus dependencias. El responsable del tratamiento es
el mantenedor del proyecto, [@storm2801](https://github.com/storm2801),
contactable en el [repositorio](https://github.com/storm2801/upr-proxy-desktop).
Para vulnerabilidades, usa el aviso privado descrito en
[SECURITY.md](SECURITY.md).

## 2. Resumen

- **Sin telemetría, analíticas ni rastreo.** La app no envía estadísticas de
  uso a ningún servidor del proyecto.
- **Sin cuentas propias.** No hay registro ni inicio de sesión en servidores del
  proyecto.
- **Las credenciales del campus se guardan en el llavero del sistema**, nunca
  en archivos de configuración.
- **El diagnóstico solo sale del equipo si el usuario lo comparte**, después de
  exportarlo manualmente y revisarlo.

## 3. Datos que la app guarda en tu equipo

| Dato | Ubicación | Finalidad |
|---|---|---|
| Usuario y contraseña del portal UPR | Llavero del sistema (Keychain en macOS, Credential Manager en Windows, Secret Service en Linux) | Autenticación ante el proxy y el portal de la UPR |
| Preferencias de red y de interfaz | `prefs.json` en el directorio de configuración de la app (`~/Library/Application Support/UPR Proxy` en macOS, `$XDG_CONFIG_HOME/upr-proxy` o `~/.config/upr-proxy` en Linux, `%APPDATA%\UPR Proxy` en Windows) | Recordar opciones como proxy del sistema, captura transparente, tema, arranque automático o reducir movimiento |
| Diario de recuperación de red | `recovery.json` en la misma carpeta | Restaurar el proxy del sistema y limpiar capturas tras un cierre anormal; no guarda usuario, contraseña ni tokens |
| Bloqueo de instancia y de actualización | `app.lock`, `updates/update.lock` | Evitar dos instancias simultáneas o actualizaciones concurrentes |
| Descargas y estado del actualizador | `updates/` en la carpeta de configuración | Guardar descargas parciales, manifiestos y estado de la actualización; los temporales antiguos se limpian |
| Registro de sesión | Solo en memoria | Mostrar el registro y exportar diagnóstico; no se escribe en disco salvo que el usuario exporte el diagnóstico |
| Diagnóstico exportado | `Descargas/UPR Proxy/diagnostico-*.txt` o `Documentos/UPR Proxy/` (o la carpeta de configuración si no existen) | Lo genera el usuario al pulsar «Exportar diagnóstico»; incluye versión, sistema y registro saneado |

La app no lee el contenido de tu navegación ni guarda el historial de tráfico.
Las métricas y contadores de sesión viven en memoria.

## 4. Datos que se envían fuera del equipo

La app solo se comunica con:

- **El proxy de la UPR** (`proxy.upr.edu.cu:8080`, con respaldo en la IP
  `10.2.1.80`): envía usuario y contraseña mediante autenticación Basic y las
  conexiones a los destinos que solicites. Ese tráfico depende de la red del
  campus y de sus políticas, no del proyecto.
- **El portal cautivo de la UPR**: cuando el login automático o manual está
  activo, envía las credenciales del usuario al portal de la universidad para
  iniciar sesión. El usuario también puede abrir la intranet desde la app.
- **GitHub Releases**: al comprobar actualizaciones o descargar artefactos, la
  app envía peticiones HTTPS a `github.com` y a los servidores de descarga de
  GitHub. No envía credenciales del campus. GitHub aplica su propia política de
  privacidad. La comprobación automática no revela más datos que una petición
  HTTP normal a GitHub.

La app no envía datos a servidores propios del proyecto ni los vende o comparte
con terceros con fines comerciales.

## 5. Diagnósticos y registros

- El registro de la sesión se mantiene solo en memoria y pasa por un redactor
  que oculta contraseñas, tokens, cabeceras `Authorization`/cookies, parámetros
  sensibles y los valores activos de usuario y contraseña.
- «Exportar diagnóstico» guarda un archivo `.txt` local con la versión, el
  sistema operativo, el estado y el registro saneado. **No se envía
  automáticamente.** Aun así, puede incluir el servidor configurado y destinos
  de red: revísalo antes de compartirlo en un issue o reporte.
- Los reportes de seguridad deben enviarse por el aviso privado descrito en
  [SECURITY.md](SECURITY.md), nunca en issues públicos con secretos.

## 6. Menores

La app no está dirigida a menores de 13 años y no recopila datos personales de
menores de forma consciente. Las credenciales de la red del campus son las del
usuario que las introduce.

## 7. Conservación y eliminación

Los datos permanecen en tu equipo hasta que los borres:

- Para olvidar las credenciales guardadas: usa «Olvidar credenciales» en la
  interfaz, ejecuta `upr-proxy-cli --forget-credentials` o bórralas desde el
  llavero del sistema.
- Para borrar preferencias, diario de recuperación y estado del actualizador:
  cierra la app y elimina su carpeta de configuración.
- Para borrar un diagnóstico exportado: elimina el archivo de `Descargas` o
  `Documentos`.
- Al desinstalar la app no se borran automáticamente los archivos de
  configuración ni las credenciales del llavero; bórralos siguiendo los pasos
  anteriores si lo deseas.

## 8. Seguridad

Las credenciales se guardan en el llavero del sistema. El actualizador verifica
la firma Ed25519 del manifiesto, el SHA-256 y el tamaño del artefacto. La
captura transparente y el proxy local rechazan destinos locales para evitar
bucles. Ninguna medida de seguridad es infalible; consulta
[SECURITY.md](SECURITY.md) para reportar problemas.

## 9. Derechos

Como los datos se guardan localmente y el proyecto no mantiene una base de
datos de usuarios, puedes ejercer el acceso, la rectificación y la supresión
directamente en tu equipo. Para cualquier duda, contacta con el mantenedor en
el repositorio.

## 10. Cambios en esta política

Esta política puede actualizarse si cambian la app o sus prácticas de datos. La
versión vigente se publica en este archivo con su fecha de actualización.

## 11. Terceros

La Universidad de Pinar del Río, GitHub y los proveedores de tu sistema
operativo y llavero tienen sus propias políticas de privacidad. Este proyecto
no controla esos servicios ni sus prácticas.
