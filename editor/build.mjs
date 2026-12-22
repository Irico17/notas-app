// Builds what the desktop app embeds: the editor (`assets/editor.js`) and the document viewer
// (`assets/docview/`, loaded only when a document is opened).
import { build } from "esbuild";
import { cp, mkdir, rm, readdir } from "node:fs/promises";

const ASSETS = "../apps/desktop/assets";
const OUT = `${ASSETS}/docview`;
const PDFJS = "node_modules/pdfjs-dist";
const common = { bundle: true, minify: true, target: "es2020", legalComments: "none" };

await build({ ...common, entryPoints: ["src/index.js"], format: "iife", outfile: `${ASSETS}/editor.js` });

await rm(OUT, { recursive: true, force: true });
await mkdir(OUT, { recursive: true });
await build({
  ...common, format: "esm", outdir: OUT, target: "es2022", logOverride: { "empty-import-meta": "silent" },
  entryPoints: {
    docview: "src/docview/index.js", pdf: "src/docview/pdf.js", word: "src/docview/word.js",
    "pdf.worker": `${PDFJS}/legacy/build/pdf.worker.mjs`,
  },
});
await cp("src/docview/docview.css", `${OUT}/docview.css`);
// Character maps, fonts for PDFs that do not carry theirs, and image decoders.
await cp(`${PDFJS}/cmaps`, `${OUT}/cmaps`, { recursive: true });
await cp(`${PDFJS}/standard_fonts`, `${OUT}/standard_fonts`, { recursive: true });
await mkdir(`${OUT}/wasm`);
for (const f of await readdir(`${PDFJS}/wasm`)) {
  // quickjs runs scripts found inside a PDF: the viewer never does, so it is left out.
  if (/^(openjpeg|jbig2|qcms_bg)\.wasm$|^LICENSE_(?!.*QUICKJS)/.test(f)) await cp(`${PDFJS}/wasm/${f}`, `${OUT}/wasm/${f}`);
}
