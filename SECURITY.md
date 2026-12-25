# Política de seguridad

## Versiones admitidas

Solo la última release estable de escritorio recibe correcciones de seguridad.
La rama `main` también debe pasar CI antes de fusionar cambios. Consulta las
versiones publicadas en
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
- ejecución de código o escritura arbitraria desde el registro o la interfaz;
- fuga de usuario, contraseña, tokens o secretos en el registro, el
  portapapeles o un diagnóstico exportado.

## Registro y diagnósticos

- Las credenciales se guardan solo en el llavero del sistema mediante
  `keyring`; nunca se escriben en `prefs.json` ni en el diario de recuperación.
- El registro de la sesión vive en memoria y no se escribe en disco. Las
  líneas que se muestran, copian o exportan pasan por un redactor que oculta
  claves sensibles (`password`, `token`, `Authorization`, cookies, parámetros
  de URL, `usuario:contraseña@host`) y los valores exactos del usuario y la
  contraseña activos.
- «Exportar diagnóstico» guarda un `.txt` local en Descargas o Documentos con
  el estado de la app y el registro ya sanitizado. El reporte no incluye
  usuario, contraseña, tokens, credenciales del portal ni rutas personales.
  Aun así, puede mostrar el servidor configurado y destinos de red: revísalo
  antes de compartirlo.
- La auditoría de llamadas de registro está cubierta por pruebas del redactor
  en `crates/core/src/redact.rs` y no debe registrar credenciales en claro.

La app Android y su APK se reportan en el repositorio
[`storm2801/upr-proxy`](https://github.com/storm2801/upr-proxy).
