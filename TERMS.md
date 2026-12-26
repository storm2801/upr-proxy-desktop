# Términos de uso

Última actualización: 25 de diciembre de 2026.

Estos términos se aplican a **UPR Proxy Desktop** (la «app»), su interfaz de
línea de comandos (`upr-proxy-cli`) y este repositorio. Al usar, compilar o
distribuir el proyecto aceptas estos términos y la licencia del proyecto.

## 1. Licencia

El código fuente y los binarios propios de UPR Proxy Desktop se publican bajo
la licencia [MIT](LICENSE) (traducción de referencia en
[LICENSE.es.md](LICENSE.es.md)) © 2026 storm2801. La licencia MIT permite usar,
copiar, modificar, fusionar, publicar, distribuir, sublicenciar y/o vender
copias del Software, siempre que se conserve el aviso de copyright y el aviso
de permiso.

Los componentes de terceros incluidos o enlazados mantienen sus propias
licencias. Consulta [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## 2. Proyecto independiente y no oficial

UPR Proxy Desktop es un proyecto independiente mantenido por la comunidad. **No
está afiliado, patrocinado, aprobado ni respaldado oficialmente por la
Universidad de Pinar del Río (UPR) ni por sus dependencias.** El nombre «UPR» y
las referencias a la red del campus se usan solo para describir el servicio al
que la app se conecta. Las marcas, nombres y logotipos de terceros pertenecen a
sus respectivos titulares.

La app no es un producto oficial de la UPR ni sustituye los canales oficiales
de soporte de la universidad.

## 3. Uso aceptable

Al usar la app te comprometes a:

- Usar solo credenciales propias y válidas de la red del campus.
- Cumplir las leyes aplicables, las políticas de uso de la red de la UPR y las
  condiciones del servicio de tu institución.
- No usar la app para eludir controles de acceso, autenticación, facturación o
  restricciones de la red a las que no tengas derecho.
- No interferir con el funcionamiento del proxy de la UPR, del portal cautivo
  ni de otros usuarios.
- Revisar el contenido de cualquier diagnóstico antes de compartirlo.

La app solo encadena conexiones al proxy configurado. **No es una VPN de
anonimato, no cifra el tráfico de extremo a extremo y no evita las
restricciones de la red de la UPR.** La captura transparente solo redirige el
tráfico al proxy de la UPR.

## 4. Sin garantía

El Software se proporciona «tal cual», sin garantía de ningún tipo, expresa o
implícita. En particular, no se garantiza que:

- el proxy de la UPR, el portal cautivo o la red del campus estén disponibles
  o funcionen de una forma determinada;
- la app sea compatible con todo equipo, sistema operativo, configuración de
  red o proveedor de VPN;
- las actualizaciones automáticas estén siempre disponibles o se instalen sin
  intervención;
- la app esté libre de errores o de interrupciones.

La app puede solicitar permisos de administrador para configurar el proxy del
sistema, reglas `iptables` o un túnel TUN. Es tu responsabilidad revisar esos
cambios en tu equipo antes de conectar.

## 5. Limitación de responsabilidad

En la medida máxima permitida por la ley, los autores y contribuidores no serán
responsables de daños directos, indirectos, incidentales, especiales,
consecuentes ni punitorios, ni de la pérdida de datos, beneficio o acceso a la
red, derivados del uso o de la imposibilidad de usar el Software. Esto incluye
fallos del proxy de la UPR, del portal cautivo, de la red del campus o de
servicios de terceros.

Nada en estos términos excluye responsabilidades que no puedan excluirse según
la ley aplicable.

## 6. Actualizaciones y servicios de terceros

La app consulta **GitHub Releases** para comprobar actualizaciones y descarga
los artefactos desde allí. Al hacerlo, tu equipo se comunica con servidores de
GitHub, que aplican sus propias políticas. La app también se comunica con el
proxy y el portal de la UPR cuando el usuario lo indica o configura la conexión.

La app no aloja servidores propios de actualización, analítica ni telemetría.

## 7. Datos personales

El tratamiento de datos se describe en [PRIVACY.md](PRIVACY.md). La app guarda
las credenciales en el llavero del sistema y el resto de la configuración en el
directorio de usuario. El diagnóstico solo se exporta cuando el usuario lo
solicita y no se envía automáticamente.

## 8. Cambios en los términos

Estos términos pueden actualizarse cuando cambien la app o sus prácticas. La
versión vigente se publica en este archivo con su fecha de actualización. El
uso continuado tras un cambio implica la aceptación de los términos
actualizados en la medida permitida por la ley.

## 9. Contacto y seguridad

Para dudas sobre estos términos, abre un issue en el
[repositorio](https://github.com/storm2801/upr-proxy-desktop/issues) o contacta
con [@storm2801](https://github.com/storm2801). Para vulnerabilidades, usa el
aviso privado de seguridad descrito en [SECURITY.md](SECURITY.md); no publiques
secretos ni datos personales en issues públicos.
