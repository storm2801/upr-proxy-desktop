# Lista de comprobación · Linux

Prueba manual para la versión `1.2.7` (interfaz Slint). Se prueba en Linux
x86_64 y arm64 con escritorio gráfico (X11 y Wayland si es posible), en una
distro Debian/Ubuntu y en otra con el paquete portable.

## Paquetes

- `upr-proxy-desktop_1.2.7_amd64.deb` / `upr-proxy-desktop_1.2.7_arm64.deb`:
  instalador para Debian/Ubuntu, compilado en Ubuntu 22.04 (glibc 2.35).
  Depende de `libdbus-1-3`, `libfontconfig1` y `libgcc-s1`.
- `upr-proxy-desktop-linux-x86_64.tar.gz` /
  `upr-proxy-desktop-linux-aarch64.tar.gz`: portable con `install.sh` para
  instalar en `~/.local` sin permisos de administrador.

## Instalación

- [ ] `sudo apt install ./upr-proxy-desktop_1.2.7_<arquitectura>.deb` termina
      sin errores de dependencias.
- [ ] Aparece el lanzador **UPR Proxy** en el menú de aplicaciones con su icono.
- [ ] En el `tar.gz`, `./install.sh` deja los binarios en `~/.local/bin` y el
      lanzador en `~/.local/share/applications`.
- [ ] `upr-proxy-desktop --version` muestra `UPR Proxy Desktop 1.2.7`.
- [ ] `upr-proxy-cli --help` muestra la ayuda.

## Arranque y ventana

- [ ] La ventana abre con marco nativo y título «UPR Proxy 1.2.7».
- [ ] El pie muestra «UPR Proxy Desktop · Linux · versión 1.2.7», sin nombres
      personales.
- [ ] La interfaz entra en 1060×780 sin recortes; en tamaños menores el
      contenido puede recortarse.
- [ ] Los textos se leen completos, sin recortes ni solapamientos.
- [ ] En Wayland la ventana y la bandeja funcionan sin errores; si la ventana no
      se dibuja, probar `SLINT_BACKEND=winit-software`.

## Estados y animaciones

- [ ] Sin conexión: estado «Sin conexión» y botón «Conectar».
- [ ] Al conectar: estado «Procesando» con botón deshabilitado.
- [ ] Conectado: estado «Conectado», punto verde con pulso y botón
      «Desconectar».
- [ ] Con credenciales incorrectas: estado «Error de conexión», mensaje claro y
      **nunca** aparece «Conectado».
- [ ] Proxy local activo, pero sin poder cambiar el proxy del sistema: estado
      «Activo con avisos».
- [ ] Los interruptores y botones animan el cambio sin saltos.
- [ ] El botón de tema (luna/sol) cambia entre oscuro y claro con una
      transición suave, y el tema elegido se recuerda al reiniciar.
- [ ] Las ondas de fondo y el orbe se animan en reposo y se pausan al
      minimizar o cerrar a la bandeja.
- [ ] Al conectar nace una onda luminosa detrás del botón y la tarjeta hero
      pasa a verde; al desconectar vuelve al estado apagado.

## Funciones

- [ ] «Probar» responde con el resultado del proxy de la UPR.
- [ ] «Portal» inicia sesión en el portal cautivo.
- [ ] «Intranet» abre `http://intranet.upr.edu.cu/` en el navegador.
- [ ] «Guardar credenciales» guarda en Secret Service (GNOME Keyring o KWallet)
      y muestra confirmación.
- [ ] En una terminal con captura activa: `curl -I http://example.com`,
      `curl -I https://github.com` y
      `git ls-remote https://github.com/storm2801/upr-proxy-desktop.git HEAD`
      responden correctamente. En Arch, `sudo pacman -Sy` y `paru` también
      salen por el proxy.
- [ ] `upr-proxy-cli --env` imprime `HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY`,
      `NO_PROXY` y sus variantes en minúsculas; `eval "$(upr-proxy-cli --env)"`
      funciona en bash/zsh y `--env fish` en fish.
- [ ] «Conectar» con «Usar proxy del sistema» activado cambia el proxy de GNOME
      (`gsettings`) o KDE/Plasma (`kwriteconfig6`/`kwriteconfig5`) a
      `127.0.0.1:8081`, aunque `gsettings` esté instalado en KDE.
- [ ] «Desconectar» restaura la configuración de proxy anterior.
- [ ] Cerrar la ventana con «Cerrar a la bandeja» activado deja la app en la
      bandeja del sistema. En GNOME puede requerir la extensión *AppIndicator*.
- [ ] La bandeja muestra solo el logo (sin texto): gris con insignia «X» sin conexión
      y verde con marca de verificación al conectar.
- [ ] El menú de la bandeja permite abrir, conectar/desconectar, iniciar sesión
      en el portal y salir.
- [ ] «Salir» desde la bandeja cierra la app y restaura el proxy del sistema.
- [ ] «Arranque automático» crea `~/.config/autostart/cu.upr.proxy.desktop` y lo
      borra al desactivarlo.
- [ ] Con `--hidden` (o `UPR_PROXY_HIDDEN=1`) arranca oculto en la bandeja con
      el proxy conectado.

## Captura transparente (iptables)

- [ ] En un sistema sin `iptables`, `ip6tables` o `pkexec`, al pulsar «Conectar»
      aparece un error que nombra las dependencias que faltan; no se crean
      cadenas `UPR_PROXY*` ni reglas nuevas.
- [ ] Con «Capturar tráfico de todas las apps» activado, al pulsar «Conectar»
      aparece el diálogo de `pkexec`; cancelarlo muestra un error claro y no
      deja reglas `UPR_PROXY*` ni procesos abiertos.
- [ ] Aceptando `pkexec`, el estado muestra «Captura transparente activada» y
      las apps que ignoran el proxy navegan por el proxy de la UPR.
- [ ] HTTP plano (TCP/80), HTTPS con SNI (TCP/443), Telegram y los comandos de
      terminal de la sección anterior funcionan; las redes locales
      (`10.0.0.0/8`, `192.168.0.0/16`, etc.) siguen accesibles directamente.
- [ ] `iptables -t nat -L UPR_PROXY -n` e `ip6tables -t nat -L UPR_PROXY_V6 -n`
      muestran `REDIRECT --to-ports 18443` para los puertos 443 y 80.
- [ ] «Desconectar» retira las cadenas `UPR_PROXY`, `UPR_PROXY_BLOCK`,
      `UPR_PROXY_V6` y `UPR_PROXY_BLOCK_V6`; el tráfico directo vuelve a la
      normalidad.
- [ ] Matar la app durante la captura no deja reglas `UPR_PROXY*` (el vigilante
      lanzado con `pkexec` las retira).
- [ ] Con credenciales incorrectas no se muestra «Conectado» ni se captura
      tráfico.

Si algo queda colgado en `iptables`, restaura a mano:

```sh
pkexec sh -c 'iptables -t nat -D OUTPUT -j UPR_PROXY 2>/dev/null || true; iptables -t nat -F UPR_PROXY 2>/dev/null || true; iptables -t nat -X UPR_PROXY 2>/dev/null || true; iptables -D OUTPUT -j UPR_PROXY_BLOCK 2>/dev/null || true; iptables -F UPR_PROXY_BLOCK 2>/dev/null || true; iptables -X UPR_PROXY_BLOCK 2>/dev/null || true; ip6tables -t nat -D OUTPUT -j UPR_PROXY_V6 2>/dev/null || true; ip6tables -t nat -F UPR_PROXY_V6 2>/dev/null || true; ip6tables -t nat -X UPR_PROXY_V6 2>/dev/null || true; ip6tables -D OUTPUT -j UPR_PROXY_BLOCK_V6 2>/dev/null || true; ip6tables -F UPR_PROXY_BLOCK_V6 2>/dev/null || true; ip6tables -X UPR_PROXY_BLOCK_V6 2>/dev/null || true'
```

Y si el proxy del sistema queda activo:

```sh
gsettings reset org.gnome.system.proxy mode
```

## Registro y «Acerca de»

- [ ] «Registro» abre el panel superpuesto con los mensajes de la sesión.
- [ ] «Copiar» copia el registro al portapapeles en X11 (`xclip`/`xsel`) y en
      Wayland (`wl-copy`).
- [ ] El registro no se guarda en disco.
- [ ] «Exportar diagnóstico» guarda un `.txt` sin usuario, contraseña ni tokens;
      el reporte incluye versión, sistema y registro sanitizado.
- [ ] «Acerca de» abre el diálogo con versión, tarjetas de creadores con
      avatar de GitHub, rol, botones de GitHub, LinkedIn y enlace al perfil,
      enlace al repositorio, atribución de Slint, botón «Preguntas frecuentes»
      y botón «Cerrar» funcional.
- [ ] El botón de LinkedIn de Héctor abre su perfil; el de Marcel se ve
      atenuado y desactivado mientras no haya perfil configurado. GitHub y el
      enlace externo abren el perfil correspondiente.
- [ ] El aviso de instalación manual queda centrado y su botón «Entendido»
      se ve completo en una sola fila a 1060×780.
- [ ] El diálogo «Acerca de» se ve completo en tema oscuro y claro.
- [ ] No se muestra ni guarda la contraseña en el registro.

## Accesibilidad, red y novedades 1.2.7

- [ ] Con lector de pantalla (Orca) y AT-SPI, los botones e interruptores
      anuncian su etiqueta y estado.
- [ ] Tab recorre los controles con un anillo de foco visible; Espacio/Intro
      activan el control enfocado y Escape cierra «Registro», «Acerca de» y el
      aviso de actualización devolviendo el foco.
- [ ] «Ajustes → Reducir movimiento» pausa las animaciones y los cursores
      parpadeantes; la preferencia se conserva al reiniciar.
- [ ] Ajustes muestra las seis filas completas a 1060×780 incluso con el aviso
      de instalación manual visible.
- [ ] Tras `kill -9` y reabrir, se restauran el proxy del sistema anterior y la
      limpieza de `UPR_PROXY*`; si falla, `recovery.json` se conserva y se
      reintenta al siguiente arranque.
- [ ] Una segunda instancia muestra un aviso y no toca la red ni el diario.
- [ ] Al cambiar de WiFi o cable, o reanudar tras suspensión, la app revalida y
      reintenta; el detalle queda en el registro.
- [ ] Al abrir una versión instalada manualmente aparece el aviso de
      instalación manual; «Entendido» lo descarta sin reabrir el actualizador.
- [ ] «Acerca de → Preguntas frecuentes» abre `docs/FAQ.md` en el navegador.
- [ ] Al pulsar «Buscar actualizaciones» con una versión igual o superior no se
      ofrece actualizar; el resultado se muestra sin errores.

## Presupuesto

- [ ] Tamaño de `upr-proxy-desktop` menor de 12 MB.
- [ ] RAM en reposo menor de 100 MB.
- [ ] Arranque menor de 1 s hasta ver la ventana.
- [ ] CPU en reposo cerca de 0 % (sin tráfico).

## Red real

- [ ] Conectado a la red de la UPR (`10.2.x.x`): el portal inicia sesión y el
      proxy navega.
- [ ] Fuera de la red de la UPR: mensaje de error claro para el usuario.

## Anotar

Para cada equipo, guardar:

- Distro, versión del kernel, escritorio y sesión (X11 o Wayland).
- Tamaño del ejecutable, RAM y CPU en reposo, tiempo de arranque.
- Capturas de: sin conexión, conectado, error, registro, «Acerca de» y
  bandeja.
- Cualquier fallo con el mensaje exacto y los pasos para reproducirlo.

## Renderizado por software

Si la ventana no se dibuja en un equipo con tarjeta gráfica antigua o máquina
virtual, probar con la variable de entorno `SLINT_BACKEND=winit-software`.
