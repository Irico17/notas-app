# Avisos de terceros / Third-party notices

Notas is licensed under MIT OR Apache-2.0 (see `LICENSE-MIT`, `LICENSE-APACHE`).
Copyright (c) 2026 Cristhofer Alegre.

Notas incorporates or downloads the components below. Each remains under its own license.
The full dependency list with licenses can be generated with `cargo about` or
`cargo license` (Rust) and `npx license-checker` (editor, Obsidian plugin).

## Privacidad / Privacy

Your notes and audio never leave your machine. The only exception is the optional AI
feature, which you must enable yourself: text is then sent to Anthropic, either through the
Claude Code CLI you have installed or through the Anthropic API with your own key (stored in
the OS keychain). Voice models are downloaded once from Hugging Face; no audio or note
content is ever uploaded. Notas has no telemetry.

## Componentes / Components

| Component | License | Notes |
|---|---|---|
| [Dioxus](https://dioxuslabs.com) 0.7 | MIT OR Apache-2.0 | UI framework (desktop, system webview) |
| [CodeMirror 6](https://codemirror.net) | MIT | Markdown editor, bundled into `editor.js` |
| [PDF.js](https://mozilla.github.io/pdf.js/) | Apache-2.0 (Mozilla) | PDF viewer; ships its character maps (Adobe, BSD-3-Clause), Foxit (BSD-3-Clause) and Liberation (OFL-1.1) fonts, and the OpenJPEG (BSD-2-Clause), JBIG2 (PDFium, BSD-3-Clause) and qcms (MIT) decoders, with their license files in `apps/desktop/assets/docview` |
| [docx-preview](https://github.com/VolodymyrBaydalka/docxjs) | Apache-2.0 | Word viewer (uses [JSZip](https://stuk.github.io/jszip/), MIT) |
| [calamine](https://github.com/tafia/calamine) | MIT | Reads spreadsheets (Excel, OpenDocument) |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime) | MIT (Microsoft) | Shipped as a shared library (`onnxruntime.dll` / `libonnxruntime.dylib`) in the installers |
| [ort](https://github.com/pykeio/ort) | MIT OR Apache-2.0 | Rust bindings to ONNX Runtime |
| [cpal](https://github.com/RustAudio/cpal) | Apache-2.0 | Cross-platform audio capture |
| [Silero VAD](https://github.com/snakers4/silero-vad) | MIT | Voice activity detection model, downloaded on first use |
| [NVIDIA Parakeet TDT 0.6B v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) | CC-BY-4.0 | Speech recognition model, downloaded on first use (see below) |
| [Obsidian API](https://github.com/obsidianmd/obsidian-api) | MIT | Types for the Obsidian plugin |

Other Rust and npm dependencies are under permissive licenses (MIT, Apache-2.0, BSD, ISC,
MPL-2.0, Unicode); see each crate or package.

## Parakeet TDT 0.6B v3 (attribution, CC-BY-4.0)

Notas downloads, at the user's request and at runtime, the ONNX conversion of the
**NVIDIA Parakeet TDT 0.6B v3** model (`parakeet-tdt-0.6b-v3`) published by istupakov at
<https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx>. The original model is
(c) NVIDIA Corporation, released under the Creative Commons Attribution 4.0 International
license (CC-BY-4.0): <https://creativecommons.org/licenses/by/4.0/>.
Original model: <https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3>.

Changes: the model is used in an int8-quantized ONNX format converted by istupakov, and is
run locally with ONNX Runtime. NVIDIA does not endorse Notas. The model is not part of the
Notas source code or installers; it is stored in the user's data folder.

## Silero VAD (MIT)

Copyright (c) 2020-present Silero Team. Used under the MIT license:
<https://github.com/snakers4/silero-vad/blob/master/LICENSE>.

## ONNX Runtime (MIT)

Copyright (c) Microsoft Corporation. Used under the MIT license:
<https://github.com/microsoft/onnxruntime/blob/main/LICENSE>.
