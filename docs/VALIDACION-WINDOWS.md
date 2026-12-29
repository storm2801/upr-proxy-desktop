# Lista de comprobación · Windows

Prueba manual para la versión `1.2.7` (interfaz Slint). Se prueba en
Windows 10 y Windows 11, en 64 bits (`x64`) y 32 bits (`x86`).

## Paquetes

- `UPR-Proxy-*-windows-setup.exe`: instalador combinado; instala x64 en
  Windows de 64 bits y x86 en Windows de 32 bits.
- `upr-proxy-desktop-windows-x86_64.zip`: versión portable x64.
- `upr-proxy-desktop-windows-i686.zip`: versión portable x86.

## Instalador gratuito de Windows

- [ ] `powershell -ExecutionPolicy Bypass -File scripts\install-windows.ps1`
      descarga la última release, verifica SHA-256 e instala en
      `%LOCALAPPDATA%\Programs\UPR Proxy` sin pedir administrador.
- [ ] El acceso directo **UPR Proxy** aparece en el menú Inicio y abre la app.
- [ ] `-Local`, `-NoOpen`, `-Help`, `UPR_PROXY_TAG` y `UPR_PROXY_INSTALL_DIR`
      funcionan como se documenta.
- [ ] Un `SHA256SUMS.txt` con hash distinto aborta antes de copiar archivos.
- [ ] Los archivos instalados no tienen `Zone.Identifier` y SmartScreen no
      bloquea el primer arranque.
- [ ] Funciona en PowerShell 5.1 (Windows 10/11) y PowerShell 7.

## Arranque y ventana

- [ ] La ventana abre con marco nativo y título «UPR Proxy 1.2.7».
- [ ] El pie muestra «UPR Proxy Desktop · Windows · versión 1.2.7», sin
      nombres personales.
- [ ] La interfaz entra en 1060×780 sin recortes; en tamaños menores el
      contenido puede recortarse.
- [ ] Los textos se leen completos, sin recortes ni solapamientos.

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
- [ ] «Guardar credenciales» guarda en el Administrador de credenciales de
      Windows y muestra confirmación.
- [ ] «Conectar» con «Usar proxy del sistema» activado cambia la configuración
      de proxy de Windows a `127.0.0.1:8081`.
- [ ] «Desconectar» restaura la configuración de proxy del sistema anterior.
- [ ] Cerrar la ventana con «Cerrar a la bandeja» activado deja la app en la
      bandeja del sistema.
- [ ] La bandeja muestra solo el logo (sin texto): gris con insignia «X» sin conexión
      y verde con marca de verificación al conectar.
- [ ] El menú de la bandeja permite abrir, conectar/desconectar, iniciar sesión
      en el portal y salir.
- [ ] «Salir» desde la bandeja cierra la app y restaura el proxy del sistema.
- [ ] «Arranque automático» activa y desactiva el inicio con Windows.
- [ ] Con `--hidden` (o `UPR_PROXY_HIDDEN=1`) arranca oculto en la bandeja con
      el proxy conectado.

## Captura transparente (TUN)

- [ ] El instalador y el ZIP portable incluyen `wintun.dll` junto a
      `upr-proxy-desktop.exe`.
- [ ] Con «Capturar tráfico de todas las apps» activado, al pulsar «Conectar»
      Windows muestra el aviso de UAC; cancelarlo muestra un error claro y no
      deja rutas ni procesos abiertos.
- [ ] Aceptando UAC, el estado muestra «Captura transparente activada» y el
      navegador y apps que ignoran el proxy (por ejemplo Telegram) navegan por
      el proxy de la UPR.
- [ ] HTTP plano, HTTPS con SNI y Telegram funcionan; las redes locales
      (`10.0.0.0/8`, `192.168.0.0/16`, etc.) siguen accesibles directamente.
- [ ] En PowerShell y cmd con captura activa: `curl.exe -I https://github.com`,
      `git ls-remote https://github.com/storm2801/upr-proxy-desktop.git HEAD` y
      `gh api zen` salen por el proxy; `upr-proxy-cli --env powershell` y
      `--env cmd` imprimen las variables con la sintaxis correcta.
- [ ] «Desconectar» cierra el ayudante y quita las rutas `10.10.10.1`; el
      tráfico directo vuelve a la normalidad.
- [ ] Matar el proceso `upr-proxy-desktop.exe` elevado desde el Administrador
      de tareas no deja rutas `0.0.0.0/1` ni `128.0.0.0/1` (el vigilante las
      borra) ni procesos huérfanos.
- [ ] Con credenciales incorrectas no se muestra «Conectado» ni se captura
      tráfico.
- [ ] Probar en x64 y x86; anotar cualquier antivirus/firewall que bloquee la
      carga de `wintun.dll` o `route.exe`.

## Registro y «Acerca de»

- [ ] «Registro» abre el panel superpuesto con los mensajes de la sesión.
- [ ] «Copiar» copia el registro al portapapeles (con tildes y eñes correctas).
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

## Accesibilidad y novedades 1.2.7

- [ ] Con lector de pantalla (Narrator o NVDA), los botones e interruptores
      anuncian su etiqueta y estado.
- [ ] Tab recorre los controles con un anillo de foco visible; Espacio/Intro
      activan el control enfocado y Escape cierra «Registro», «Acerca de» y el
      aviso de actualización devolviendo el foco.
- [ ] «Ajustes → Reducir movimiento» pausa las animaciones y los cursores
      parpadeantes; la preferencia se conserva al reiniciar.
- [ ] Ajustes muestra las seis filas completas a 1060×780 incluso con el aviso
      de instalación manual visible.
- [ ] Tras cerrar la app de golpe (Administrador de tareas) y reabrirla, se
      restaura el proxy del sistema anterior y se limpian capturas huérfanas.
- [ ] Una segunda instancia muestra un aviso y no toca la red ni el diario.
- [ ] Al cambiar de WiFi o cable, o reanudar tras suspensión, la app revalida y
      reintenta; el detalle queda en el registro.
- [ ] Al abrir una versión instalada manualmente aparece el aviso de
      instalación manual; «Entendido» lo descarta sin reabrir el actualizador.
- [ ] «Acerca de → Preguntas frecuentes» abre `docs/FAQ.md` en el navegador.
- [ ] Al pulsar «Buscar actualizaciones» con una versión igual o superior no se
      ofrece actualizar; el resultado se muestra sin errores.

## Presupuesto

- [ ] RAM en reposo menor de 100 MB (Administrador de tareas).
- [ ] Arranque menor de 1 s hasta ver la ventana.
- [ ] CPU en reposo cerca de 0 % (sin tráfico).

## Red real

- [ ] Conectado a la red de la UPR (`10.2.x.x`): el portal inicia sesión y el
      proxy navega.
- [ ] Fuera de la red de la UPR: mensaje de error claro para el usuario.

## Anotar

Para cada equipo, guardar:

- Windows y arquitectura.
- Tamaño del ejecutable, RAM y CPU en reposo, tiempo de arranque.
- Capturas de: sin conexión, conectado, error, registro, «Acerca de» y
  bandeja.
- Cualquier fallo con el mensaje exacto y los pasos para reproducirlo.

## Renderizado por software

Si la ventana no se dibuja en un equipo con tarjeta gráfica antigua o máquina
virtual, probar con la variable de entorno `SLINT_BACKEND=winit-software`.
