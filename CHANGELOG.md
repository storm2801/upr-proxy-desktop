# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/).
Versionado semántico independiente del repositorio Android.

## [No publicado]

## [0.1.0] - en desarrollo

### Añadido

- Workspace de Rust con `crates/core` y `apps/cli`.
- Configuración con valores por defecto de la UPR: `proxy.upr.edu.cu:8080`,
  escucha local en `127.0.0.1:8081`.
- Cliente del proxy UPR con `CONNECT` y autenticación Basic.
- Error tipado para el `407` del upstream: credenciales incorrectas nunca
  producen un estado conectado falso.
- Servidor local que acepta HTTP `CONNECT` y SOCKS5 en el mismo puerto.
- Reenvío de HTTP plano con URI absoluta.
- Detección de bucle: rechaza peticiones dirigidas al propio proxy local.
- CLI `upr-proxy-cli`.
- Tests de integración contra un proxy upstream falso.
- Credenciales en el llavero del sistema con `keyring`.
- Detección de la red UPR por dirección `10.2.0.0/16`.
- Auto-login del portal cautivo portado de la app Android.
- Prueba de conexión tipada con respaldo a `10.2.1.80`.
- Flags de CLI: `--test`, `--portal-login`, `--save-credentials`,
  `--forget-credentials`.
- Aplicación de escritorio con `eframe`: credenciales, iniciar/detener,
  prueba de conexión, login del portal y guardado en el llavero.
- Activación y restauración del proxy del sistema en macOS, Linux (GNOME) y
  Windows.
