# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/).
Versionado semántico independiente del repositorio Android.

## [1.2.7] - 2026-12-29

### Añadido

- **«Acerca de» · Creadores**: el botón de LinkedIn de Héctor Manuel abre su
  perfil. El botón de Marcel sigue atenuado y deshabilitado hasta tener su
  perfil.
- **Capturas y demostración**: capturas nuevas de la interfaz real sin conexión
  (tema oscuro y claro) y de «Acerca de» con los creadores, más un `demo.gif`
  de 1280 px con transiciones más suaves. No se simula el estado «Conectado» en
  escritorio.

### Cambiado

- **macOS · Gatekeeper**: README, FAQ y `LEEME.txt` del DMG explican la firma
  ad-hoc y el recorrido exacto **Ajustes del Sistema → Privacidad y seguridad →
  Abrir de todos modos**, con el instalador `curl | bash` como método principal.

### Seguridad

- **Dependencias**: actualiza `zbus` a 5.19.2 y `zvariant` a 5.15.2 en
  `Cargo.lock` para corregir RUSTSEC-2026-0740 y RUSTSEC-2026-0741.

## [1.2.6] - 2026-12-28

### Corregido

- **Aviso de instalación manual**: la fila de texto y botón ocupa todo el alto
  del aviso y el botón «Entendido» queda centrado vertical y horizontalmente
  junto al mensaje.

### Cambiado

- **«Acerca de» · Creadores**: el diálogo pasa a 560 px y las tarjetas a
  250 × 132 px con 14 px de relleno, avatar de 44 px y tipografía mayor para
  nombres y handles. Ambos perfiles conservan el borde verde activo.

## [1.2.5] - 2026-12-28

### Cambiado

- **«Acerca de» · Creadores**: las dos tarjetas llevan ahora el borde verde
  activo, con la fila centrada y las tarjetas a la misma anchura y altura.
  Se elimina la variante de tarjeta atenuada.

## [1.2.4] - 2026-12-28

### Cambiado

- **«Acerca de» · Creadores**: Héctor Manuel (`@storm2801`) y Marcel
  (`@m4rc3lex`) aparecen en tarjetas lado a lado con su avatar de GitHub,
  rol, botón de GitHub, botón de LinkedIn y enlace al perfil. La cabecera
  «Creadores» muestra un icono y el contador de creadores. Los botones de
  LinkedIn quedan visibles pero desactivados hasta configurar sus perfiles.
- **Aviso de instalación manual**: el texto y el botón «Entendido» quedan
  centrados en una sola fila, con ancho adaptable al tamaño de la ventana.
- **Diálogo «Acerca de»**: pasa a 480 px de ancho para alojar las dos
  tarjetas con margen uniforme.

## [1.2.3] - 2026-12-27

### Añadido

- **Instalador gratuito para Windows**: `scripts/install-windows.ps1` descarga
  el ZIP portable x64, verifica el SHA-256, quita la marca de Internet con
  `Unblock-File`, instala en `%LOCALAPPDATA%\Programs\UPR Proxy` y crea el
  acceso directo del menú Inicio.
- **CI**: auditoría de dependencias con `cargo-audit`, Dependabot para Cargo y
  GitHub Actions, y comprobación de arranque GUI en Linux con Xvfb.
- **Coherencia de versión**: `scripts/check-version.sh` revisa `Cargo.toml`,
  `Cargo.lock`, `CHANGELOG.md`, README, FAQ, guías de validación y plantilla de
  issue.

### Cambiado

- **CI**: acciones actualizadas a sus últimas versiones mayores y Rust fijado a
  `1.100.1` en los workflows, igual que en `rust-toolchain.toml`.
- **Dependencias**: `ed25519-dalek` 2 → 3 y `keyring` 3 → 4 para dejar
  `Cargo.lock` sin vulnerabilidades conocidas. `RUSTSEC-2026-0724` (zbus 5,
  transitivo de Slint) queda documentado en `.cargo/audit.toml`.
- **Documentación**: la instalación gratuita de Windows y los avisos de
  SmartScreen quedan explicados en README y FAQ.

## [1.2.2] - 2026-12-26

### Cambiado

- **Capturas conectadas**: `conectado.webp` y `claro-conectado.webp` muestran
  `proxy.upr.edu.cu` y el puerto `8080`, sin usuario de ejemplo.
- **Demostración animada**: `demo.gif` usa las capturas actuales y transiciones
  suaves entre estados y temas.
- **Aviso de proyecto independiente**: redacción más cercana en el README y los
  documentos legales, manteniendo que no hay afiliación, patrocinio ni respaldo
  oficial de la Universidad de Pinar del Río.

## [1.2.1] - 2026-12-25

### Añadido

- **Documentos legales**: `LICENSE.es.md`, `TERMS.md`, `PRIVACY.md`,
  `THIRD_PARTY_NOTICES.md` y `CODE_OF_CONDUCT.md`. README y CONTRIBUTING
  enlazan los documentos y aclaran que el proyecto no está afiliado ni
  respaldado oficialmente por la Universidad de Pinar del Río.

### Cambiado

- **Foco sin anillo tras clic de puntero**: pulsar botones, interruptores o
  filas con el ratón ya no muestra el anillo de foco. Con Tab y teclado el foco
  visible se conserva, y los diálogos solo devuelven el foco al control anterior
  cuando se cierran con Escape o con Espacio/Intro.
- **Bordes más suaves**: se ajustan los colores de campos, botones fantasma,
  recuadros y pistas de interruptor en tema claro y oscuro.
- **Interruptores centrados**: la perilla queda a la misma distancia de los
  bordes superior e inferior de la pista.
- **«Acerca de» más limpio**: se quitan los roles bajo los nombres de los
  creadores y se mantienen nombre, enlace al perfil y accesibilidad.
- **Capturas del README** regeneradas con la interfaz nueva.
- **Licencia**: el titular de copyright de `LICENSE` pasa a ser `storm2801`.

## [1.2.0] - 2026-12-25

### Añadido

- **Diagnóstico sanitizado exportable**: redactor de secretos por patrones y
  credenciales activas; «Exportar diagnóstico» guarda un `.txt` sin usuario,
  contraseña ni tokens. El registro, su copia y el visor usan el mismo texto
  redactado.
- **Preguntas frecuentes**: guía `docs/FAQ.md` enlazada desde el README y desde
  «Acerca de».
- **Recuperación de red**: diario atómico `recovery.json` sin secretos,
  limpieza de capturas huérfanas, restauración real del proxy del sistema y
  bloqueo de instancia única con `app.lock`.
- **Supervisor de conexión**: comprobación cada 20 s con detección de
  suspensión y cambios de WiFi o cable, sondeos asíncronos, reintentos con
  espera creciente y reinicio del proxy local si muere.
- **Accesibilidad**: `accessibility` de Slint (AccessKit en macOS/Windows,
  AT-SPI en Linux), roles y etiquetas accesibles, foco por Tab,
  Espacio/Intro, cierre con Escape y regiones vivas.
- **Reducir movimiento**: preferencia persistente en Ajustes que pausa
  animaciones y cursores parpadeantes.
- **Aviso de instalación manual**: detecta el cambio de versión
  (`last_run_version`), explica que el actualizador ya está activo y se cierra
  con «Entendido» sin reabrir el diálogo de actualización.

### Cambiado

- **Contrastes AA** en la paleta de la interfaz, bordes de error y foco visible.
- **Ajustes más compactos**: seis filas visibles a `1060×780`, con foco y
  `ToggleRow` de altura mínima de 44 px.
- **Diálogos «Acerca de», Registro y Actualización** con foco inicial, Escape y
  devolución del foco al control anterior.
- Guía de actualización desde 1.0.7 y documentación de arquitectura y
  seguridad alineadas con la versión 1.2.0.

## [1.1.1] - 2026-12-24

### Corregido

- **Alertas de conexión instructivas**: los fallos de red, proxy, credenciales,
  portal cautivo, captura transparente, arranque y actualización se muestran
  como una explicación sencilla con pasos numerados.
- Los detalles técnicos (`os error`, códigos HTTP, hosts de prueba y errores
  de archivo) quedan solo en el registro de la sesión y no en la interfaz.
- La tarjeta principal alinea a la izquierda los mensajes de error para leer
  mejor las listas de pasos.

## [1.1.0] - 2026-12-23

### Añadido

- **Actualizador firmado propio**: consulta `manifest.json` y
  `manifest.json.sig` de la última release, verifica la firma Ed25519 con
  `desktop-2026-01` (y prepara la rotación con `desktop-2027-01`), valida el
  esquema del manifiesto y selecciona el artefacto según la instalación.
- **Aviso al usuario**: comprobación al abrir, cada 6 horas y manual desde
  «Acerca de → Actualizaciones». La automática calla ante errores; la manual
  informa del resultado. El campo `mandatory` solo cambia el énfasis del aviso
  y **Más tarde** sigue disponible siempre.
- **Descarga e instalación blindadas**: archivo `.part` con `Range` reanudable,
  reintentos con espera creciente, uso del proxy local `127.0.0.1:8081` si el
  directo falla, verificación de tamaño y SHA-256, bloqueo entre instancias,
  aplicación atómica con rollback y marcador de actualización pendiente.
- **Por plataforma**: macOS reemplaza el `.app` con `codesign` y ayudante de
  rollback; Windows ejecuta el instalador Inno en silencio (los portables
  reciben enlace de descarga); Linux usa `apt-get` con `pkexec` para `.deb` o
  reemplaza el `.tar.gz` de usuario con extracción limitada y segura.
- **Publicación firmada**: `upr-proxy-manifest` genera, firma y verifica el
  manifiesto; el workflow de release requiere `UPDATE_SIGNING_KEY`, publica
  `manifest.json` + `manifest.json.sig` y verifica los archivos descargados de
  la release. Documentación en `docs/ACTUALIZACIONES.md`.

## [1.0.7] - 2026-12-23

### Corregido

- La prueba del proxy contra la UPR intenta varios destinos (`example.com`,
  `github.com` y `www.google.com`) antes de marcarlo como caído, porque el
  proxy puede responder `503` a un destino concreto.
- El auto-login del portal ya no da por buena una respuesta que vuelve a
  mostrar el formulario de inicio de sesión; el error de la prueba del proxy
  se muestra junto al del portal para facilitar el diagnóstico.

## [1.0.6] - 2026-12-23

### Añadido

- `upr-proxy-cli --env [sh|fish|powershell|cmd]` imprime `HTTP_PROXY`,
  `HTTPS_PROXY`, `ALL_PROXY`, `NO_PROXY` y sus variantes en minúsculas para
  usar la terminal a través del proxy local.
- Guía de terminal en el README para `git`, `curl`, `gh`, `brew`, `pacman`,
  `paru`, `sudo` y CI/contenedores.

### Corregido

- **Linux:** la captura transparente con `iptables`/`ip6tables` redirige
  también TCP/80 además de TCP/443, así que HTTP plano entra por el proxy. Se
  comprueban `iptables`, `ip6tables` y `pkexec` antes de instalar reglas y se
  muestra un error claro si falta alguno.
- **Proxy local:** las IPs MTProto de Telegram se traducen ahora al alias del
  data center también en `CONNECT` HTTP y SOCKS5, no solo en la captura
  transparente. Se prueba primero la IP literal y luego el alias.
- **SOCKS5:** los destinos IPv6 se formatean entre corchetes.

## [1.0.5] - 2026-12-22

### Cambiado

- Animaciones de conexión y desconexión más completas: anillos dobles con
  retardo, brillo diagonal al conectar, contracción suave al desconectar y
  aros sincronizados en el orbe.
- Transiciones de color más coordinadas en la tarjeta hero, la píldora de
  estado, los textos y el botón principal.
- Paleta del estado conectado más nítida y con mayor contraste en tema claro
  y oscuro.

## [1.0.4] - 2026-12-22

### Cambiado

- Tarjeta conectada con más contraste: verde salvia en tema claro y
  esmeralda profundo en oscuro, bien diferenciada del estado sin conexión.
- Se mantiene la onda de conexión y se añade una onda de desconexión que se
  contrae hacia el botón.
- Capturas del README actualizadas con el nuevo estado conectado.

## [1.0.3] - 2026-12-22

### Añadido

- Paquetes de Linux para `aarch64`/`arm64` (`.deb` y `.tar.gz`) además de
  `x86_64`/`amd64`. El instalador `scripts/install-linux.sh` detecta la
  arquitectura automáticamente.
- El workflow de release comprueba la versión y las arquitecturas de los
  paquetes de macOS, Linux y Windows antes de publicarlos.

### Corregido

- **Linux:** «Copiar» en el registro ya funciona tanto en Wayland (`wl-copy`)
  como en X11 (`xclip` o `xsel`). Antes solo intentaba `wl-copy` y fallaba en
  sesiones X11.
- **Linux:** el proxy del sistema elige el backend según el escritorio: usa
  `kwriteconfig` en KDE/Plasma aunque `gsettings` esté instalado, y
  `gsettings` en GNOME. El aviso a KDE también prueba `qdbus6` y `qdbus-qt6`.
- **macOS:** `scripts/install-macos.sh` ya no depende de `python3` para
  consultar la última release; funciona en macOS recién instalado sin las
  herramientas de desarrollo.
- **Windows:** «Copiar» usa la API nativa del portapapeles (Unicode, sin
  ventana de consola) y abrir enlaces usa `ShellExecuteW`.
- El `.desktop` del paquete portable entrecomilla la ruta de `Exec` y escapa
  prefijos con caracteres especiales.
- README y listas de validación actualizados a la versión actual y a las
  nuevas plataformas.

## [1.0.2] - 2026-12-21

### Cambiado

- Nuevo logo UPR en la app, iconos de escritorio y bandeja, y documentación.
- Paleta de colores actualizada a los verdes UPR en tema oscuro y claro.
- Banner, diagramas, capturas y `demo.gif` regenerados.

## [1.0.1] - 2026-12-19

### Cambiado

- Icono de bandeja rehecho desde el logo de la app sin fondo: monocromo, con
  insignia circular arriba a la derecha (check al conectar, X al desconectar) y
  marca calada para que se vea la barra de menús. Incluye variantes para barra
  clara y oscura, y respaldo con contorno para fondos desconocidos.

## [1.0.0] - 2026-12-19

Primera versión estable de escritorio. La aplicación queda completa y validada
en macOS, Windows 10/11 (x64/x86) y Linux x86_64.

### Añadido

- Animaciones de la tarjeta hero: halos radiales y contornos elípticos que
  derivan lentamente, con pausa automática cuando la ventana está oculta o
  minimizada.
- Onda de conexión luminosa que nace detrás del botón «Conectar», recorre la
  tarjeta en aproximadamente 1,1 s y se desvanece al completar la transición.
- Orbe de estado con gradientes propios: verde apagado en reposo, verde
  luminoso al conectar y rojo ante error.
- Instalador de Linux con un solo comando (`scripts/install-linux.sh`):
  descarga la última release, verifica SHA-256 e instala en `~/.local`.
- `.github/release.yml` para clasificar las notas de versión y comprobación de
  que la etiqueta `desktop-vX.Y.Z` coincide con la versión del workspace antes
  de publicar.

### Cambiado

- «Acerca de» rediseñado con enfoque minimalista: lista de creadores con
  usuario y rol, enlaces directos a los perfiles de GitHub, badge de Slint más
  compacto y pie con el enlace al repositorio (solo icono) y «Cerrar».
- README renovado con el logo real de la app, instalación simplificada por
  plataforma, guía de tecnologías, capturas actualizadas y documentación de la
  versión 1.0.0.
- `scripts/install-macos.sh` mantiene la instalación sin Gatekeeper y ahora se
  documenta junto al instalador de Linux y el Setup de Windows.
- Documentación de contribución, validación y plantillas de issues actualizada
  para la versión 1.0.0.

### Corregido

- Alineación y centrado de las filas de creadores y del enlace del repositorio
  en el diálogo «Acerca de».
- Contraste y tamaño del badge de Slint en temas claro y oscuro.

## [0.5.4] - 2026-12-18

### Cambiado

- Icono de bandeja rediseñado en macOS, Windows y Linux: muestra solo el logo
  de la app, sin el texto «UPR Proxy» en la barra de menús de macOS. El icono
  indica el estado sin abrir la ventana: gris con insignia «X» al estar
  desconectado y verde con marca de verificación al estar conectado. El tooltip
  también refleja el estado.

## [0.5.3] - 2026-12-18

### Añadido

- Modo claro de la interfaz con un botón luna/sol en la cabecera, a la
  izquierda del indicador de estado. El modo oscuro sigue siendo el
  predeterminado y no cambia. El cambio de tema se anima con una transición
  suave y la preferencia se recuerda entre ejecuciones (`light_mode` en
  `prefs.json`).

## [0.5.2] - 2026-12-18

### Eliminado

- Haz de luz tipo BorderBeam en el borde de la tarjeta hero. Se conservan los
  halos lentos y el resto de animaciones ambientales.

### Cambiado

- README, CONTRIBUTING y documentación de validación renovados con secciones
  profesionales, diagramas animados del flujo de tráfico, galería de capturas
  reales de la interfaz, guía de instalación por plataforma y colaboradores.
- Repositorio preparado para ser público: descripción, temas, plantillas de
  issues y PR, y política de seguridad.
- `scripts/install-macos.sh` simplificado para descargar la última release
  pública sin depender de `gh`.
- Notas de versión y referencias actualizadas a `0.5.2`.

## [0.5.1] - 2026-12-17

### Añadido

- Haz de luz tipo BorderBeam en el borde de la tarjeta hero con degradado
  mint, adaptado a Slint con `Path` y `stroke-dash-offset`. Se sincroniza con
  la deriva de los halos para compartir el mismo ciclo de animación y se
  detiene cuando las animaciones están en pausa.
- Máscara de contraseña propia con asteriscos acordes al tema y cursor
  personalizado, manteniendo la edición, el foco y el botón «Mostrar
  contraseña».
- Las capturas automáticas de depuración (`UPR_PROXY_SCREENSHOT`) ya no leen
  el llavero del sistema.

### Corregido

- Alineación vertical de puntos de estado, iconos, chips, casillas,
  interruptores y botones de acción rápida en cabecera, hero, métricas,
  Conexión y Ajustes.
- Ancho igual para las tres tarjetas de métricas.
- Filas de Ajustes repartidas de forma uniforme, sin sangrado lateral y con
  separadores alineados al contenido.
- Pie y filas de Conexión distribuidos según la altura disponible; campo de
  contraseña y casilla «Mostrar contraseña» alineados con el resto de
  controles.

## [0.5.0] - 2026-12-17

### Cambiado

- Rediseño completo de la interfaz Slint con estética bento oscura: fondo
  Rich Black con cuadrícula tenue y halos radiales, tarjetas con gradiente
  profundo y borde mint, acento Caribbean Green y tarjeta hero que se ilumina
  al conectar. Los estados de reposo, procesando, conectado y error tienen
  orbe y acentos propios.
- Tipografía Outfit embebida (licencia OFL, incluida en el repositorio) en
  pesos Regular, Medium, SemiBold y Bold.
- Overlays de registro y «Acerca de» adaptados al tema oscuro, con la
  atribución de Slint (`AboutSlint`).
- Animaciones ligeras: transición de estado del orbe, pulso al conectar, barra
  de progreso indeterminada y deriva lenta de los halos. Se pausan cuando la
  ventana está oculta o minimizada.
- La fila de acciones rápidas (Probar, Portal, Intranet) se integra en la
  tarjeta de conexión y el registro pasa a la cabecera.

## [0.4.0] - 2026-12-17

### Añadido

- Captura transparente completa en Windows y macOS mediante un túnel TUN
  (`tun` + `netstack-smoltcp`) creado por un ayudante elevado con el mismo
  ejecutable (`--capture-helper` / `--capture-watchdog`). Captura el tráfico
  IPv4 de todas las apps, excluye redes locales, DNS y el proxy de la UPR, y lo
  encadena al proxy de la UPR: TLS por SNI, HTTP plano, Telegram MTProto y UDP
  directo (QUIC en 443 se descarta para forzar TCP).
- Vigilante de limpieza que borra las rutas si el ayudante muere de golpe, e
  IPC por `127.0.0.1` con testigo aleatorio; las credenciales nunca van en la
  línea de comandos ni en disco.
- Interruptor de captura transparente visible y activado por defecto también en
  Windows y macOS, con contadores de tráfico capturado sumados a la interfaz.
- `wintun.dll` (Wintun 0.14.1, con su licencia) incluido en el instalador de
  Windows y en los ZIP portables, con verificación SHA-256 en la release.

### Cambiado

- La captura transparente en macOS comparte la misma arquitectura que Windows;
  el texto de la opción ahora describe el túnel TUN y el aviso de permisos.
- Requiere Rust 1.91 o superior por `netstack-smoltcp`.
- Documentación de arquitectura, uso y validación de Windows actualizada con
  la captura TUN y sus limitaciones (IPv6, TLS sin SNI y TCP no-TLS directo).

## [0.3.0] - 2026-12-17

### Añadido

- Nueva interfaz con Slint: estados con animación, indicador de conexión con
  pulso, tarjetas de cuenta, red, acciones rápidas y sistema, y panel de
  registro superpuesto.
- Diálogo «Acerca de» con la atribución de Slint (`AboutSlint`).
- Captura transparente de TLS en Linux: redirige TCP/443 al proxy local,
  extrae el SNI del `ClientHello` y abre un `CONNECT` al proxy de la UPR sin
  descifrar TLS. Incluye interruptor en Sistema, limpieza de reglas al
  desconectar o cerrar de golpe y recuperación manual documentada.
- La captura transparente de Linux reenvía el tráfico TCP/443 no-TLS a su
  destino original para no romper clientes VPN, y envía las IPs conocidas de
  Telegram (MTProto) por el proxy de la UPR probando primero la IP literal y el
  alias del centro de datos como respaldo.
- Instalador combinado de Windows x64/x86 y ZIP portables para ambas
  arquitecturas (`x86_64-pc-windows-msvc` e `i686-pc-windows-msvc`).

### Cambiado

- La lógica de aplicación se extrajo a `crates/app` (`upr-proxy-app`),
  independiente de la interfaz.
- La bandeja del sistema usa `SystemTrayIcon` de Slint.
- El marco de ventana es nativo en macOS, Linux y Windows.
- El respaldo por IP `10.2.1.80` se usa con cualquier host de la UPR (también
  `upstream-proxy.upr.edu.cu`) y se prueba primero; cada candidato tiene su
  propio tiempo límite.
- `UPR_PROXY_LOG` controla el nivel de registro de la app (como ya indicaba la
  ayuda); `RUST_LOG` sigue funcionando.
- Al copiar el registro se avisa en la interfaz y se anota en el propio
  registro.

### Corregido

- La captura transparente de Linux compila sin avisos en Windows y macOS y
  desactivarla no bloquea la interfaz esperando al vigilante de `pkexec`.
- El reenvío directo no-TLS usa puertos de origen distintos, sin reutilización,
  para evitar `EADDRNOTAVAIL` con conexiones concurrentes.

### Eliminado

- egui/eframe, `tray-icon` e `image` como dependencias del escritorio.
- El directorio temporal `spike/slint/` y su flujo de trabajo de Fase 0,
  retirados tras integrar la interfaz Slint en `apps/desktop`.

## [0.1.8] - 2026-12-17

### Cambiado

- El registro ya no se escribe en archivos: solo vive en memoria durante la
  sesión y se muestra con el botón «Registro». Se eliminó el botón «Abrir
  carpeta» y la ruta del archivo.
- La tarjeta Red ya no muestra el puerto local del proxy: la app usa siempre
  `127.0.0.1:8081` para el proxy local que configura en el sistema.
- El pie de la ventana muestra solo «UPR Proxy Desktop», el sistema operativo
  y la versión, sin créditos personales.

## [0.1.7] - 2026-12-17

### Añadido

- Botón «Registro» en la tarjeta de Conexión: abre un panel con los mensajes de
  la sesión actual, con botones para copiarlos y abrir la carpeta del archivo
  de registro. El registro ya no incluye códigos de color ANSI y conserva las
  últimas líneas en memoria para verlas sin salir de la app.
- El registro detalla el flujo de conexión: solicitud, resultado de la prueba
  del proxy, intento de portal, inicio del proxy local, cambio del proxy del
  sistema, errores y desconexión. Nunca escribe la contraseña.

### Cambiado

- Al conectar con el portal activo en la red de la UPR, la espera inicial es
  más corta (3 s) y el login del portal ya no repite la prueba previa del
  proxy. La verificación tras el login usa comprobaciones de 3 s para no agotar
  el tiempo límite en un solo intento.
- Si el proxy no es alcanzable fuera de la red de la UPR, el mensaje recuerda
  comprobar que el equipo está conectado a la red del campus (10.2.x.x).

## [0.1.6] - 2026-12-16

### Cambiado

- Interfaz de escritorio rediseñada: tema y widgets compartidos (`theme.rs`,
  `widgets.rs`), cabecera adaptable con píldora de estado, tarjetas separadas de
  Cuenta, Red y Sistema, campos con foco visible, interruptores de fila completa
  y copia de la dirección local con un clic.
- La ventana se adapta desde 460 px de ancho: una columna en ventanas estrechas
  y dos columnas centradas a partir de 900 px, con ancho máximo de 1180 px en
  pantallas grandes.
- Iconos vectoriales propios en las tarjetas y en los botones, panel de estado
  con fondo y borde según el tono (verde, ámbar o rojo) y cabecera con degradado
  diagonal, brillo y anillos decorativos.
- `docs/captura.png` actualizada con la nueva interfaz.

## [0.1.5] - 2026-12-16

### Corregido

- Linux: el arranque automático escribe
  `~/.config/autostart/cu.upr.proxy.desktop` en vez de duplicar el sufijo
  (`cu.upr.proxy.desktop.desktop`). Desactivarlo borra también el nombre
  antiguo.

## [0.1.4] - 2026-12-16

### Cambiado

- La app de escritorio verifica el proxy con las credenciales antes de arrancar
  el proxy local o tocar el proxy del sistema, igual que la app móvil. Un `407`
  muestra el error de credenciales y nunca deja la conexión marcada como activa.
- Si la verificación falla por red o portal y «Iniciar sesión en el portal al
  conectar» está activo (ahora activado por defecto), intenta el login cautivo
  antes de conectar.
- El cliente del portal envía `Accept` y `Accept-Language` equivalentes a los
  de la app móvil.

### Añadido

- `scripts/install-macos.sh`: instalador gratuito para macOS sin cuenta Apple
  Developer. Descarga el ZIP de la release (con `gh` o `curl`), verifica
  SHA-256, quita la cuarentena, copia la app a `/Aplicaciones` o
  `~/Aplicaciones`, la registra en Launchpad/Spotlight y la abre.
- Firma Developer ID y notarización/grapado automáticos de app, PKG y DMG en
  `scripts/bundle-macos.sh` y en el workflow de release cuando existen los
  secretos `MACOS_CERTIFICATES_P12`, `MACOS_CERTIFICATES_PASSWORD`,
  `MACOS_NOTARY_APPLE_ID`, `MACOS_NOTARY_TEAM_ID` y `MACOS_NOTARY_PASSWORD`.
  Sin identidades Developer ID mantiene la firma ad-hoc como respaldo.

### Corregido

- Instrucciones para el aviso de Gatekeeper en macOS 15+: se acepta desde
  Ajustes del Sistema → Privacidad y seguridad → Abrir de todos modos, no con
  clic derecho → Abrir.

## [0.1.3] - 2026-12-16

### Añadido

- Instalador `PKG` para macOS que copia `UPR Proxy.app` a `/Aplicaciones` y lo
  registra en Launch Services (Launchpad y Spotlight); el `DMG` ahora contiene
  ese instalador, no una app suelta.
- Instalador `Setup.exe` para Windows con Inno Setup: accesos directos en Inicio
  y escritorio, desinstalador, icono propio e instalación por usuario o para
  todos.
- Paquete `.deb` para Linux con lanzador en el menú de aplicaciones, icono,
  dependencias calculadas con `dpkg-shlibdeps` y directorio de documentación.
- `install.sh` en el `tar.gz` de Linux para instalar en `~/.local` sin permisos
  de administrador.
- Icono de aplicación incrustado en el ejecutable de Windows (`winresource`) y
  usado también como icono de ventana en Windows/Linux.
- La versión aparece en el título de la ventana.
- `LSMultipleInstancesProhibited` para evitar dos instancias de la app en macOS.

### Corregido

- El empaquetado de macOS ya no deja una `.app` suelta en `dist/` ni archivos
  AppleDouble `._*` en el ZIP/PKG.

## [0.1.2] - 2026-12-16

### Cambiado

- Tiempo de espera de 20 s en el saludo del proxy local, 15 min sin tráfico y tope de 256 conexiones simultáneas.
- El proxy apaga los túneles activos al detenerse (apagado ordenado con `JoinSet`).
- Detección de bucle que cubre `0.0.0.0`/`::`, IPv4/IPv6 y localhost.
- `CONNECT` asume puerto 443 cuando no se indica uno.
- Byte-level inyección de `Proxy-Authorization` (respeta `LF`, bytes no UTF-8 y la primera línea).
- Errores del upstream tipados en el cliente: `502` para credenciales malas, `504` timeout, `502` inalcanzable; SOCKS5 responde con el código adecuado.

### Añadido

- Preferencias persistentes (host, puertos, opciones del sistema) en el directorio de configuración del usuario.
- Registro a archivo (`~/Library/Logs/UPR Proxy/…`, `~/.local/state/upr-proxy/…`, `%LOCALAPPDATA%\UPR Proxy\logs`) con rotación a 1 MB.
- Bandeja con hilo de escucha propio: la UI no despierta cada 250 ms solo por revisar clics.
- Arranque oculto (`--hidden`, `UPR_PROXY_HIDDEN=1`): el LaunchAgent y el `.desktop` pasan el flag; la ventana no se abre al iniciar sesión.
- Restaura del proxy del sistema ante pánico y señales (`Ctrl-C`, `SIGTERM`), para que el equipo no se quede sin red si la app muere.
- Windows: aviso `InternetSetOptionW` (`INTERNET_OPTION_SETTINGS_CHANGED` + `REFRESH`) tras cambiar el registro; clave `Run` con argumento oculto y borrado sin parsear mensajes localizados.
- Linux: KDE (`kioslaverc` + D-Bus `kded`) además de GNOME (`gsettings`); ignorar-hosts sin borrar entradas de usuario.
- `windows_subsystem = "windows"` en release: sin consola adicional en Windows.

### Corregido

- Borrado del arranque automático en Windows sin depender del idioma del sistema.
- `Proxy-Connection` y `Proxy-Authorization` del cliente se sustituyen en vez de filtrarse al upstream.
- Bytes que el proxy UPR entrega junto al `200 Connection Established` se reenvían al cliente.
- Estados de tono: «Activo con avisos» cuando el proxy local corre pero el sistema no se pudo configurar.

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
