# Notas

Notas rápidas para Windows y macOS: un atajo global, una ventana ligera y tu nota guardada como un archivo Markdown. Funciona con tu bóveda de Obsidian o con una carpeta propia, y puede dictar en vivo **sin conexión**.

[English](README.en.md) · [Contribuir](CONTRIBUTING.md) · [Registro de cambios](CHANGELOG.md)

<!-- Capturas: ver la lista al final de esta sección -->
![Ventana principal](docs/screenshots/main.png)

## Características

- Atajo global y bandeja del sistema; instancia única; inicio con el sistema opcional.
- Integración con Obsidian: detecta tus bóvedas (y la configuración de notas diarias) o usa su propia carpeta (`Documents/Notas`).
- Cuatro destinos: **Nota nueva**, **Diario**, **Bandeja** (`Bandeja.md`) y **Añadir a…** (una nota existente).
- Lista de notas (archivos `.md` reales), vistas Todas / Bandeja / Diario / Fijadas, búsqueda y fijado.
- Editor Markdown (CodeMirror 6) con vista previa en vivo y autoguardado; imágenes y audio pegados se guardan como adjuntos.
- **Documentos junto a tus notas**: adjunta PDF, Word, Excel y otros, léelos al lado de la nota y cita su texto con un enlace a la página.
- **Dictado local en vivo**: Parakeet TDT 0.6B v3 (int8) con ONNX Runtime y Silero VAD. El texto parcial aparece mientras hablas y se confirma al callar. Funciona sin internet, 25 idiomas europeos con detección automática.
- IA opcional: mejorar, corregir, resumir, extraer tareas, título y etiquetas, traducir, preguntar. Proveedores: CLI de Claude Code (tu suscripción) o API de Anthropic (clave en el llavero del sistema).
- **Sincronización con GitHub** ("nube de conocimiento"): conecta una bóveda o una carpeta a un repositorio (crea uno nuevo, privado por defecto, o usa uno existente) y Notas hace commit, pull y push cada 5/15/30/60 min, al abrir o cuando quieras. Si una nota cambió en dos equipos se guardan las dos versiones; nunca se pierde nada. Usa el `git` del sistema y [GitHub CLI](https://cli.github.com) (o un token). Ver [docs/sync.md](docs/sync.md).
- **Clonar desde GitHub**: en otra computadora (o recién instalada), trae tu repositorio de notas en un paso, como carpeta de notas o como bóveda de Obsidian ya registrada, y queda sincronizándose.
- Tres temas (**Habitual**, **Ficha**, **Bitácora**) en claro y oscuro; interfaz en español e inglés.
- Plugin de Obsidian que comparte el núcleo en Rust compilado a WebAssembly.

### Capturas pendientes

Guardar en `docs/screenshots/` (PNG, 1600 px de ancho aprox.):

| Archivo | Contenido |
|---|---|
| `main.png` | Ventana principal con lista de notas y editor |
| `destinations.png` | Selector de los 4 destinos |
| `dictation.png` | Dictado en vivo con texto parcial en gris |
| `themes.png` | Los 3 temas, claro y oscuro (collage) |
| `ai.png` | Menú de acciones de IA |
| `settings.png` | Ajustes (bóveda, atajo, proveedor de IA) |
| `obsidian.png` | Modal del plugin en Obsidian |

## Instalación

Descarga desde la página de [Releases](https://github.com/Irico17/notas-app/releases):

- **Windows**: instalador `.exe` (instalación por usuario, sin administrador).
- **macOS**: `.dmg` para Apple Silicon (arm64). Los Mac Intel no están soportados en v0.1 (no hay ONNX Runtime 1.31 oficial para x64). Si la versión no está firmada, abre con clic derecho > Abrir la primera vez.
- **Plugin de Obsidian**: hasta que esté en el directorio de plugins de la comunidad, instálalo con [BRAT](https://github.com/TfTHacker/obsidian42-brat) (`Irico17/notas-app`) o a mano: copia `main.js`, `manifest.json` y `styles.css` del release a `<bóveda>/.obsidian/plugins/notas-quick/` y actívalo.

Verifica las descargas con `SHA256SUMS.txt`.

## Uso

| Atajo | Acción |
|---|---|
| `Ctrl+Alt+N` / `⌘⌥N` | Mostrar u ocultar Notas (configurable) |
| `Ctrl+Shift+Space` | Iniciar o detener el dictado |
| `Ctrl+Shift+R` | Empezar o detener una nota de voz (audio y transcripción) |
| `Ctrl+Shift+D` | Insertar un dibujo o diagrama |
| `Ctrl+Shift+G` | Añadir la palabra al glosario, para repasarla después |
| `Ctrl+O` | Búsqueda rápida de notas y comandos |
| `Ctrl+N` | Nota nueva |
| `Ctrl+J` | Acciones de IA |
| `Ctrl+Shift+T` | Cambiar de tema |
| `Alt+1` ... `Alt+4` | Elegir destino (Nota nueva, Diario, Bandeja, Añadir a…) |

En macOS, `Ctrl` de los atajos internos corresponde a `⌘`.

**Dictado**: la primera vez, Notas descarga los modelos (~670 MB: Parakeet más Silero VAD) a su carpeta de datos, con verificación SHA-256. Después funciona sin conexión.

**Sincronizar con GitHub**: haz clic derecho en una bóveda de la barra lateral (o en una nota → «Sincronizar su carpeta…») y elige crear un repositorio nuevo o conectar uno existente. El icono de nube junto a la bóveda indica el estado; en Ajustes › Sincronización ves todas las carpetas y tu cuenta. En otra computadora usa «Clonar desde GitHub…» en la barra lateral. Requiere Git; para crear repositorios, GitHub CLI con `gh auth login` o un token fine-grained.

**IA**: desactivada por defecto. Actívala en Ajustes y elige Claude Code (requiere la CLI `claude` instalada e iniciada) o una clave de la API de Anthropic.

## Privacidad

Tus notas y tu audio no salen de tu equipo. La única excepción es la IA, si la activas: el texto que envías a una acción se manda a Anthropic (por la CLI de Claude Code o por la API con tu clave). Si conectas una carpeta a GitHub, solo esa carpeta se sube a ese repositorio (privado por defecto). No hay telemetría. Notas consulta a GitHub si hay una versión nueva (una sola petición `GET` a la API de releases, como máximo cada 24 horas, sin enviar datos tuyos; se desactiva en Ajustes › Acerca de › Buscar actualizaciones). Si hay una nueva, avisa con una tarjeta y un elemento en la bandeja; en Windows puede descargarla y verificar su SHA-256 antes de ejecutarla. Los modelos de voz se descargan una vez desde Hugging Face y el reconocimiento es 100 % local. Ver [NOTICE.md](NOTICE.md) y [SECURITY.md](SECURITY.md).

## Compilar desde el código fuente

Requisitos: [rustup](https://rustup.rs) (el archivo `rust-toolchain.toml` instala `stable`, `rustfmt`, `clippy` y el target `wasm32-unknown-unknown`), [Node.js](https://nodejs.org) 22 o superior y, en Linux, las bibliotecas de WebKitGTK (`libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev libasound2-dev`).

```sh
git clone https://github.com/Irico17/notas-app.git
cd notas-app
npm --prefix editor ci && npm --prefix editor run build   # genera apps/desktop/assets/editor.js
cargo run -p notas
```

Para el dictado en desarrollo, ONNX Runtime se carga dinámicamente: coloca `onnxruntime.dll` / `libonnxruntime.dylib` junto al binario (la versión debe coincidir con la que espera `ort`, ver `crates/notas-voice`).

Plugin de Obsidian: compila primero `crates/notas-wasm` (`cargo build -p notas-wasm --target wasm32-unknown-unknown --release` y `wasm-bindgen`), luego `npm --prefix apps/obsidian ci && npm --prefix apps/obsidian run build`. Los pasos exactos están en `.github/workflows/ci.yml`.

Los iconos de `apps/desktop/assets/icons/` (`32x32.png`, `128x128.png`, `icon.ico`, `icon.icns`) los genera el paso de la aplicación de escritorio; `apps/desktop/Packager.toml` los usa para empaquetar con [cargo-packager](https://github.com/crabnebula-dev/cargo-packager).

## Arquitectura

```
notas-app/
├─ crates/
│  ├─ notas-core/    núcleo compartido (Rust puro; nativo y wasm32): modelo, rutas, composición, búsqueda, bóvedas
│  ├─ notas-voice/   dictado local: cpal -> VAD (Silero) -> Parakeet TDT (ONNX Runtime)
│  ├─ notas-ai/      Claude Code CLI o API de Anthropic
│  ├─ notas-sync/    sincronización con GitHub usando el `git` (y `gh`) del sistema
│  └─ notas-wasm/    wasm-bindgen sobre notas-core (para el plugin)
├─ editor/           CodeMirror 6 -> apps/desktop/assets/editor.js
├─ apps/
│  ├─ desktop/       app Dioxus 0.7 (webview del sistema), binario `notas`
│  └─ obsidian/      plugin TypeScript + notas-wasm
└─ docs/             plan, contratos, investigación
```

Más detalle en [docs/PLAN.md](docs/PLAN.md) y [docs/CONTRACTS.md](docs/CONTRACTS.md).

## Hoja de ruta

- Primera versión pública (Windows y macOS).
- Publicación del plugin en el directorio de la comunidad de Obsidian.
- Dictado desde el plugin usando la app abierta (servidor local en `127.0.0.1`).
- Segunda pasada opcional con Whisper para puntuación.
- Soporte para Linux.

## Licencia

Doble licencia, a tu elección: [MIT](LICENSE-MIT) o [Apache-2.0](LICENSE-APACHE). Copyright (c) 2026 Cristhofer Alegre. Componentes de terceros y atribuciones (incluido CC-BY-4.0 para Parakeet) en [NOTICE.md](NOTICE.md).

Salvo que indiques lo contrario, toda contribución que envíes se licencia bajo los mismos términos, sin condiciones adicionales.
