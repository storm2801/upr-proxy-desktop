# Política de seguridad

## Versiones admitidas

Solo la última release estable de escritorio recibe correcciones de seguridad.
Consulta las versiones publicadas en
[Releases](https://github.com/storm2801/upr-proxy-desktop/releases).

## Cómo reportar una vulnerabilidad

No publiques vulnerabilidades, credenciales, tokens ni datos personales en un
issue público.

Usa el **aviso privado de seguridad de GitHub** del repositorio
(**Security → Report a vulnerability**) o contacta con el mantenedor
[@storm2801](https://github.com/storm2801) con:

- versión de UPR Proxy Desktop y sistema operativo;
- descripción del impacto y pasos de reproducción;
- evidencia mínima, con credenciales y datos sensibles tachados.

Se intentará confirmar el reporte y coordinar una corrección antes de publicar
detalles.

## Alcance

Entran en alcance, entre otros:

- fuga de credenciales del portal fuera del llavero del sistema;
- falsos estados «Conectado» con credenciales rechazadas;
- elevación de privilegios en el ayudante TUN o en las reglas `iptables`;
- persistencia del proxy del sistema o de rutas TUN tras cerrar o fallar la app;
- ejecución de código o escritura arbitraria desde el registro o la interfaz.

La app Android y su APK se reportan en el repositorio
[`storm2801/upr-proxy`](https://github.com/storm2801/upr-proxy).
