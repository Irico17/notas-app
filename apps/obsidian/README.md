# Notas — captura rápida (plugin de Obsidian)

Captura una idea en un segundo sin salir de Obsidian. Usa el mismo núcleo en Rust que la app [Notas](../../README.md), compilado a WebAssembly (incluido dentro de `main.js`).

- **Nueva nota rápida** (icono de la barra lateral y comando): título, texto, etiquetas y destino: *Nota nueva*, *Diario* (respeta tu configuración de notas diarias), *Bandeja* o *Añadir a…* (una nota existente). `Ctrl/Cmd+Intro` guarda, `Esc` cierra.
- Comandos **Añadir a la bandeja**, **Añadir al diario** y **Capturar selección en la bandeja**.
- **Dictado en vivo** (solo escritorio): con la app Notas abierta, el botón del micrófono se conecta a su servidor de voz local (`127.0.0.1`) y escribe lo que dices, sin internet. Sin la app, el plugin te lo indica con un enlace de descarga.
- Ajustes: idioma (auto/es/en), destino predeterminado, abrir al guardar, archivo de bandeja, carpeta de notas nuevas y botón de dictado.

## Instalación

Copia `main.js`, `manifest.json` y `styles.css` de la [última versión](https://github.com/Irico17/notas-app/releases) a `<bóveda>/.obsidian/plugins/notas-quick/` y actívalo (o usa BRAT).

## Compilar

```sh
cargo build -p notas-wasm --target wasm32-unknown-unknown --release
wasm-bindgen --target web --out-dir crates/notas-wasm/pkg target/wasm32-unknown-unknown/release/notas_wasm.wasm
cd apps/obsidian && npm ci && npm run build && npm run smoke
```

`wasm-bindgen-cli` debe tener exactamente la versión de `wasm-bindgen` de `Cargo.lock`.

---

# Notas — quick capture (Obsidian plugin)

Capture an idea in a second without leaving Obsidian. It shares the Rust core of the [Notas](../../README.en.md) app, compiled to WebAssembly and inlined in `main.js`.

- **New quick note** (ribbon icon and command): title, body, tags and destination: *New note*, *Daily* (honours your daily-notes settings), *Inbox* or *Append to…* (an existing note). `Ctrl/Cmd+Enter` saves, `Esc` closes.
- Commands **Add to inbox**, **Add to daily note** and **Capture selection to inbox**.
- **Live dictation** (desktop only): with the Notas app running, the microphone button connects to its local voice server (`127.0.0.1`) and types what you say, offline. Without the app the plugin tells you and links to the download.
- Settings: language (auto/es/en), default destination, open after saving, inbox file, folder for new notes and the dictation button.

## Install

Copy `main.js`, `manifest.json` and `styles.css` from the [latest release](https://github.com/Irico17/notas-app/releases) into `<vault>/.obsidian/plugins/notas-quick/` and enable it (or use BRAT).

## Build

See the commands above. Dictation bridge: the app writes `<config dir>/notas/bridge.json` (`{"port", "token"}`); the plugin connects to `ws://127.0.0.1:<port>/?token=<token>`.

## License

MIT OR Apache-2.0 — see [LICENSE-MIT](../../LICENSE-MIT) and [LICENSE-APACHE](../../LICENSE-APACHE).
