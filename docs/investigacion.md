# Research: voice, stack and architecture (2026-12-17)

## 1. How live dictation works in Claude Code and ChatGPT
- **Claude Code `/voice`**: push to talk (hold Space). The text appears dimmed *while you speak* and firms up when you finish. According to several guides, **the audio is streamed over WebSocket to Anthropic's servers**; it is not local. It needs a claude.ai sign-in, and Anthropic does not publish the model or offer it as a public API.
- **ChatGPT "Live Dictation"** (November 2026): it also shows the text while you speak, on every plan. OpenAI does not say whether it runs on the device; it is presumably in the cloud.
- Conclusion: the *live* experience comes from **streaming plus partial results**, not from it being local. We can reproduce it locally.

## 2. Live transcription, local and in Rust
| Engine | Live (streaming) | Spanish | Notes |
|---|---|---|---|
| **Parakeet TDT 0.6B v3** (sherpa-onnx / `transcribe-rs`) | Yes, with partial results via VAD + window | Yes (25 European languages) | Very fast on CPU. CC-BY-4.0. Recommended main engine |
| Whisper (whisper.cpp / `whisper-rs`) | Not native; it needs a sliding window | Yes, the best for accents and technical terms | Slower. Good for a final pass |
| Moonshine | Yes | Base model in Spanish only | Lightweight |
| Kyutai STT | Yes | No (EN/FR) | Discarded |

Proposal: **Parakeet v3 for live partial text + an optional Whisper pass at the end** to polish punctuation. Silero VAD to cut silences. Optional cloud engine (OpenAI/Groq) for slow PCs.
Reference: **Handy** (cjpais/Handy) is a Tauri + Rust app that uses `transcribe-rs` with Parakeet/Whisper.

## 3. Architecture: Rust core shared between the app and the plugin
```
notas/
├─ crates/
│  ├─ notas-core/     # Rust: vault (read/write .md, daily, inbox, append), history, search, Markdown→blocks
│  ├─ notas-voice/    # Rust: microphone (cpal), VAD, Parakeet/Whisper (desktop only)
│  └─ notas-wasm/     # wasm-bindgen over notas-core → for the Obsidian plugin
├─ ui/                  # TypeScript + CodeMirror 6 (the same UI for the app and the plugin)
├─ apps/desktop/        # Tauri 2: global shortcut, tray, window, permissions (Windows + macOS)
└─ apps/obsidian/       # Obsidian plugin: ui/ + notas-wasm, using Obsidian's Vault API
```
- **Desktop app (Tauri 2)**: about 10 MB, instant startup, global shortcut and tray included, Windows/macOS/Linux. It works with an Obsidian vault **or with its own folder** (without Obsidian).
- **Obsidian plugin**: same `ui/` (Obsidian already uses CodeMirror 6) and the same core compiled to **WebAssembly** (reference: obsidian-typst-mate, which uses wasm-pack + esbuild). Limit: it only works with Obsidian open, has no reliable global shortcut, and local voice is heavy inside the plugin (it would use the desktop app if it is running).
- What Rust **does** speed up: startup, memory, size, voice (native, GPU on Mac). What it does **not** speed up: the editor (it is the system's own web view either way).

## Sources
- Claude Code voice: https://unmarkdown.com/blog/claude-code-voice-mode-guide · https://verbative.de/blog/claude-code-cli-voice-mode-in-vs-code/ · https://aquavoice.com/blog/voice-dictation-claude-code
- ChatGPT Live Dictation: https://digitaltrends.com/computing/chatgpt-now-supports-live-dictation-openai-removes-the-10-minute-recording-limit
- STT models: https://www.onresonant.com/resources/local-stt-models-2026 · https://github.com/cjpais/transcribe-rs · https://github.com/danieltvela/seneschal-voicebot/issues/6
- Handy: https://github.com/cjpais/Handy
- Rust/WASM in Obsidian: https://deepwiki.com/azyarashi/obsidian-typst-mate/10.2-build-system-and-tools · https://www.npmjs.com/package/esbuild-plugin-wasm-pack
