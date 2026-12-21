# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y versionado [SemVer](https://semver.org/lang/es/).

## [Sin publicar]

### Añadido
- Nota de voz (botón «Nota de voz», Ctrl+Shift+R): graba el audio y escribe su transcripción debajo; al terminar, el audio queda como tarjeta encima del texto. El dictado sigue siendo solo texto.
- Tarjeta de audio al estilo Apple Notes para los `![[…wav/mp3/m4a…]]`: botón de reproducir, onda del audio (clic o arrastre para saltar) y tiempo, con los colores del tema.
- Dibujos y diagramas (botón «Dibujo», Ctrl+Shift+D): pizarra con lápiz, rectángulo, elipse, línea, flecha y texto; seleccionar, mover, redimensionar, borrar, deshacer/rehacer, colores, grosor y relleno; rueda para moverse y Ctrl+rueda para zoom. Se guarda como `.svg` en los adjuntos (Obsidian lo muestra como imagen) con la escena dentro, y un clic lo reabre. En Notas los colores siguen al tema claro/oscuro y a cada diseño; fuera de Notas el SVG elige colores claros u oscuros solo.

### Cambiado
- Las notas nuevas se guardan solas mientras escribes: ~1 s después de empezar se crea el archivo y desde ahí se autoguarda como cualquier nota. Sin título, el nombre sigue a la primera línea mientras la escribes (sin tocar enlaces de otras notas); si le pones título, se queda con ese.
- El atajo global abre siempre una nota vacía: lo que estabas escribiendo ya está guardado, y un borrador pendiente (otro destino, o uno antiguo) se guarda en su destino antes de abrirla.

### Corregido
- Cierre inesperado («AlreadyBorrowed») cuando llegaba texto al editor —sobre todo con el dictado en vivo— mientras el autoguardado escribía la nota.
- Si el atajo global no se puede registrar, queda anotado en `notas.log` (antes solo salía un aviso en la ventana oculta).

## [0.3.0] - 2026-12-18

### Añadido
- Búsqueda rápida (Ctrl+O / Ctrl+P): salta a cualquier nota con búsqueda difusa (sin importar tildes ni mayúsculas); `>` lista los comandos, `#` busca dentro del texto y Shift+Enter crea una nota con el nombre escrito.
- Plantillas: «Nueva nota desde plantilla» (Ctrl+Shift+N) e «Insertar plantilla», con las variables de Obsidian (`{{title}}`, `{{date}}`, `{{time}}`, `{{date:YYYY-MM-DD}}`, `{{date+7d}}`), carpeta de plantillas configurable y plantilla por carpeta.
- Imágenes: pegar o arrastrar imágenes las guarda en la carpeta de adjuntos (la de Obsidian si está configurada, si no `Adjuntos`) y se muestran dentro del editor.
- Historial de versiones de una nota (menú de la nota): lista de versiones de git con las diferencias y restauración deshacible con Ctrl+Z; nunca reescribe el historial.
- «Clonar desde GitHub» (barra lateral, tarjeta de bienvenida del primer arranque, lista vacía y Ajustes › Sincronización): trae un repositorio de notas que ya tienes (URL, `usuario/repo` o la lista de tus repositorios), elige ubicación y nombre de carpeta, úsalo como carpeta de notas o como bóveda de Obsidian (la añade a `obsidian.json` y opcionalmente la abre en Obsidian), con sincronización automática y progreso cancelable. `notas-sync::clone_repo` deshace la carpeta si el clon falla.
- Hoja de sincronización: «Abrir en Obsidian» / «Registrar en Obsidian» para carpetas conectadas.
- Aviso de actualizaciones: Notas consulta `releases/latest` de GitHub (una petición, ~30 s después de abrir y como máximo cada 24 h; se desactiva en Ajustes › Acerca de) y, si hay una versión nueva, muestra una tarjeta («Ver novedades», «Descargar e instalar», «Omitir esta versión») y un elemento «Hay una actualización» en la bandeja. En Windows descarga el instalador, verifica su SHA-256 con `SHA256SUMS.txt` de la misma versión y lo ejecuta; en macOS/Linux abre la página de la versión. Botón «Buscar ahora» y hora de la última búsqueda. Sin telemetría.
- Las carpetas sincronizadas que no son bóvedas de Obsidian aparecen en la barra lateral.
- Variables para pruebas y uso portátil: `NOTAS_OBSIDIAN_CONFIG` (ruta de `obsidian.json`), `NOTAS_NOTES_DIR` (carpeta propia), `NOTAS_OBSIDIAN_INSTALLED=0|1`.

### Cambiado
- Con `NOTAS_CONFIG_DIR` definido, el perfil de WebView2 se guarda en `<NOTAS_CONFIG_DIR>/webview` (una instancia de prueba ya no comparte perfil con la instalada).

### Corregido
- Editor: al abrir o recargar una nota con finales de línea CRLF ya no aparece «Selection points outside of document».

## [0.2.0] - 2026-12-18

### Añadido
- Sincronización con GitHub ("nube de conocimiento"): crate `notas-sync` (usa el `git` y `gh` del sistema), crear repositorio nuevo (privado por defecto) o conectar uno existente desde el clic derecho de una bóveda o una nota, sincronización automática (5/15/30/60 min, al abrir, al volver a la ventana) y manual (también desde la bandeja), estado en la barra lateral, pestaña Ajustes › Sincronización con token de GitHub opcional en el llavero del sistema, «Ver en GitHub» en el menú de la nota. Los conflictos conservan las dos versiones (`nombre (conflicto fecha).md`). Ver `docs/sync.md`.

## [0.1.0] - 2026-12-18

### Añadido
- Editor: tablas Markdown renderizadas al estilo Obsidian e «Insertar tabla» (Ctrl+Alt+T).
- Estructura inicial: `notas-core`, `notas-voice`, `notas-ai`, `notas-wasm`, app de escritorio (Dioxus), editor CodeMirror 6 y plugin de Obsidian.
- Documentación, licencias (MIT OR Apache-2.0), CI y flujo de publicación.
