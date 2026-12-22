// Notas editor: CodeMirror 6 + Markdown live preview. Exposes window.NotasEditor.
import { EditorState, EditorSelection, Compartment, StateField, StateEffect } from "@codemirror/state";
import { EditorView, keymap, drawSelection, Decoration, WidgetType, placeholder as cmPlaceholder } from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { syntaxHighlighting, StreamLanguage, indentOnInput, bracketMatching } from "@codemirror/language";
import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { autocompletion, closeBrackets, closeBracketsKeymap, completionKeymap } from "@codemirror/autocomplete";
import { searchKeymap, highlightSelectionMatches } from "@codemirror/search";
import { python } from "@codemirror/lang-python";
import { javascript } from "@codemirror/lang-javascript";
import { sql } from "@codemirror/lang-sql";
import { json } from "@codemirror/lang-json";
import { html } from "@codemirror/lang-html";
import { cpp } from "@codemirror/lang-cpp";
import { rust } from "@codemirror/lang-rust";
import { css } from "@codemirror/lang-css";
import { shell } from "@codemirror/legacy-modes/mode/shell";
import { powerShell } from "@codemirror/legacy-modes/mode/powershell";
import { livePreview, tablePreview, insertTable, setMediaResolver, setPreviewLang, setDrawingHandler, drawingSaved, setDocHandler, setDocInfo, isDocument } from "./livepreview.js";
import { openBoard, sceneOf } from "./draw.js";
import { theme, highlight } from "./theme.js";

const PLACEHOLDERS = {
  es: "Escribe tu nota…  usa # títulos, - listas, - [ ] tareas, ``` código, [[enlaces]]",
  en: "Write your note…  use # headings, - lists, - [ ] tasks, ``` code, [[links]]",
};

// ---- media (images / audio) ------------------------------------------------
const media = new Map(); // name -> url registered by addMedia / paste
const API = {};          // public object (window.NotasEditor)
API.resolveMedia = null; // host hook: (name) => url | Promise<url>
setMediaResolver((name) => {
  name = name.split("|")[0].trim();
  if (media.has(name)) return media.get(name);
  return typeof API.resolveMedia === "function" ? API.resolveMedia(name) : null;
});

setDocInfo(async (name) => {
  if (typeof API.resolveDocInfo !== "function") return null;
  const r = await fetch(API.resolveDocInfo(name), { cache: "no-store" });
  return r.ok ? r.json() : null;
});

// ---- smart spacing for dictation ------------------------------------------
const LIST_PREFIX = /^\s*(?:#{1,6}\s+|>\s*|[-*+]\s+(?:\[[ xX]\]\s+)?|\d+[.)]\s+)*/;
export function smartText(before, after, text) {
  text = String(text ?? "").replace(/\s+/g, " ").trim();
  if (!text) return "";
  const lineBefore = before.slice(before.lastIndexOf("\n") + 1);
  const prev = before.slice(-1);
  let cap = false;
  if (!before || prev === "\n" || lineBefore.replace(LIST_PREFIX, "").trim() === "") cap = true;
  else if (/[.!?…][)"'»”\]]*\s*$/.test(before)) cap = true;
  if (cap) text = text.replace(/^(\P{L}*)(\p{L})/u, (m, a, b) => a + b.toUpperCase());
  const needSpace = before && !/\s/.test(prev) && !/[(\[{¿¡«“"']$/.test(prev) && !/^[.,;:!?…)\]}»”%]/.test(text);
  const next = after.slice(0, 1);
  const trail = next && /[\p{L}\p{N}]/u.test(next);
  return (needSpace ? " " : "") + text + (trail ? " " : "");
}
const ctxAt = (state, pos) => [state.sliceDoc(Math.max(0, pos - 400), pos), state.sliceDoc(pos, pos + 2)];

// ---- ghost (dictation partial) ---------------------------------------------
class GhostWidget extends WidgetType {
  constructor(text) { super(); this.text = text; }
  eq(o) { return o.text === this.text; }
  toDOM() {
    const s = document.createElement("span");
    s.className = "cm-ghost";
    s.setAttribute("aria-hidden", "true");
    s.textContent = this.text;
    return s;
  }
  ignoreEvent() { return true; }
}
const setGhost = StateEffect.define(); // {pos, text} | null
const ghostField = StateField.define({
  create: () => null,
  update(g, tr) {
    if (g && tr.docChanged) g = { ...g, pos: tr.changes.mapPos(g.pos, 1) };
    for (const e of tr.effects) if (e.is(setGhost)) g = e.value;
    return g;
  },
  provide: (f) => EditorView.decorations.from(f, (g) =>
    g && g.text ? Decoration.set([Decoration.widget({ widget: new GhostWidget(g.text), side: 1 }).range(g.pos)]) : Decoration.none),
});

// Where a voice note started: its audio card goes there when the recording ends, above the
// transcription typed meanwhile. Follows edits made before it.
const setVoiceAnchor = StateEffect.define(); // number | null
const voiceAnchorField = StateField.define({
  create: () => null,
  update(a, tr) {
    if (a != null && tr.docChanged) a = tr.changes.mapPos(a, -1);
    for (const e of tr.effects) if (e.is(setVoiceAnchor)) a = e.value;
    return a;
  },
});

// ---- code block languages ---------------------------------------------------
const cache = {};
const lazy = (k, f) => () => cache[k] || (cache[k] = f());
const sh = lazy("sh", () => StreamLanguage.define(shell));
const ps = lazy("ps", () => StreamLanguage.define(powerShell));
const py = lazy("py", () => python().language);
const js = lazy("js", () => javascript().language);
const ts = lazy("ts", () => javascript({ typescript: true }).language);
const sq = lazy("sql", () => sql().language);
const jn = lazy("json", () => json().language);
const ht = lazy("html", () => html().language);
const cc = lazy("cpp", () => cpp().language);
const rs = lazy("rust", () => rust().language);
const cs = lazy("css", () => css().language);
const LANGS = {
  bash: sh, sh, shell: sh, zsh: sh, console: sh,
  powershell: ps, ps1: ps, ps, pwsh: ps,
  python: py, py,
  javascript: js, js, node: js, typescript: ts, ts,
  sql: sq, mysql: sq, json: jn, html: ht, xml: ht,
  c: cc, cpp: cc, "c++": cc, rust: rs, rs, css: cs,
};
const codeLanguages = (info) => { const f = LANGS[(info || "").trim().toLowerCase()]; return f ? f() : null; };

// ---- wikilink completion ----------------------------------------------------
let NOTES = [];
function wikiCompletion(ctx) {
  const m = ctx.matchBefore(/\[\[[^\]\n|]*/);
  if (!m) return null;
  return {
    from: m.from + 2, filter: true,
    options: NOTES.map((n) => {
      const name = n.split("/").pop().replace(/\.md$/i, "");
      const folder = n.includes("/") ? n.slice(0, n.lastIndexOf("/")) : "";
      return {
        label: name, detail: folder,
        apply: (view, c, from, to) => {
          const hasClose = view.state.sliceDoc(to, to + 2) === "]]";
          view.dispatch({ changes: { from, to, insert: name + (hasClose ? "" : "]]") }, selection: { anchor: from + name.length + 2 } });
        },
      };
    }),
  };
}

// ---- formatting shortcuts ---------------------------------------------------
function wrap(mark) {
  return (view) => {
    view.dispatch(view.state.changeByRange((r) => {
      const ins = mark + view.state.sliceDoc(r.from, r.to) + mark;
      return {
        changes: { from: r.from, to: r.to, insert: ins },
        range: r.empty ? EditorSelection.cursor(r.from + mark.length) : EditorSelection.range(r.from + mark.length, r.to + mark.length),
      };
    }));
    return true;
  };
}
function toggleTask(view) {
  const { state } = view;
  const changes = [], seen = new Set();
  for (const r of state.selection.ranges) {
    const line = state.doc.lineAt(r.head);
    if (seen.has(line.number)) continue;
    seen.add(line.number);
    const m = /^(\s*)([-*+] )?(\[[ xX]\] )?/.exec(line.text);
    const indent = m[1].length;
    if (m[3]) {
      const p = line.from + indent + (m[2] ? m[2].length : 0) + 1;
      changes.push({ from: p, to: p + 1, insert: /x/i.test(m[3]) ? " " : "x" });
    } else if (m[2]) changes.push({ from: line.from + indent + m[2].length, insert: "[ ] " });
    else changes.push({ from: line.from + indent, insert: "- [ ] " });
  }
  view.dispatch({ changes });
  return true;
}

// ---- pasted / dropped images -------------------------------------------------
// The text goes in right away with a provisional name (same format the host uses:
// "Pegado YYYYMMDDHHmmss.png" / "Pasted image ..." or the dropped file's name); the host
// saves the file and, when the final link differs, swaps it with replaceText.
const pad = (n) => String(n).padStart(2, "0");
const usedNames = new Set();
const PASTED = { es: "Pegado", en: "Pasted image" };
function freeName(stem, ext) {
  let name = `${stem}.${ext}`, i = 2;
  while (media.has(name) || usedNames.has(name)) name = `${stem} ${i++}.${ext}`;
  usedNames.add(name);
  return name;
}
function pastedName(lang, ext) {
  const d = new Date();
  const stamp = `${d.getFullYear()}${pad(d.getMonth() + 1)}${pad(d.getDate())}${pad(d.getHours())}${pad(d.getMinutes())}${pad(d.getSeconds())}`;
  return freeName(`${PASTED[lang] || PASTED.es} ${stamp}`, ext);
}
function droppedName(file, ext) {
  const base = String(file.name || "").split(/[\\/]/).pop().replace(/[\[\]#^|:*?"<>]/g, "").trim();
  const dot = base.lastIndexOf(".");
  const stem = (dot > 0 ? base.slice(0, dot) : base).trim();
  return stem ? freeName(stem, (dot > 0 ? base.slice(dot + 1) : ext).toLowerCase()) : null;
}
const isImage = (f) => f && (f.type || "").startsWith("image/");
function insertImages(inst, files, pos, dropped) {
  const imgs = [...files].filter(isImage);
  if (!imgs.length) return false;
  Promise.all(imgs.map((f) => new Promise((res) => {
    const r = new FileReader();
    r.onload = () => {
      const ext = (f.type.split("/")[1] || "png").replace("jpeg", "jpg").replace("svg+xml", "svg");
      const name = (dropped && droppedName(f, ext)) || pastedName(inst.lang, ext);
      media.set(name, r.result);
      res({ name, dataUrl: r.result, orig: dropped ? name : "" });
    };
    r.onerror = () => res(null);
    r.readAsDataURL(f);
  }))).then((items) => {
    items = items.filter(Boolean);
    if (!items.length) return;
    const view = inst.view;
    const at = Math.min(pos ?? view.state.selection.main.from, view.state.doc.length);
    const line = view.state.doc.lineAt(at);
    const insert = (at > line.from ? "\n" : "") + items.map((i) => `![[${i.name}]]`).join("\n") + "\n";
    view.dispatch({ changes: { from: at, to: pos == null ? view.state.selection.main.to : at, insert },
                    selection: { anchor: at + insert.length }, userEvent: "input.paste", scrollIntoView: true });
    view.focus();
    if (inst.onPaste) for (const i of items) { try { inst.onPaste(i); } catch (e) { console.error(e); } }
  });
  return true;
}
const URL_RE = /^https?:\/\/[^\s<>]+$/i;

// Dropped documents go to the app one by one; each comes back as a card at the cursor.
const MAX_DROP = 30 * 1024 * 1024;
async function sendDocs(inst, files) {
  for (const f of files) {
    const dataUrl = f.size > MAX_DROP ? "" : await new Promise((res) => {
      const r = new FileReader();
      r.onload = () => res(r.result);
      r.onerror = () => res(null);
      r.readAsDataURL(f);
    });
    if (dataUrl != null) inst.onDocFile({ name: f.name, dataUrl });
  }
}

function domHandlers(inst) {
  return EditorView.domEventHandlers({
    paste(e, view) {
      const files = [...(e.clipboardData?.items || [])].filter((i) => i.kind === "file").map((i) => i.getAsFile()).filter(Boolean);
      if (insertImages(inst, files)) { e.preventDefault(); return true; }
      const url = (e.clipboardData?.getData("text/plain") || "").trim();
      const sel = view.state.selection.main;
      if (URL_RE.test(url) && !sel.empty && view.state.selection.ranges.length === 1) {
        e.preventDefault();
        const ins = `[${view.state.sliceDoc(sel.from, sel.to)}](${url})`;
        view.dispatch({ changes: { from: sel.from, to: sel.to, insert: ins }, selection: { anchor: sel.from + ins.length }, userEvent: "input.paste" });
        return true;
      }
      return false;
    },
    drop(e, view) {
      const files = [...(e.dataTransfer?.files || [])];
      if (!files.length) return false;
      const docs = files.filter((f) => isDocument(f.name) && !isImage(f));
      if (docs.length && inst.onDocFile) {
        e.preventDefault();
        const pos = view.posAtCoords({ x: e.clientX, y: e.clientY });
        if (pos != null) view.dispatch({ selection: { anchor: pos } });
        if (files.some(isImage)) insertImages(inst, files, pos ?? undefined, true);
        sendDocs(inst, docs);
        return true;
      }
      if (files.some(isImage)) {
        e.preventDefault();
        const pos = view.posAtCoords({ x: e.clientX, y: e.clientY });
        return insertImages(inst, files, pos ?? undefined, true);
      }
      if (files.every((f) => /^text\/|json|xml/.test(f.type) || /\.(md|txt|csv)$/i.test(f.name))) return false;
      e.preventDefault();
      return true;
    },
    // Ctrl/Cmd+click on a link or [[wikilink]] -> host callback (webview cannot navigate)
    click(e, view) {
      if (!(e.ctrlKey || e.metaKey) || !inst.onLink) return false;
      const el = e.target.closest?.("[data-href],[data-wiki]");
      if (!el) return false;
      e.preventDefault();
      inst.onLink(el.dataset.wiki ? { kind: "wiki", target: el.dataset.wiki } : { kind: "url", target: el.dataset.href });
      return true;
    },
  });
}

// ---- instances ----------------------------------------------------------------
const instances = new Map();
const need = (id) => instances.get(id);

function extensions(inst, opts) {
  return [
    EditorView.lineWrapping,
    markdown({ base: markdownLanguage, codeLanguages }),
    syntaxHighlighting(highlight),
    livePreview,
    tablePreview,
    theme,
    ghostField,
    voiceAnchorField,
    inst.phComp.of(cmPlaceholder(inst.placeholder)),
    inst.roComp.of(inst.readOnly ? [EditorState.readOnly.of(true), EditorView.editable.of(false)] : []),
    history(), drawSelection(), indentOnInput(), bracketMatching(), closeBrackets(), highlightSelectionMatches(),
    domHandlers(inst),
    autocompletion({ override: [wikiCompletion], icons: false, activateOnTyping: true }),
    keymap.of([
      { key: "Mod-b", run: wrap("**") },
      { key: "Mod-i", run: wrap("*") },
      { key: "Mod-l", run: toggleTask },
      { key: "Mod-Alt-t", run: insertTable },
      ...closeBracketsKeymap, ...completionKeymap, ...searchKeymap, ...historyKeymap, indentWithTab, ...defaultKeymap,
    ]),
    EditorView.updateListener.of((u) => {
      if (u.docChanged && inst.onChange) { try { inst.onChange(u.state.doc.toString()); } catch (e) { console.error(e); } }
      if (u.docChanged || u.geometryChanged || u.viewportChanged) for (const cb of inst.geo) { try { cb(); } catch (e) { console.error(e); } }
    }),
  ];
}

API.version = "0.1.0";

API.mount = (elementId, opts = {}) => {
  const parent = document.getElementById(elementId);
  if (!parent) throw new Error("NotasEditor.mount: no element #" + elementId);
  if (instances.has(elementId)) API.destroy(elementId);
  const lang = opts.lang === "en" ? "en" : "es";
  setPreviewLang(lang);
  const inst = {
    id: elementId, lang, readOnly: !!opts.readOnly, placeholder: opts.placeholder ?? PLACEHOLDERS[lang],
    phComp: new Compartment(), roComp: new Compartment(), onChange: null, onPaste: null, onLink: null,
    geo: [], margin: null, marginHooked: false,
  };
  const mk = (doc) => EditorState.create({ doc, extensions: extensions(inst) });
  inst.mk = mk;
  inst.view = new EditorView({ parent, state: mk(opts.value == null ? "" : String(opts.value)) });
  instances.set(elementId, inst);
  return true;
};
API.destroy = (id) => { const i = need(id); if (i) { i.view.destroy(); instances.delete(id); } };
API.get = (id) => need(id)?.view.state.doc.toString() ?? "";
// replaces the document silently (no onChange, undo history reset); cursor to the end
API.set = (id, value) => {
  const i = need(id); if (!i) return;
  const text = value == null ? "" : String(value);
  i.view.setState(i.mk(text));
  // CodeMirror normalizes CRLF, so the document can be shorter than `text`.
  const end = i.view.state.doc.length;
  i.view.dispatch({ selection: { anchor: end }, effects: EditorView.scrollIntoView(end) });
  for (const cb of i.geo) cb();
};
// Replaces the document silently but keeps the cursor/selection where it was (clamped):
// used when the file changed on disk and is reloaded under the user.
API.reload = (id, value) => {
  const i = need(id); if (!i) return;
  const text = value == null ? "" : String(value);
  const sel = i.view.state.selection.main;
  const top = i.view.scrollDOM.scrollTop;
  i.view.setState(i.mk(text));
  const clamp = (p) => Math.max(0, Math.min(i.view.state.doc.length, p));
  i.view.dispatch({ selection: { anchor: clamp(sel.anchor), head: clamp(sel.head) } });
  i.view.scrollDOM.scrollTop = top;
  for (const cb of i.geo) cb();
};
API.focus = (id) => need(id)?.view.focus();
// Replaces the whole document as one normal edit (onChange fires, Ctrl+Z brings it back).
API.replaceDoc = (id, value) => {
  const i = need(id); if (!i) return;
  const text = value == null ? "" : String(value);
  const st = i.view.state;
  if (st.doc.toString() === text) return;
  i.view.dispatch({ changes: { from: 0, to: st.doc.length, insert: text },
                    selection: { anchor: Math.min(st.selection.main.head, st.toText(text).length) }, userEvent: "input.replace" });
};
API.insert = (id, text) => {
  const i = need(id); if (!i) return;
  i.view.dispatch(i.view.state.replaceSelection(String(text ?? "")), { scrollIntoView: true, userEvent: "input" });
  i.view.focus();
};
API.replaceSelection = API.insert;
API.insertTable = (id) => { const i = need(id); if (i) { insertTable(i.view); i.view.focus(); } };
API.selection = (id) => { const i = need(id); if (!i) return ""; const s = i.view.state.selection.main; return i.view.state.sliceDoc(s.from, s.to); };
// The selection, or the word at the cursor.
API.word = (id) => {
  const i = need(id); if (!i) return "";
  const st = i.view.state, s = st.selection.main;
  if (!s.empty) return st.sliceDoc(s.from, s.to);
  const w = st.wordAt(s.head);
  return w ? st.sliceDoc(w.from, w.to) : "";
};
// pos: number | "start" | "end"
API.setCursor = (id, pos) => {
  const i = need(id); if (!i) return;
  const n = i.view.state.doc.length;
  const p = pos === "start" ? 0 : pos === "end" || pos == null ? n : Math.max(0, Math.min(n, pos | 0));
  i.view.dispatch({ selection: { anchor: p }, effects: EditorView.scrollIntoView(p, { y: "nearest" }) });
};
// Selects a line (1-based, clamped) and scrolls it to the middle of the view.
API.gotoLine = (id, n) => {
  const i = need(id); if (!i) return;
  const doc = i.view.state.doc;
  const line = doc.line(Math.max(1, Math.min(doc.lines, n | 0)));
  i.view.dispatch({ selection: { anchor: line.from, head: line.to }, effects: EditorView.scrollIntoView(line.from, { y: "center" }) });
  i.view.focus();
};
API.onChange = (id, cb) => { const i = need(id); if (i) i.onChange = cb; };
API.onDocFile = (id, cb) => { const i = need(id); if (i) i.onDocFile = cb; };
API.onPaste = (id, cb) => { const i = need(id); if (i) i.onPaste = cb; };
API.onLink = (id, cb) => { const i = need(id); if (i) i.onLink = cb; };
API.setNotes = (list) => { NOTES = list || []; };
API.setPlaceholder = (id, text) => {
  const i = need(id); if (!i) return;
  i.placeholder = text ?? PLACEHOLDERS[i.lang];
  i.view.dispatch({ effects: i.phComp.reconfigure(cmPlaceholder(i.placeholder)) });
};
API.setReadOnly = (id, on) => {
  const i = need(id); if (!i) return;
  i.readOnly = !!on;
  i.view.dispatch({ effects: i.roComp.reconfigure(i.readOnly ? [EditorState.readOnly.of(true), EditorView.editable.of(false)] : []) });
};
API.hasGhost = (id) => !!need(id)?.view.state.field(ghostField, false)?.text;

// Partial dictation text, gray, at the cursor. The anchor position is fixed by the first
// call and follows document changes; "" clears it. Never touches the document.
API.ghost = (id, text) => {
  const i = need(id); if (!i) return;
  const { state } = i.view;
  text = String(text ?? "");
  if (!text.trim()) { if (state.field(ghostField)) i.view.dispatch({ effects: setGhost.of(null) }); return; }
  const cur = state.field(ghostField);
  const pos = cur ? cur.pos : state.selection.main.head;
  const [before, after] = ctxAt(state, pos);
  const shown = smartText(before, after, text);
  i.view.dispatch({ effects: [setGhost.of({ pos, text: shown }), EditorView.scrollIntoView(pos, { y: "nearest", yMargin: 40 })] });
};

// Final dictation text: inserted where the ghost was (or at the cursor) with smart spacing.
API.commit = (id, text) => {
  const i = need(id); if (!i) return;
  const { state } = i.view;
  const g = state.field(ghostField);
  const pos = g ? g.pos : state.selection.main.head;
  const [before, after] = ctxAt(state, pos);
  const ins = smartText(before, after, text);
  if (!ins) { if (g) i.view.dispatch({ effects: setGhost.of(null) }); return; }
  const sel = state.selection.main;
  const moveCursor = g ? sel.empty && sel.head === pos : true;
  i.view.dispatch({
    changes: { from: pos, insert: ins },
    selection: moveCursor ? { anchor: pos + ins.length } : undefined,
    effects: [setGhost.of(null), EditorView.scrollIntoView(pos + ins.length, { y: "nearest", yMargin: 40 })],
    userEvent: "input.dictation",
  });
};

// Top of each given line (1-based numbers) in px, relative to the top edge of the editor
// element as it is shown right now (scrolling moves them). Lines past the end are clamped.
API.lineTops = (id, lines) => {
  const i = need(id); if (!i) return [];
  const { view } = i;
  const doc = view.state.doc;
  const offset = view.documentTop - view.dom.getBoundingClientRect().top;
  return (lines || []).map((n) => {
    const line = doc.line(Math.max(1, Math.min(doc.lines, n | 0)));
    return Math.round(view.lineBlockAt(line.from).top + offset);
  });
};
// Calls cb() whenever line positions may have moved (edits, scroll, resize, reload).
API.onGeometry = (id, cb) => { const i = need(id); if (i) i.geo.push(cb); };

// Time margin (Bitácora): items = [[lineNumber, label], ...] drawn in the element `hostId`,
// each label aligned with its line and following the editor's scroll.
API.setMargin = (id, hostId, items) => {
  const i = need(id); if (!i) return;
  i.margin = { hostId, items: items || [] };
  if (!i.marginHooked) {
    i.marginHooked = true;
    let raf = 0;
    const schedule = () => { if (!raf) raf = requestAnimationFrame(() => { raf = 0; drawMargin(i); }); };
    API.onGeometry(id, schedule);
    i.view.scrollDOM.addEventListener("scroll", schedule, { passive: true });
    if (window.ResizeObserver) new ResizeObserver(schedule).observe(i.view.dom);
  }
  drawMargin(i);
};
function drawMargin(i) {
  const m = i.margin; if (!m) return;
  const host = document.getElementById(m.hostId); if (!host) return;
  const { view } = i;
  const doc = view.state.doc;
  const tops = API.lineTops(i.id, m.items.map((x) => x[0]));
  const editorTop = view.dom.getBoundingClientRect().top;
  const shift = editorTop - host.getBoundingClientRect().top;
  // Height of the first visual row of each line (headings are taller than body text).
  const rows = m.items.map((x) => {
    const line = doc.line(Math.max(1, Math.min(doc.lines, x[0] | 0)));
    const c = view.coordsAtPos(line.from, 1);
    return c ? c.bottom - c.top : view.defaultLineHeight;
  });
  while (host.children.length > m.items.length) host.lastChild.remove();
  while (host.children.length < m.items.length) { const d = document.createElement("div"); d.className = "m"; host.appendChild(d); }
  m.items.forEach((it, k) => {
    const el = host.children[k];
    if (el.textContent !== it[1]) el.textContent = it[1];
    const h = rows[k];
    const line = doc.line(Math.max(1, Math.min(doc.lines, it[0] | 0)));
    const c = view.coordsAtPos(line.from, 1);
    const y = (c ? c.top - editorTop : tops[k]) + shift;
    el.style.transform = `translateY(${Math.round(y)}px)`;
    el.style.height = h + "px";
    el.style.visibility = y < -h || y > host.clientHeight ? "hidden" : "";
  });
}

// Registers name -> url and inserts ![[name]] at the cursor (on its own line).
// `text` (optional) is the embed to insert instead (e.g. a Markdown image link).
API.addMedia = (id, name, url, text, atAnchor) => {
  const i = need(id); if (!i) return;
  media.set(name, url); usedNames.add(name);
  const anchor = atAnchor ? i.view.state.field(voiceAnchorField, false) : null;
  if (anchor != null) {
    // Voice note: the card above its transcription, each on its own line.
    const doc = i.view.state.doc;
    const at = Math.min(anchor, doc.length);
    const line = doc.lineAt(at);
    const before = at > line.from ? "\n" : "";
    i.view.dispatch({
      changes: { from: at, insert: `${before}${text || `![[${name}]]`}\n` },
      effects: setVoiceAnchor.of(null), userEvent: "input",
    });
    return;
  }
  const head = i.view.state.selection.main.head;
  const line = i.view.state.doc.lineAt(head);
  API.insert(id, `${head > line.from ? "\n" : ""}${text || `![[${name}]]`}\n`);
};
// Replaces the first occurrence of `from` with `to` as a normal edit (undoable, keeps the
// cursor where it was relative to the text). Returns whether something was replaced.
API.replaceText = (id, from, to) => {
  const i = need(id); if (!i || !from) return false;
  const k = i.view.state.doc.toString().indexOf(from);
  if (k < 0) return false;
  i.view.dispatch({ changes: { from: k, to: k + from.length, insert: String(to ?? "") }, userEvent: "input.paste" });
  return true;
};
// A voice note starts: the transcription goes on a line of its own and the card will be
// inserted where it begins (addMedia with atAnchor). `null` forgets it.
API.voiceAnchor = (id, on) => {
  const i = need(id); if (!i) return;
  const st = i.view.state;
  if (!on) { i.view.dispatch({ effects: setVoiceAnchor.of(null) }); return; }
  const head = st.selection.main.head;
  const line = st.doc.lineAt(head);
  if (line.text.trim() === "") { i.view.dispatch({ effects: setVoiceAnchor.of(line.from) }); return; }
  // Text on the cursor's line: start a new line after it.
  const ins = "\n";
  i.view.dispatch({
    changes: { from: line.to, insert: ins },
    selection: { anchor: line.to + ins.length },
    effects: setVoiceAnchor.of(line.to + ins.length), userEvent: "input",
  });
};
// ---- drawings ----
// Opens the whiteboard: `name` null for a new drawing (inserted at the cursor by the host once
// saved), or the embed name of an existing one with its `svgText` to edit it.
API.openDraw = (id, name, svgText) => {
  const i = need(id); if (!i) return;
  openBoard({
    scene: svgText ? sceneOf(svgText) : null,
    lang: i.lang,
    onSave: (svg) => {
      if (name) drawingSaved(i.view, name, svg);
      if (i.onDrawing) { try { i.onDrawing({ name: name || "", svg }); } catch (e) { console.error(e); } }
    },
    onClose: () => { if (i.onBoard) i.onBoard(false); i.view.focus(); },
  });
  if (i.onBoard) i.onBoard(true);
};
API.onBoard = (id, cb) => { const i = need(id); if (i) i.onBoard = cb; };
API.onDrawing = (id, cb) => { const i = need(id); if (i) i.onDrawing = cb; };
setDrawingHandler((name, text, el) => {
  for (const i of instances.values()) {
    if (i.view.dom.contains(el) && !i.readOnly) { API.openDraw(i.id, name, text); return; }
  }
});

setDocHandler((target, el) => {
  for (const i of instances.values()) if (i.view.dom.contains(el)) { i.onLink?.({ kind: "doc", target }); return; }
});

// Register a name -> url without touching the document (e.g. after saving an attachment)
API.registerMedia = (name, url) => { media.set(name, url); };

API.smartText = smartText;
window.NotasEditor = API;
