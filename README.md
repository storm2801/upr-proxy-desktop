# UPR Proxy Desktop

Proxy local para la red de la Universidad de Pinar del Río (UPR), escrito en Rust
y multiplataforma: macOS, Linux y Windows.

El proxy de la UPR pide autenticación Basic y solo permite salir por
`proxy.upr.edu.cu:8080`. Esta aplicación levanta un proxy local sin
autenticación en `127.0.0.1:8081` y encadena todo el tráfico al upstream con tus
credenciales del portal.

## Créditos

- **@storm2801** — idea, desarrollo y aplicación original para Android.

Este repositorio es la versión de escritorio. La app Android vive en
[storm2801/upr-proxy](https://github.com/storm2801/upr-proxy).

## Estado

`0.1.0` en desarrollo. Fase actual: aplicación de escritorio.

- [x] Proxy local HTTP `CONNECT`
- [x] Proxy local SOCKS5 en el mismo puerto
- [x] Autenticación Basic contra el proxy de la UPR
- [x] Error de credenciales tipado, nunca un falso "conectado"
- [x] Credenciales en el llavero del sistema
- [x] Auto-login del portal cautivo
- [x] Ventana gráfica con estado, métricas y accesos rápidos
- [x] Activación y restauración del proxy del sistema
- [ ] Bandeja del sistema y arranque automático
- [ ] Actualizador firmado

## Uso

### Aplicación de escritorio

```sh
cargo run -p upr-proxy-desktop
```

Escribe el usuario y la contraseña, guarda las credenciales en el llavero y
pulsa **Conectar**. La ventana muestra el estado, las conexiones activas, los
datos transferidos y el tiempo activo.

- **Configurar el proxy del sistema al conectar**: apunta HTTP y HTTPS del SO a
  `127.0.0.1:8081` y lo restaura al detener.
- **Iniciar sesión en el portal al conectar**: intenta el login cautivo antes de
  usar el proxy.
- **Probar**: abre un túnel real contra el proxy UPR y clasifica el resultado.
- **Portal**: login manual del portal cautivo.
- **Intranet**: abre `http://intranet.upr.edu.cu/` en el navegador.

### Línea de comandos

```sh
cargo run -p upr-proxy-cli -- --user TU_USUARIO --password TU_CONTRASEÑA
```

La contraseña también se puede pasar por variable de entorno:

```sh
export UPR_PROXY_PASSWORD='...'
cargo run -p upr-proxy-cli -- --user TU_USUARIO
```

Luego apunta el proxy del sistema a `127.0.0.1:8081` o prueba directo:

```sh
curl -x http://127.0.0.1:8081 https://example.com
```

Opciones:

| Opción | Por defecto | Descripción |
| --- | --- | --- |
| `--listen` | `127.0.0.1:8081` | Dirección local del proxy |
| `--upstream-host` | `proxy.upr.edu.cu` | Host del proxy de la UPR |
| `--upstream-port` | `8080` | Puerto del proxy de la UPR |
| `--user` | — | Usuario del portal |
| `--password` | — | Contraseña del portal |
| `--save-credentials` | — | Guarda las credenciales en el llavero y sigue |
| `--forget-credentials` | — | Borra las credenciales y sale |
| `--test` | — | Prueba el proxy y sale (`0` ok, `3` credenciales, `4` sin red) |
| `--portal-login` | — | Inicia sesión en el portal antes de arrancar |

Sin `--user`/`--password`, la CLI lee las credenciales del llavero del sistema.

```sh
upr-proxy-cli --save-credentials --user TU_USUARIO --password TU_CONTRASEÑA
upr-proxy-cli --test
```

Las peticiones HTTP planas van directas al proxy de la UPR (no dentro de un túnel
`CONNECT`), porque Squid suele rechazar túneles al puerto 80. Si el nombre
`proxy.upr.edu.cu` no resuelve, se prueba la IP de respaldo `10.2.1.80`.

## Proxy del sistema

La casilla cambia la configuración de red de tu equipo. Si la app se cierra de
golpe mientras el proxy está activo, el sistema queda apuntando a
`127.0.0.1:8081` sin nadie escuchando y pierdes internet. Recupera la red así:

macOS:

```sh
networksetup -setwebproxystate "Wi-Fi" off
networksetup -setsecurewebproxystate "Wi-Fi" off
```

GNOME:

```sh
gsettings set org.gnome.system.proxy mode none
```

## Desarrollo

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Los tests no necesitan la red de la UPR: usan un proxy falso local que exige
Basic auth y devuelve `407` cuando las credenciales fallan.

## Licencia

MIT. Ver [LICENSE](LICENSE).
