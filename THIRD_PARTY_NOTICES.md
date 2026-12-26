# Avisos de terceros

UPR Proxy Desktop es software libre bajo la licencia [MIT](LICENSE) © 2026
storm2801. Además del código propio, el proyecto usa o distribuye los
componentes de terceros que se listan a continuación. Cada uno mantiene su
propia licencia y sus titulares conservan todos los derechos.

## Componentes incluidos en los binarios o instaladores

| Componente | Uso en el proyecto | Licencia | Texto o referencia |
|---|---|---|---|
| **Slint** 1.19.1 (SixtyFPS GmbH) | Interfaz gráfica | GPL-3.0-only, Royalty-free 2.0 (Desktop/Mobile/Web) o licencia comercial | `https://github.com/slint-ui/slint/blob/master/LICENSES/` (se incluye `GPL-3.0-only.txt`, `LicenseRef-Slint-Royalty-free-2.0.md` y `LicenseRef-Slint-Software-3.0.md` en el crate distribuido por crates.io) |
| **Outfit** (The Outfit Project Authors) | Tipografía de la interfaz | SIL Open Font License 1.1 | [`apps/desktop/assets/fonts-outfit/OFL.txt`](apps/desktop/assets/fonts-outfit/OFL.txt) |
| **Inter** (The Inter Project Authors) | Tipografía de la interfaz | SIL Open Font License 1.1 | [`apps/desktop/assets/fonts/OFL.txt`](apps/desktop/assets/fonts/OFL.txt) |
| **Wintun** (WireGuard LLC) | `wintun.dll` para el túnel TUN en Windows | Licencia de binarios precompilados de Wintun | [`installer/windows/WINTUN-LICENSE.txt`](installer/windows/WINTUN-LICENSE.txt) |

Slint se usa con la licencia Royalty-free 2.0 (o, a elección de quien
distribuya una compilación, con otra de las licencias ofrecidas por SixtyFPS
GmbH). El código de Slint no se modifica. La aplicación se distribuye bajo MIT
en la medida permitida por las licencias de sus dependencias.

## Dependencias de Rust enlazadas en los binarios

Las siguientes crates se enlazan en los binarios de la app y la CLI. Sus
versiones exactas están fijadas en `Cargo.lock` y sus textos de licencia se
distribuyen con cada crate en crates.io y en el registro local de Cargo.

| Crate | Licencia |
|---|---|
| `tokio` | MIT |
| `tracing`, `tracing-subscriber` | MIT |
| `base64` | MIT OR Apache-2.0 |
| `if-addrs` | MIT OR BSD-3-Clause |
| `keyring` | MIT OR Apache-2.0 |
| `libc` | MIT OR Apache-2.0 |
| `serde`, `serde_json` | MIT OR Apache-2.0 |
| `socket2` | MIT OR Apache-2.0 |
| `thiserror` | MIT OR Apache-2.0 |
| `futures` | MIT OR Apache-2.0 |
| `getrandom` | MIT OR Apache-2.0 |
| `netstack-smoltcp` | MIT OR Apache-2.0 |
| `reqwest` | MIT OR Apache-2.0 |
| `tun` | WTFPL |
| `windows-sys` | MIT OR Apache-2.0 |
| `winresource` | MIT |
| `clap` | MIT OR Apache-2.0 |
| `ed25519-dalek` | BSD-3-Clause |
| `flate2` | MIT OR Apache-2.0 |
| `sha2` | MIT OR Apache-2.0 |
| `tar` | MIT OR Apache-2.0 |
| `slint-build` (solo compilación) | GPL-3.0-only OR Royalty-free 2.0 OR comercial |

Las dependencias transitivas correspondientes también se enlazan bajo sus
propias licencias; la lista completa y sus versiones se puede obtener con
`cargo tree --locked`.

## Servicios externos

- **GitHub Releases** se usa para publicar y descargar actualizaciones.
- **La red de la UPR** (proxy y portal cautivo) es el destino de la conexión
  configurada por el usuario.

UPR Proxy Desktop es un proyecto independiente y no cuenta con patrocinio,
respaldo ni mantenimiento oficial de la Universidad de Pinar del Río. Consulta
[TERMS.md](TERMS.md) y [PRIVACY.md](PRIVACY.md).
