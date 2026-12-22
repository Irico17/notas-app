# Notas

Quick notes for Windows and macOS: a global shortcut, a light window, and your note saved as a Markdown file. It works with your Obsidian vault or its own folder, and can dictate live **offline**.

[Español](README.md) · [Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md)

<!-- Screenshots: see the list at the end of this section -->
![Main window](docs/screenshots/main.png)

## Features

- Global shortcut and system tray; single instance; optional start with the system.
- Obsidian integration: detects your vaults (and daily-notes settings) or uses its own folder (`Documents/Notas`).
- Four destinations: **Nota nueva** (new note), **Diario** (daily note), **Bandeja** (inbox, `Bandeja.md`) and **Añadir a…** (append to an existing note).
- Note list (real `.md` files), All / Inbox / Daily / Pinned views, search and pins.
- PDF, Word and Excel documents attached to notes and read beside them, with quotes that link back to their page.
- Markdown editor (CodeMirror 6) with live preview and autosave; pasted images and audio are saved as attachments.
- **Live local dictation**: Parakeet TDT 0.6B v3 (int8) with ONNX Runtime and Silero VAD. Partial text appears while you speak and firms up when you pause. Works offline, 25 European languages with automatic detection.
- Optional AI: improve, fix, summarize, extract tasks, title and tags, translate, ask. Providers: Claude Code CLI (your subscription) or Anthropic API (key in the OS keychain).
- **GitHub sync** ("knowledge cloud"): connect a vault or a folder to a repository (create a new one, private by default, or use an existing one) and Notas commits, pulls and pushes every 5/15/30/60 min, on start or on demand. If a note changed on two computers both versions are kept; nothing is ever lost. Uses the system `git` and [GitHub CLI](https://cli.github.com) (or a token). See [docs/sync.md](docs/sync.md).
- **Clone from GitHub**: on another computer (or a fresh install), bring your notes repository in one step, as a notes folder or as an Obsidian vault already registered, and it keeps syncing.
- Three themes (**Habitual**, **Ficha**, **Bitácora**) in light and dark; Spanish and English UI.
- Obsidian plugin sharing the Rust core compiled to WebAssembly.

### Screenshots to capture

Save in `docs/screenshots/` (PNG, about 1600 px wide):

| File | Content |
|---|---|
| `main.png` | Main window with note list and editor |
| `destinations.png` | The 4-destination picker |
| `dictation.png` | Live dictation with grey partial text |
| `themes.png` | The 3 themes, light and dark (collage) |
| `ai.png` | AI actions menu |
| `settings.png` | Settings (vault, shortcut, AI provider) |
| `obsidian.png` | Plugin modal inside Obsidian |

## Install

Download from the [Releases](https://github.com/Irico17/notas-app/releases) page:

- **Windows**: `.exe` installer (per-user, no administrator needed).
- **macOS**: `.dmg` for Apple Silicon (arm64). Intel Macs are not supported in v0.1 (no official ONNX Runtime 1.31 build for x64). If the build is unsigned, right-click > Open the first time.
- **Obsidian plugin**: until it is in the community plugin directory, install with [BRAT](https://github.com/TfTHacker/obsidian42-brat) (`Irico17/notas-app`) or manually: copy `main.js`, `manifest.json` and `styles.css` from the release into `<vault>/.obsidian/plugins/notas-quick/` and enable it.

Verify downloads with `SHA256SUMS.txt`.

## Usage

| Shortcut | Action |
|---|---|
| `Ctrl+Alt+N` / `⌘⌥N` | Show or hide Notas (configurable) |
| `Ctrl+Shift+Space` | Start or stop dictation |
| `Ctrl+N` | New note |
| `Ctrl+J` | AI actions |
| `Ctrl+Shift+T` | Switch theme |
| `Alt+1` ... `Alt+4` | Pick destination (Nota nueva, Diario, Bandeja, Añadir a…) |

On macOS, `Ctrl` in in-app shortcuts maps to `⌘`.

**Dictation**: on first use Notas downloads the models (~670 MB: Parakeet plus Silero VAD) into its data folder, with SHA-256 verification. After that it works offline.

**AI**: off by default. Enable it in Settings and choose Claude Code (needs the `claude` CLI installed and signed in) or an Anthropic API key.

**Sync with GitHub**: right-click a vault in the sidebar (or a note → "Sync its folder…") and create a new repository or connect an existing one. The cloud icon next to the vault shows the state; Settings › Sync lists every synced folder and your account. On another computer use "Clone from GitHub…" in the sidebar. Needs Git; creating repositories needs GitHub CLI with `gh auth login` or a fine-grained token.

## Privacy

Your notes and audio never leave your machine. The only exception is AI, if you enable it: the text you send to an action goes to Anthropic (through the Claude Code CLI or the API with your key). If you connect a folder to GitHub, only that folder is pushed to that repository (private by default). There is no telemetry. Notas asks GitHub whether a newer version exists (a single `GET` to the releases API, at most every 24 hours, sending nothing about you; turn it off in Settings › About › Check for updates). If there is one, it shows a card and a tray item; on Windows it can download the installer and verify its SHA-256 before running it. Voice models are downloaded once from Hugging Face and recognition is 100% local. See [NOTICE.md](NOTICE.md) and [SECURITY.md](SECURITY.md).

## Build from source

Requirements: [rustup](https://rustup.rs) (`rust-toolchain.toml` installs `stable`, `rustfmt`, `clippy` and the `wasm32-unknown-unknown` target), [Node.js](https://nodejs.org) 22 or later and, on Linux, the WebKitGTK libraries (`libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev libasound2-dev`).

```sh
git clone https://github.com/Irico17/notas-app.git
cd notas-app
npm --prefix editor ci && npm --prefix editor run build   # produces apps/desktop/assets/editor.js
cargo run -p notas
```

For dictation during development, ONNX Runtime is loaded dynamically: put `onnxruntime.dll` / `libonnxruntime.dylib` next to the binary (the version must match what `ort` expects, see `crates/notas-voice`).

Obsidian plugin: first build `crates/notas-wasm` (`cargo build -p notas-wasm --target wasm32-unknown-unknown --release` then `wasm-bindgen`), then `npm --prefix apps/obsidian ci && npm --prefix apps/obsidian run build`. Exact steps are in `.github/workflows/ci.yml`.

The icons in `apps/desktop/assets/icons/` (`32x32.png`, `128x128.png`, `icon.ico`, `icon.icns`) are produced by the desktop step; `apps/desktop/Packager.toml` uses them to package with [cargo-packager](https://github.com/crabnebula-dev/cargo-packager).

## Architecture

```
notas-app/
├─ crates/
│  ├─ notas-core/    shared core (pure Rust; native and wasm32): model, paths, compose, search, vaults
│  ├─ notas-voice/   local dictation: cpal -> VAD (Silero) -> Parakeet TDT (ONNX Runtime)
│  ├─ notas-ai/      Claude Code CLI or Anthropic API
│  ├─ notas-sync/    GitHub sync through the system `git` (and `gh`)
│  └─ notas-wasm/    wasm-bindgen over notas-core (for the plugin)
├─ editor/           CodeMirror 6 -> apps/desktop/assets/editor.js
├─ apps/
│  ├─ desktop/       Dioxus 0.7 app (system webview), binary `notas`
│  └─ obsidian/      TypeScript plugin + notas-wasm
└─ docs/             plan, contracts, research
```

More detail in [docs/PLAN.md](docs/PLAN.md) and [docs/CONTRACTS.md](docs/CONTRACTS.md).

## Roadmap

- First public release (Windows and macOS).
- Obsidian community plugin directory listing.
- Dictation from the plugin through the running app (local server on `127.0.0.1`).
- Optional Whisper second pass for punctuation.
- Linux support.

## License

Dual licensed, at your option: [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE). Copyright (c) 2026 Cristhofer Alegre. Third-party components and attributions (including CC-BY-4.0 for Parakeet) are in [NOTICE.md](NOTICE.md).

Unless you state otherwise, any contribution you submit is licensed under the same terms, without additional conditions.
