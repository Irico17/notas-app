# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y versionado [SemVer](https://semver.org/lang/es/).

## [Sin publicar]

## [0.2.0] - 2026-12-18

### Añadido
- Sincronización con GitHub ("nube de conocimiento"): crate `notas-sync` (usa el `git` y `gh` del sistema), crear repositorio nuevo (privado por defecto) o conectar uno existente desde el clic derecho de una bóveda o una nota, sincronización automática (5/15/30/60 min, al abrir, al volver a la ventana) y manual (también desde la bandeja), estado en la barra lateral, pestaña Ajustes › Sincronización con token de GitHub opcional en el llavero del sistema, «Ver en GitHub» en el menú de la nota. Los conflictos conservan las dos versiones (`nombre (conflicto fecha).md`). Ver `docs/sync.md`.

## [0.1.0] - 2026-12-18

### Añadido
- Editor: tablas Markdown renderizadas al estilo Obsidian e «Insertar tabla» (Ctrl+Alt+T).
- Estructura inicial: `notas-core`, `notas-voice`, `notas-ai`, `notas-wasm`, app de escritorio (Dioxus), editor CodeMirror 6 y plugin de Obsidian.
- Documentación, licencias (MIT OR Apache-2.0), CI y flujo de publicación.
