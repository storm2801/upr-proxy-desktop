# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/).
Versionado semántico independiente del repositorio Android.

## [No publicado]

## [0.1.1] - 2026-12-16

### Cambiado

- Interfaz rediseñada: cabecera con degradado y píldora de estado, dos columnas
  centradas con ancho máximo (se ve bien maximizada), tarjetas con sombra suave
  y espaciado uniforme.
- Tipografía Inter con pesos reales (regular, medium, semibold, bold) incluida
  en el binario. Antes todo el texto usaba la única variante fina de egui.
- Preferencias del sistema en su propia tarjeta, con interruptores animados y
  descripción de cada opción.
- Con el proxy activo, los campos de cuenta y servidor quedan en solo lectura y
  muestran un aviso; detener el proxy los vuelve a habilitar.
- Icono de la app con fondo verde degradado y el logo en blanco.

### Añadido

- Tamaño de ventana inicial de 960×780 y ancho de contenido máximo de 1080 px.
- Captura de la interfaz en el README.

## [0.1.0] - 2026-12-16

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
- Interfaz de escritorio con cabecera, tarjeta de estado, métricas de
  conexiones, datos y tiempo activo, y configuración plegable.
- Puerto local configurable desde la ventana.
- Métricas del proxy: conexiones totales y activas, bytes de bajada y subida,
  tiempo activo.
- Respaldo automático a `10.2.1.80` cuando `proxy.upr.edu.cu` no resuelve.
- Dominios locales en la lista de exclusión del proxy del sistema.
- Bandeja del sistema con menú para abrir, conectar, entrar al portal y salir.
- Cerrar la ventana a la bandeja, sin cortar el proxy.
- Arranque automático al iniciar sesión en macOS (LaunchAgent), Linux
  (`~/.config/autostart`) y Windows (clave `Run`).
- Flag `--autostart on|off|status` en la CLI.
- Flag `--diagnose`: red, DNS, TCP, proxy y credenciales paso a paso.
- Logo de la app Android en la ventana, el Dock y la bandeja.
- Empaquetado de macOS: `.app` universal, icono `.icns`, firma ad-hoc, ZIP y DMG.
- Flujo de publicación `release.yml` con etiquetas `desktop-v*`.

### Corregido

- El HTTP plano añade `Proxy-Authorization` y se envía directo al upstream.
  Antes viajaba dentro de un `CONNECT` al puerto 80, que Squid suele rechazar.
- La detección de bucle también cubre destinos en URI absoluta.
- La lista de exclusión del proxy en macOS se conserva y se amplía, en vez de
  reemplazarse.
