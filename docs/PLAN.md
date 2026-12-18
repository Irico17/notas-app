# Notas — implementation plan

Quick-note app for Windows and macOS, with **local live transcription**, a **Rust core shared** with an Obsidian plugin, and **3 selectable themes** (Habitual, Ficha, Bitácora).

## 1. Stack decision

| Option | Verdict |
|---|---|
| **Dioxus 0.7 (desktop)** | ✅ **Chosen.** The UI is written **in Rust** (RSX components, signals). It renders in the system webview (WebView2 / WKWebView), so CodeMirror 6 is still usable for Markdown. Global shortcut (`use_global_shortcut`), tray (`trayicon`) and window control come built in. One language from end to end. |
| Tauri 2 | Very mature, but the UI ends up in JS/TS calling Rust. The user wants Rust and this would duplicate state. Discarded. |
| egui / iced / Slint / GPUI / Makepad | Native rendering in pure Rust, but **no Markdown editor** with live preview of the quality of CodeMirror/Obsidian; weak IME and accessibility. Discarded for a notes app. |

The only JS piece is the **CodeMirror 6 editor** (`editor/`), the same one Obsidian uses. Rust talks to it through `document::eval`.

**Audio is captured in native Rust** (cpal), not in the webview, so there are no microphone permission problems in WebView2.

## 2. Repository structure

```
notas-app/
├─ Cargo.toml                 workspace
├─ crates/
│  ├─ notas-core/             SHARED CORE (pure Rust, compiles to native and wasm32)
│  │   ├─ model.rs            Destination, Entry, NoteMeta, Settings, Theme
│  │   ├─ compose.rs          builds the text to save (frontmatter, time header, append)
│  │   ├─ paths.rs            note name, daily note path (YYYY-MM-DD formats), sanitize
│  │   ├─ meta.rs             parses .md → title, preview, tags, tasks, attachments
│  │   ├─ search.rs           ranking for search over notes
│  │   ├─ vault.rs            Obsidian vault detection (obsidian.json, daily-notes.json)
│  │   └─ fs.rs  [feature fs] real ops on disk (save, list, read, write, pins)
│  ├─ notas-voice/            LOCAL LIVE TRANSCRIPTION (desktop only)
│  │   ├─ capture.rs          cpal microphone → 16 kHz mono (rubato)
│  │   ├─ vad.rs              Silero VAD (onnx)
│  │   ├─ parakeet.rs         Parakeet TDT 0.6B v3 int8 (encoder + decoder_joint + nemo128 preprocessor)
│  │   ├─ live.rs             live loop: partials every ~350 ms, final on silence
│  │   └─ models.rs           download with progress + SHA-256, in the data folder
│  ├─ notas-ai/               AI: Claude Code (`claude -p`, Pro/Max subscription) or Anthropic API (HTTP)
│  └─ notas-wasm/             wasm-bindgen over notas-core → npm package for the plugin
├─ editor/                    CodeMirror 6 + live preview (JS, esbuild) → apps/desktop/assets/editor.js
├─ apps/
│  ├─ desktop/                Dioxus app (Windows + macOS)
│  │   ├─ src/                ui (components), state, shortcut, tray, single instance
│  │   └─ assets/             themes.css (3 themes × light/dark), editor.js, icons
│  └─ obsidian/              Obsidian plugin (TS + notas-wasm)
├─ docs/                      research, plan, design (mocks)
├─ .github/workflows/         CI + release (Windows, macOS, plugin)
└─ LICENSE-MIT, LICENSE-APACHE, NOTICE.md, README.md (ES) / README.en.md
```

## 3. Live transcription (the key piece)

1. **Capture**: cpal at the device's native rate, converted to mono, resampled to 16 kHz.
2. **VAD**: Silero VAD (512-sample windows). Speech starts above 0.5 and ends after 600 ms of silence. It keeps 250 ms of pre-roll.
3. **Partials**: while you speak, every ~350 ms the **current segment** goes through Parakeet. Parakeet transcribes 10 s of audio in ~0.3 s on CPU, so the latency feels live. Each segment is capped at 20 s; at that point it is closed and a new one starts.
4. **Finals**: when the segment closes, the final text is emitted (with punctuation and capitals, which Parakeet already produces).
5. **UI**: the partial text appears in **ghost** color at the cursor (a CodeMirror decoration). The final is inserted for real. Same experience as Claude Code `/voice`, but **with no internet**.
6. **Models**: downloaded on first use (~670 MB) from Hugging Face (`istupakov/parakeet-tdt-0.6b-v3-onnx`, CC-BY-4.0) plus Silero VAD (MIT, ~2 MB), each with a fixed SHA-256. ONNX Runtime is loaded dynamically (`ort` with `load-dynamic`), and `onnxruntime.dll/.dylib` ships with the installer.
7. Languages: Spanish and English plus 23 European languages, detected automatically.

## 4. Features (parity with Captura v1 + new)

- Global shortcut (default **Ctrl+Alt+N** / **⌘⌥N**, configurable) that shows/hides the window; tray with "Nueva nota", "Mis notas" and "Salir"; single instance; optional start with the system.
- Vault: detects Obsidian vaults; also works with its own folder (`Documents/Notas`) when there is no Obsidian.
- Destinations: **Nota nueva**, **Diario** (respects the vault's `daily-notes.json`), **Bandeja** (`Bandeja.md`), **Añadir a…** (an existing note).
- Notes list (real `.md` files ordered by date), views All / Inbox / Daily / Pinned, search, pins.
- Editing in place with autosave (900 ms); pasted images and audio saved as attachments.
- **Live dictation** (Ctrl+Shift+Space or the 🎙 button) and **voice note** recording (attached `.webm`/`.wav` + transcription).
- AI (optional): improve, fix, summarize, extract tasks, title + tags, translate, ask. Providers: Claude Code (your subscription) or the API with a key saved in the system credential store (keyring).
- **Themes**: Habitual, Ficha, Bitácora; Appearance: system / light / dark. Selectable in Settings and with Ctrl+Shift+T.
- ES/EN interface (auto-detected).

## 5. Obsidian plugin

- Command and ribbon "Nueva nota rápida": modal with the same 4 destinations; `notas-core` (WASM) decides the path and composes the text. IO goes through the Obsidian Vault API.
- Live dictation inside Obsidian: if the Notas app is open, the plugin connects to its local voice server (`127.0.0.1`, token in the user's config folder) and receives partials/finals. Without the app it shows how to install it.
- Settings: inbox file, folder for new notes, time format, theme (inherits Obsidian's).

## 6. Quality and publishing

- `cargo fmt`, `cargo clippy -D warnings`, unit tests for the core (paths, compose, meta, search, daily formats) and the voice pipeline (TDT decoding with fixtures).
- CI on GitHub Actions: Windows, macOS and Linux (core), wasm build and plugin build.
- Release on tag `v*`: Windows installer (NSIS via `cargo-packager`), macOS `.dmg` (arm64 + x64), Obsidian plugin zip (`main.js`, `manifest.json`, `styles.css`).
- License **MIT OR Apache-2.0**; `NOTICE.md` with the third-party licenses (Parakeet CC-BY-4.0, Silero MIT, ONNX Runtime MIT, CodeMirror MIT, Dioxus MIT/Apache).
- Nothing gets published to GitHub without the user's explicit approval.

## 7. Execution order

1. Toolchain (Rust GNU + wasm32), workspace skeleton and API contracts.
2. In parallel: `notas-core` · `notas-voice` · `editor/` + themes · `notas-ai` · license/README/CI.
3. `apps/desktop` (integrates everything) and `notas-wasm` + `apps/obsidian`.
4. End-to-end tests, visual review of the 3 themes, polish, packaging.
