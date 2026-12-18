# Contribuir a Notas / Contributing

Gracias por interesarte. Puedes escribir issues y PRs en español o inglés.
Thanks for your interest. Issues and PRs may be written in Spanish or English.

Este proyecto sigue el [Código de conducta](CODE_OF_CONDUCT.md). Las vulnerabilidades se reportan según [SECURITY.md](SECURITY.md).

## Entorno / Setup

1. Instala [rustup](https://rustup.rs) y Node.js 22+. `rust-toolchain.toml` añade `rustfmt`, `clippy` y `wasm32-unknown-unknown`.
2. `npm --prefix editor ci && npm --prefix editor run build`
3. `cargo run -p notas`

Linux (solo para compilar/CI): `libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev libasound2-dev`.

## Antes de abrir un PR / Before opening a PR

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build -p notas-core --target wasm32-unknown-unknown   # si tocas el núcleo / if you touch core
```

- `notas-core` debe seguir compilando a `wasm32`: nada de IO fuera de la feature `fs`.
- Cambios visibles al usuario: añade una línea a `CHANGELOG.md`.
- Textos de interfaz: siempre en ES y EN.
- No añadas telemetría ni llamadas de red que no inicie el usuario.
- PRs pequeños y enfocados; describe el motivo, no solo el cambio.

## Licencia de las contribuciones

El proyecto es `MIT OR Apache-2.0`. Al enviar una contribución aceptas que se licencie bajo ambas licencias, sin términos adicionales.

## Publicación (mantenedores) / Releasing (maintainers)

1. Actualiza `version` en `Cargo.toml` (workspace), `apps/desktop/Packager.toml`, `apps/obsidian/manifest.json` y `CHANGELOG.md`.
2. Crea y empuja la etiqueta: `git tag v0.1.0 && git push origin v0.1.0`.
3. `release.yml` compila Windows (NSIS), macOS arm64 y x64 (DMG), el plugin de Obsidian y crea un **borrador** de Release con `SHA256SUMS.txt`. Revísalo y publícalo a mano.
4. `ORT_VERSION` (inicio de `release.yml`) debe coincidir con la versión de ONNX Runtime que espera `ort` en `crates/notas-voice`.

### Firma de macOS (opcional)

Sin secretos, el DMG sale sin firmar. Para firmar y notarizar, define en Settings > Secrets > Actions:

| Secreto | Contenido |
|---|---|
| `APPLE_CERTIFICATE` | Certificado "Developer ID Application" (.p12) en base64 |
| `APPLE_CERTIFICATE_PASSWORD` | Contraseña del .p12 |
| `APPLE_ID` | ID de Apple del desarrollador |
| `APPLE_PASSWORD` | Contraseña específica de app |
| `APPLE_TEAM_ID` | Team ID |

Los nombres de variables que consume cargo-packager pueden cambiar; consulta su documentación y ajusta el paso `Package` de `release.yml`.
