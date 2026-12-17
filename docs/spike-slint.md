# Spike de interfaz con Slint

Resultado de la Fase 0 (rama `spike/slint`, 2026-12-17).

## Decisiones

- Slint `1.19.1` con las features por defecto: backend winit, renderer femtovg,
  renderer software, bandeja del sistema y accesibilidad.
- Marco de ventana nativo en las tres plataformas.
- Atribución de Slint mediante `AboutSlint` en el diálogo «Acerca de».
- TLS de Windows: pendiente de confirmar en Fase 3. `i686` compila con la
  configuración actual; se valorará Schannel si el tamaño o la compilación lo
  justifican.

## Medidas

| Plataforma | Binario release | Arranque | RAM idle | CPU idle |
|---|---|---|---|---|
| macOS universal (spike) | 10 MB | 164 ms (femtovg), 75 ms (software) | 101 MB | 0,1 % |
| Windows x64 (CI, software) | 13,1 MB | 258 ms | — | — |
| Windows x86 (CI) | 11,8 MB | — | — | — |

El spike incluye bandeja, iconos SVG, estados con animación, lista de registro
y temporizadores. El tamaño de Windows se puede recortar quitando la feature
de accesibilidad o el renderer software si hiciera falta.

## Comprobaciones

- macOS: arranca con femtovg y con `SLINT_BACKEND=winit-software`; cierra limpio.
- Windows x64: compila y arranca con `SLINT_BACKEND=winit-software` en CI.
- Windows x86 (`i686-pc-windows-msvc`): compila en CI.
- La prueba visual de la bandeja en Windows queda para el probador externo.

## Archivos

El spike vivía en `spike/slint/`, fuera del workspace, con el flujo de trabajo
temporal `.github/workflows/spike-slint.yml`. Ambos se retiraron de `main` al
publicar la versión `0.3.0`; el código real está en `apps/desktop` y
`crates/app`. El contenido del spike queda en el historial y en la rama
`spike/slint`.
