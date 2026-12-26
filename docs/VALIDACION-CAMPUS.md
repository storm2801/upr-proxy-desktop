# Validación en el campus

Todo lo que se puede probar sin la red de la UPR ya está probado con un proxy
falso. Esta lista cubre lo que solo se puede comprobar dentro del campus.

## Antes de salir de casa

- [ ] Instalar la última release con `scripts/install-macos.sh` (gratis y sin
      aviso de Gatekeeper) en `/Applications`.
- [ ] Abrir la app una vez y guardar credenciales del portal.
- [ ] Comprobar que sin red UPR la app dice **Sin conexión**, nunca
      **Conectado**.
- [ ] Con credenciales incorrectas, pulsar **Conectar**: debe mostrar el error
      de credenciales y no activar el proxy local ni el del sistema.
- [ ] Ejecutar `upr-proxy-cli --autostart status` (debe decir `desactivado` si
      aún no lo has activado).

## 1. Red y proxy

Conectado a la WiFi `UPR` (o cable), sin VPN:

```sh
upr-proxy-cli --diagnose
```

Resultado esperado:

| Paso | Esperado |
| --- | --- |
| 1. Red UPR | `sí` |
| 2. Credenciales | `configuradas` |
| 3. DNS principal | una o varias IP de `10.2.x.x` |
| 4. TCP `:8080` | `abierto` |
| 5. Proxy | «El proxy responde y acepta las credenciales.» |

Si falla el paso 3 pero el 4 llega por `10.2.1.80`, el respaldo funciona: anota
el resultado para revisar DNS más adelante.

## 2. Portal cautivo

```sh
upr-proxy-cli --portal-login
```

Esperado: mensaje de sesión iniciada o de acceso ya concedido. Si el portal pide
captcha, el login automático no puede resolverlo: ábrelo en el navegador a mano
y repite el paso 1.

## 3. Proxy local

En una terminal:

```sh
upr-proxy-cli
```

En otra:

```sh
curl -sS -o /dev/null -w "https=%{http_code}\n" -x http://127.0.0.1:8081 https://example.com
curl -sS -o /dev/null -w "http=%{http_code}\n"  -x http://127.0.0.1:8081 http://example.com
```

Esperado: `200` en ambos. El HTTP plano debe funcionar: es la prueba de que el
reenvío directo con `Proxy-Authorization` sirve contra el Squid real.

Con el proxy local en marcha, en otra terminal:

```sh
eval "$(upr-proxy-cli --env)"
curl -I https://github.com
curl -I http://example.com
git ls-remote https://github.com/storm2801/upr-proxy-desktop.git HEAD
```

Las variables exportadas deben apuntar a `http://127.0.0.1:8081`. Si necesitas
`sudo` en este modo, usa `sudo -E` (si `sudoers` lo permite) o la captura
transparente.

## 4. Credenciales incorrectas

```sh
upr-proxy-cli --user TU_USUARIO --password incorrecta --test
echo $?
```

Esperado: código `3`, mensaje de credenciales rechazadas. La app **no** debe
mostrar estado conectado ni dejar el proxy local escuchando.

## 5. Proxy del sistema

1. Abrir la app, pulsar **Conectar** con «Configurar el proxy del sistema»
   activado.
2. Abrir `https://example.com` en el navegador.
3. Pulsar **Desconectar** y comprobar que el navegador sigue navegando.

Si algo se cuelga, restaurar la red:

```sh
networksetup -setwebproxystate "Wi-Fi" off
networksetup -setsecurewebproxystate "Wi-Fi" off
```

## 6. Bandeja y arranque

- [ ] Cerrar la ventana: se oculta y el proxy sigue activo.
- [ ] La bandeja muestra solo el logo, sin texto: gris con insignia «X»
      desconectado y verde con marca de verificación conectado.
- [ ] Desde la bandeja: **Desconectar**, **Conectar**, **Iniciar sesión en el
      portal**, **Salir**.
- [ ] Al salir desde la bandeja, el proxy del sistema queda restaurado.
- [ ] Activar **Arrancar al iniciar sesión** y comprobar el elemento de inicio:

```sh
ls ~/Library/LaunchAgents/cu.upr.proxy.desktop.plist
```

- [ ] Desactivarlo y confirmar que el archivo desaparece.

## Pendiente de red UPR · versión `1.2.0` (2026-12-25)

Comprobaciones que requieren la WiFi o el cable de la UPR y que siguen
pendientes de ejecución manual:

- [ ] Primera instalación manual de `1.2.0` desde una versión anterior a
      `1.1.0` (por ejemplo `1.0.7`): conserva credenciales del llavero y
      preferencias, y muestra el aviso de instalación manual.
- [ ] Actualización desde `1.1.1` a `1.2.0` con el actualizador firmado.
- [ ] `kill -9` en mitad de una sesión con proxy del sistema y captura
      transparente activos: al reabrir se restauran los ajustes anteriores y no
      quedan reglas huérfanas.
- [ ] Cambio de WiFi a cable (y vuelta) con la app conectada: el supervisor
      revalida el proxy y la captura, reintenta con esperas crecientes y avisa
      en la tarjeta si falla.
- [ ] Suspensión y reanudación del equipo con la app conectada.
- [ ] Sesión de portal cautivo caducada: el aviso y el reintento son
      comprensibles y no muestran detalles técnicos crudos.
- [ ] Exportar diagnóstico tras un fallo real y confirmar que el `.txt` no
      contiene usuario, contraseña ni tokens.

## Qué anotar si algo falla

- Salida completa de `upr-proxy-cli --diagnose`.
- Hora y red (WiFi o cable).
- ¿Funciona `curl -x http://127.0.0.1:8081 https://example.com`?
- ¿El fallo es en el portal, en el proxy o al cambiar el proxy del sistema?

Con eso se puede reproducir sin volver al campus.

## Resultados · macOS `0.5.3` (2026-12-18)

Prueba real en la red de la UPR con la release `0.5.3` instalada en macOS.
Evidencia: registro de la app enviado por el usuario tras la sesión.

| Comprobación | Resultado |
| --- | --- |
| Arranque y preferencias | OK: versión `0.5.3` y `prefs.json` cargado |
| Red UPR detectada | OK (`red_upr=true`) |
| Prueba del proxy | OK: «El proxy responde y acepta las credenciales.» |
| Proxy local | OK: escucha en `127.0.0.1:8081` |
| Captura transparente | OK: activada |
| Proxy del sistema | OK: activado a `127.0.0.1:8081` |
| Uso real de la red | OK: el usuario confirmó que la app funciona bien |
| Copiar registro | OK: 51 líneas copiadas al portapapeles |

Pendiente de comprobar en macOS: portal cautivo con sesión caducada,
credenciales incorrectas, desconexión y restauración del proxy del sistema,
bandeja y arranque automático.

### Avisos normales del proxy UPR

El registro muestra avisos de destinos concretos que el proxy de la UPR no
atiende; la app falla ese túnel y el resto sigue funcionando:

- `403 Forbidden` en `imap.gmail.com` (puertos 993, 143 y 585): el proxy UPR
  bloquea esos puertos.
- Tiempo agotado leyendo la respuesta `CONNECT` en destinos de Apple Push
  (`*.push.apple.com:5223`), WhatsApp, Facebook y `www.amazon.com:443`: el
  proxy UPR no responde a tiempo para esos destinos.
- IPv6 literal (`2a03:2880:...:5222`): el proxy UPR no enruta IPv6; la
  conexión falla y la app reintenta por IPv4.
- IP literal (`157.240.3.55:443`, etc.): Squid puede rechazar `CONNECT` a una
  IP literal; la app lo avisa en el registro.

## Resultados · macOS `0.5.4` (2026-12-18)

Revisión real de la bandeja en la barra de menús de macOS con la app de
desarrollo y upstream simulado en `127.0.0.1:18080` (sin tocar el proxy del
sistema ni `prefs.json`).

| Comprobación | Resultado |
| --- | --- |
| Icono sin texto | OK: solo el logo, sin «UPR Proxy» junto al icono |
| Estado desconectado | OK: icono gris con insignia «X» |
| Estado conectado | OK: icono verde con marca de verificación |
| Tooltip | OK: «UPR Proxy · Conectado» / «UPR Proxy · Desconectado» |
| Tamaño y alineación | OK: mismo tamaño visual que los iconos del sistema |

## Resultados · macOS `1.0.0` (2026-12-19)

Validación visual de la interfaz `1.0.0` con upstream simulado en
`127.0.0.1:18080` y un `HOME` temporal, sin tocar el proxy del sistema ni el
`prefs.json` real. Las capturas finales están en
`docs/assets/screenshots/` y la demostración animada en
`docs/assets/demo.gif`.

| Comprobación | Resultado |
| --- | --- |
| Tema oscuro y claro | OK: inicio, conectado, «Acerca de» y tema claro revisados visualmente |
| Ondas de fondo y orbe | OK: movimiento continuo en reposo y pausa con la ventana oculta o minimizada |
| Onda de conexión | OK: nace detrás del botón, recorre la tarjeta y se desvanece al completar la transición verde |
| «Acerca de» | OK: modal compacto con creadores enlazados, enlace al repositorio, atribución de Slint y botón «Cerrar» |
| Instalador Linux | OK: `scripts/install-linux.sh --local` verificado con paquete simulado, SHA-256 y prefijo temporal |
| Calidad | OK: `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo test --locked --workspace` y build release `1.0.0` |
| Red del campus | Sin acceso a la red UPR real durante esta revisión; pendiente de repetir la prueba de campus con `1.0.0` |
