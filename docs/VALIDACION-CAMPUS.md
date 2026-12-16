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
- [ ] Desde la bandeja: **Desconectar**, **Conectar**, **Iniciar sesión en el
      portal**, **Salir**.
- [ ] Al salir desde la bandeja, el proxy del sistema queda restaurado.
- [ ] Activar **Arrancar al iniciar sesión** y comprobar el elemento de inicio:

```sh
ls ~/Library/LaunchAgents/cu.upr.proxy.desktop.plist
```

- [ ] Desactivarlo y confirmar que el archivo desaparece.

## Qué anotar si algo falla

- Salida completa de `upr-proxy-cli --diagnose`.
- Hora y red (WiFi o cable).
- ¿Funciona `curl -x http://127.0.0.1:8081 https://example.com`?
- ¿El fallo es en el portal, en el proxy o al cambiar el proxy del sistema?

Con eso se puede reproducir sin volver al campus.
