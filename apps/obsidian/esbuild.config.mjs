// Bundles src/main.ts into main.js (what Obsidian loads). The WebAssembly module of
// notas-core is INLINED (the `.wasm` is embedded as bytes), so the plugin is just
// main.js + manifest.json + styles.css and never looks for a separate file.
//
// Prerequisite: crates/notas-wasm/pkg must exist (see README: cargo build + wasm-bindgen).
import esbuild from "esbuild";
import { builtinModules } from "node:module";
import { existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const production = process.argv[2] === "production";
const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = path.resolve(here, "../../crates/notas-wasm/pkg");
for (const f of ["notas_wasm.js", "notas_wasm_bg.wasm"]) {
  if (!existsSync(path.join(pkg, f))) {
    console.error(
      `Missing ${path.join(pkg, f)}.\nBuild the wasm first:\n` +
        "  cargo build -p notas-wasm --target wasm32-unknown-unknown --release\n" +
        "  wasm-bindgen --target web --out-dir crates/notas-wasm/pkg target/wasm32-unknown-unknown/release/notas_wasm.wasm",
    );
    process.exit(1);
  }
}

const context = await esbuild.context({
  entryPoints: [path.join(here, "src/main.ts")],
  bundle: true,
  external: [
    "obsidian",
    "electron",
    "@codemirror/autocomplete",
    "@codemirror/collab",
    "@codemirror/commands",
    "@codemirror/language",
    "@codemirror/lint",
    "@codemirror/search",
    "@codemirror/state",
    "@codemirror/view",
    "@lezer/common",
    "@lezer/highlight",
    "@lezer/lr",
    ...builtinModules,
    ...builtinModules.map((m) => `node:${m}`),
  ],
  format: "cjs",
  platform: "node",
  target: "es2018",
  logLevel: "info",
  sourcemap: production ? false : "inline",
  minify: production,
  treeShaking: true,
  outfile: path.join(here, "main.js"),
  loader: { ".wasm": "binary" },
  // The wasm-bindgen glue only uses import.meta.url as a fallback when no module is passed.
  define: { "import.meta.url": '"file:///notas-wasm/"' },
});

if (production) {
  await context.rebuild();
  await context.dispose();
} else {
  await context.watch();
}
