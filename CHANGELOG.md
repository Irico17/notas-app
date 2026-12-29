# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y versionado [SemVer](https://semver.org/lang/es/).

## [Sin publicar]

### Corregido
- Iniciar con el sistema: Notas reescribía su entrada de arranque cada vez que se abría, y la reponía aunque la hubieras quitado tú, Windows o el antivirus. Ahora solo la crea el interruptor de Ajustes, y al abrir solo se actualiza si Notas cambió de carpeta. Si la entrada ya no está, el interruptor aparece apagado.

## [0.4.0] - 2026-12-28

### Añadido
- Nota de voz (botón «Nota de voz», Ctrl+Shift+R): graba el audio y escribe su transcripción debajo; al terminar, el audio queda como tarjeta encima del texto. El dictado sigue siendo solo texto.
- Tarjeta de audio al estilo Apple Notes para los `![[…wav/mp3/m4a…]]`: botón de reproducir, onda del audio (clic o arrastre para saltar) y tiempo, con los colores del tema.
- Dibujos y diagramas (botón «Dibujo», Ctrl+Shift+D): pizarra con lápiz, rectángulo, elipse, línea, flecha y texto; seleccionar, mover, redimensionar, borrar, deshacer/rehacer, colores, grosor y relleno; rueda para moverse y Ctrl+rueda para zoom. Se guarda como `.svg` en los adjuntos (Obsidian lo muestra como imagen) con la escena dentro, y un clic lo reabre. En Notas los colores siguen al tema claro/oscuro y a cada diseño; fuera de Notas el SVG elige colores claros u oscuros solo.

- Repaso (barra lateral o búsqueda rápida): convierte las líneas `Término::significado` y `Pregunta::Respuesta` de tus notas en tarjetas con repetición espaciada (1, 2, 4, 8… días). Todo con el teclado; no toca las notas, el progreso se guarda en `review.json`.
- Glosario (Ctrl+Shift+G): la palabra bajo el cursor o la selección pasa a «Por aprender» de tu nota Glosario; si no existe, se crea.
- Velocidad de reproducción (1×, 1,25×, 1,5×, 2×) en las tarjetas de audio, y manejo con el teclado (flechas: ±5 s).
- Recuperación de grabaciones: si Notas se cierra de golpe mientras grabas, al volver a abrir el audio aparece en una nota «Nota de voz recuperada».
- `notas --quit` cierra la app abierta guardando todo (lo usa `scripts/install-local.ps1`).
- Ajustes › Voz › «Mantener el modelo en memoria» (desactivado por defecto).

- Documentos (botón «Documento» o arrastrar y soltar): copia el PDF, Word, Excel, CSV, PowerPoint u otro documento a los adjuntos y deja una tarjeta con su nombre y tamaño; se guarda como `![[archivo.pdf]]`, igual que en Obsidian.
- Visor junto a la nota, igual en Windows, macOS y Linux: PDF (búsqueda, zoom, enlaces, contraseña y texto que se puede seleccionar), Word (`.docx`) y hojas de cálculo (Excel, OpenDocument y CSV). Los demás se abren en su programa. Recuerda la página en la que te quedaste.
- «Citar»: añade a la nota el texto elegido con un enlace a su página (`[[archivo.pdf#page=5]]`); esos enlaces abren el documento en esa página, y el visor muestra las notas que lo usan.

- Cambiar de carpeta: la ruta sobre el título es un botón que mueve la nota a otra carpeta de la bóveda, o a una nueva, con «Deshacer». También está en el menú de la nota, en el de la lista y en Ctrl+P. En una nota nueva elige dónde se creará.
- Al mover o renombrar una nota también se corrigen los enlaces Markdown hacia ella y los enlaces relativos a imágenes, documentos y notas que tiene dentro.

### Cambiado
- Ficha oscura: fondo neutro con texto y renglones claros (antes el negro tiraba a morado), en tres tonos a elegir en Ajustes › Apariencia: Carbón, Negro puro y Pizarra.
- Ficha: los renglones ya no cruzan títulos grandes ni tablas, y siguen alineados después de ellos.
- La ventana se ajusta al abrir para no quedar bajo la barra de tareas en pantallas bajas.
- Memoria: el modelo de voz (~700 MB) se carga con el primer dictado y se libera tras 5 minutos sin usarlo; antes estaba siempre cargado. La grabación empieza al instante aunque el modelo se esté cargando. Con la ventana oculta, WebView2 también reduce su memoria.
- Bóvedas grandes: la lista se obtiene en un solo recorrido, solo se releen las notas que cambiaron y las filas se añaden al bajar. Con 2000 notas la ventana ya no se congela.
- Los audios se sirven por partes: las grabaciones de más de 35 minutos (64 MB) ya se pueden escuchar, y la onda no obliga a decodificar el archivo entero.
- Accesibilidad (WCAG 2.2 AA): flechas, Inicio y Fin en la lista, la barra lateral y los menús; Tab no sale de los diálogos y al cerrarlos vuelve el foco; áreas de clic de 24 px o más; el indicador de sincronización es un botón; interruptores apagados y buscador con contraste suficiente; temas de contraste de Windows.
- El cursor deja de parpadear tras ~10 s sin escribir (como en Windows): con la ventana abierta y quieta, el dibujado baja de ~4 % a menos de 1 % de un núcleo.
- La barra inferior ya no se desborda en ventanas medianas.
- Las notas nuevas se guardan solas mientras escribes: ~1 s después de empezar se crea el archivo y desde ahí se autoguarda como cualquier nota. Sin título, el nombre sigue a la primera línea mientras la escribes (sin tocar enlaces de otras notas); si le pones título, se queda con ese.
- El atajo global abre siempre una nota vacía: lo que estabas escribiendo ya está guardado, y un borrador pendiente (otro destino, o uno antiguo) se guarda en su destino antes de abrirla.

### Corregido
- Salir de Notas durante una nota de voz perdía el audio: ahora termina, guarda y luego sale.
- Cambiar de nota mientras se grababa dejaba el audio y el texto en la otra nota.
- Un resultado de la IA pedido en una nota podía aplicarse a otra.
- El atajo global ya no abre una nota vacía encima de un dictado o de un dibujo a medias.
- La vista previa de la lista se salía de su fila en vez de terminar en «…».
- Un aviso podía tapar el botón «Detener» del dictado.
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
