// Obsidian-like live preview: hides Markdown syntax on lines that do not hold the
// cursor and renders the result (headings, bold, checkboxes, images, audio, links...).
import { Decoration, ViewPlugin, WidgetType, EditorView } from "@codemirror/view";
import { syntaxTree } from "@codemirror/language";
import { StateField } from "@codemirror/state";

const hide = Decoration.replace({});

// name -> url (string or Promise<string|null>). Set by index.js.
let resolveMedia = () => null;
export function setMediaResolver(fn) { resolveMedia = fn; }
const MISSING = { es: "Imagen no encontrada: ", en: "Image not found: " };
let missingLabel = MISSING.es;
export function setPreviewLang(lang) { missingLabel = MISSING[lang] || MISSING.es; }

const MIC_SVG =
  '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.7" ' +
  'stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="3" width="6" height="11" rx="3"/>' +
  '<path d="M5 11a7 7 0 0 0 14 0M12 18v3"/></svg>';

class ImageWidget extends WidgetType {
  constructor(src, width) { super(); this.src = src; this.width = width; }
  eq(o) { return o.src === this.src && o.width === this.width; }
  toDOM() {
    const wrap = document.createElement("span");
    wrap.className = "cm-embed";
    const img = document.createElement("img");
    img.alt = this.src;
    if (this.width) { img.style.width = this.width + "px"; img.style.maxHeight = "none"; }
    wrap.appendChild(img);
    const missing = () => { wrap.classList.add("cm-embed-missing"); wrap.textContent = missingLabel + this.src; };
    img.addEventListener("error", missing, { once: true });
    if (/^(https?:|data:|blob:)/.test(this.src)) {
      img.src = this.src;
    } else {
      Promise.resolve(resolveMedia(this.src)).then((url) => {
        if (url) img.src = url;
        else missing();
      }).catch(missing);
    }
    return wrap;
  }
  ignoreEvent() { return false; }
}
const IMG_RE = /!\[\[([^\]|\n]+?\.(?:png|jpe?g|gif|webp|bmp|svg|avif))(?:\|(\d+)(?:x\d+)?)?\]\]/gi;
const AUDIO_RE = /!\[\[([^\]|\n]+?\.(?:webm|mp3|m4a|wav|ogg|oga|flac))(?:\|[^\]\n]*)?\]\]/gi;

// ![[voice note.webm]] -> audio player
class AudioWidget extends WidgetType {
  constructor(src) { super(); this.src = src; }
  eq(o) { return o.src === this.src; }
  toDOM() {
    const wrap = document.createElement("span");
    wrap.className = "cm-audio";
    const label = document.createElement("span");
    label.className = "cm-audio-name";
    label.innerHTML = MIC_SVG;
    label.append(document.createTextNode(this.src.replace(/\.[^.]+$/, "")));
    const audio = document.createElement("audio");
    audio.controls = true;
    audio.preload = "metadata";
    wrap.append(label, audio);
    Promise.resolve(resolveMedia(this.src)).then((url) => {
      if (url) audio.src = url;
      else { wrap.classList.add("cm-embed-missing"); audio.remove(); }
    }).catch(() => { wrap.classList.add("cm-embed-missing"); audio.remove(); });
    return wrap;
  }
  ignoreEvent() { return true; }
}

class CheckboxWidget extends WidgetType {
  constructor(checked, pos) { super(); this.checked = checked; this.pos = pos; }
  eq(o) { return o.checked === this.checked && o.pos === this.pos; }
  toDOM(view) {
    const box = document.createElement("input");
    box.type = "checkbox";
    box.className = "cm-task-checkbox";
    box.checked = this.checked;
    box.addEventListener("mousedown", (e) => {
      e.preventDefault();
      if (view.state.readOnly) return;
      view.dispatch({ changes: { from: this.pos + 1, to: this.pos + 2, insert: this.checked ? " " : "x" } });
    });
    return box;
  }
  ignoreEvent() { return false; }
}

class BulletWidget extends WidgetType {
  eq() { return true; }
  toDOM() { const s = document.createElement("span"); s.className = "cm-bullet"; s.textContent = "•"; return s; }
}

class HrWidget extends WidgetType {
  eq() { return true; }
  toDOM() { const s = document.createElement("span"); s.className = "cm-hr"; return s; }
}

class CalloutWidget extends WidgetType {
  constructor(type) { super(); this.type = type; }
  eq(o) { return o.type === this.type; }
  toDOM() {
    const s = document.createElement("span");
    s.className = "cm-callout-label";
    s.textContent = this.type.charAt(0).toUpperCase() + this.type.slice(1);
    return s;
  }
}

const CALLOUT_KIND = {
  note: "note", info: "note", todo: "note",
  tip: "tip", hint: "tip", important: "tip", abstract: "tip", summary: "tip", tldr: "tip",
  success: "success", check: "success", done: "success",
  question: "warning", help: "warning", faq: "warning", warning: "warning", caution: "warning", attention: "warning",
  failure: "danger", fail: "danger", missing: "danger", danger: "danger", error: "danger", bug: "danger",
  example: "example", quote: "quote", cite: "quote",
};

// YAML frontmatter: "---" on line 1 and a closing "---" (or "...") below.
const FM_OPEN = /^---[ \t]*$/, FM_CLOSE = /^(---|\.\.\.)[ \t]*$/;
export function frontmatterRange(state) {
  const doc = state.doc;
  if (doc.lines < 2 || !FM_OPEN.test(doc.line(1).text)) return null;
  for (let i = 2, n = Math.min(doc.lines, 1000); i <= n; i++) {
    const l = doc.line(i);
    if (FM_CLOSE.test(l.text)) return { from: 0, to: l.to, last: i };
  }
  return null;
}

function activeLines(state) {
  const set = new Set();
  for (const r of state.selection.ranges) {
    const a = state.doc.lineAt(r.from).number, b = state.doc.lineAt(r.to).number;
    for (let i = a; i <= b; i++) set.add(i);
  }
  return set;
}

function build(view) {
  const { state } = view;
  const active = view.hasFocus ? activeLines(state) : new Set();
  const isActive = (from, to = from) => {
    const a = state.doc.lineAt(from).number, b = state.doc.lineAt(to).number;
    for (let i = a; i <= b; i++) if (active.has(i)) return true;
    return false;
  };
  const decos = [];
  const lineClass = (pos, cls) => decos.push(Decoration.line({ class: cls }).range(state.doc.lineAt(pos).from));
  const codeRanges = [];
  const fm = frontmatterRange(state);
  if (fm) {
    codeRanges.push([fm.from, fm.to]);
    for (let i = 1; i <= fm.last; i++) {
      let cls = "cm-frontmatter";
      if (i === 1) cls += " cm-frontmatter-begin";
      if (i === fm.last) cls += " cm-frontmatter-end";
      decos.push(Decoration.line({ class: cls }).range(state.doc.line(i).from));
    }
  }

  for (const { from, to } of view.visibleRanges) {
    syntaxTree(state).iterate({
      from, to,
      enter: (node) => {
        const n = node.name;
        if (fm && n !== "Document" && node.from < fm.to) return false;
        if (n === "URL" || n === "Autolink") { codeRanges.push([node.from, node.to]); return false; }
        const m = /^ATXHeading(\d)$/.exec(n);
        if (m) { lineClass(node.from, "cm-h cm-h" + m[1]); return; }
        if (n === "HeaderMark") {
          if (!isActive(node.from)) {
            let end = node.to;
            if (state.sliceDoc(end, end + 1) === " ") end++;
            decos.push(hide.range(node.from, end));
          }
          return;
        }
        if (n === "EmphasisMark" || n === "StrikethroughMark") {
          if (!isActive(node.from)) decos.push(hide.range(node.from, node.to));
          return;
        }
        if (n === "InlineCode") {
          codeRanges.push([node.from, node.to]);
          if (!isActive(node.from)) {
            for (let ch = node.node.firstChild; ch; ch = ch.nextSibling)
              if (ch.name === "CodeMark") decos.push(hide.range(ch.from, ch.to));
          }
          return false;
        }
        if (n === "FencedCode") {
          codeRanges.push([node.from, node.to]);
          const first = state.doc.lineAt(node.from).number, last = state.doc.lineAt(node.to).number;
          for (let i = first; i <= last; i++) {
            let cls = "cm-codeblock";
            if (i === first) cls += " cm-codeblock-begin";
            if (i === last) cls += " cm-codeblock-end";
            decos.push(Decoration.line({ class: cls }).range(state.doc.line(i).from));
          }
          return false;
        }
        if (n === "Link") {
          const u = node.node.getChild("URL");
          if (u) codeRanges.push([u.from, u.to]);
          if (!isActive(node.from, node.to)) {
            const marks = [];
            for (let ch = node.node.firstChild; ch; ch = ch.nextSibling) marks.push(ch);
            const lm = marks.filter((x) => x.name === "LinkMark");
            if (lm[0] && lm[1]) {
              const href = u ? state.sliceDoc(u.from, u.to) : "";
              decos.push(hide.range(lm[0].from, lm[0].to));
              decos.push(Decoration.mark({ class: "cm-link-text", attributes: { "data-href": href } }).range(lm[0].to, lm[1].from));
              decos.push(hide.range(lm[1].from, node.to));
            }
          }
          return false;
        }
        if (n === "ListItem") {
          const mark = node.node.firstChild;
          const task = node.node.getChild("Task");
          if (mark && mark.name === "ListMark") {
            const txt = state.sliceDoc(mark.from, mark.to);
            if (task) {
              if (!isActive(mark.from)) {
                let end = mark.to;
                if (state.sliceDoc(end, end + 1) === " ") end++;
                decos.push(hide.range(mark.from, end));
              }
            } else if (/^[-*+]$/.test(txt) && !isActive(mark.from)) {
              decos.push(Decoration.replace({ widget: new BulletWidget() }).range(mark.from, mark.to));
            }
          }
          return;
        }
        if (n === "TaskMarker") {
          const sel = state.selection.main;
          const inside = view.hasFocus && sel.from <= node.to && sel.to >= node.from;
          if (!inside) {
            const checked = /x/i.test(state.sliceDoc(node.from, node.to));
            decos.push(Decoration.replace({ widget: new CheckboxWidget(checked, node.from) }).range(node.from, node.to));
            if (checked) {
              const line = state.doc.lineAt(node.from);
              if (node.to + 1 < line.to) decos.push(Decoration.mark({ class: "cm-task-done" }).range(node.to + 1, line.to));
            }
          }
          return;
        }
        if (n === "Blockquote") {
          const first = state.doc.lineAt(node.from);
          const cm = /^>\s*\[!(\w+)\]/.exec(first.text);
          const kind = cm ? CALLOUT_KIND[cm[1].toLowerCase()] || "note" : null;
          const last = state.doc.lineAt(node.to).number;
          for (let i = first.number; i <= last; i++) {
            let cls = kind ? "cm-callout cm-callout-" + kind : "cm-quote";
            if (kind && i === first.number) cls += " cm-callout-title";
            decos.push(Decoration.line({ class: cls }).range(state.doc.line(i).from));
          }
          if (cm && !isActive(first.from)) {
            const s = first.text.indexOf("[!");
            const e = first.text.indexOf("]", s) + 1;
            decos.push(Decoration.replace({ widget: new CalloutWidget(cm[1].toLowerCase()) }).range(first.from + s, first.from + e));
          }
          return;
        }
        if (n === "QuoteMark") {
          if (!isActive(node.from)) {
            let end = node.to;
            if (state.sliceDoc(end, end + 1) === " ") end++;
            decos.push(hide.range(node.from, end));
          }
          return;
        }
        if (n === "Image") {
          const url = node.node.getChild("URL");
          if (url) codeRanges.push([url.from, url.to]);
          if (!isActive(node.from, node.to) && url) {
            // ![alt|300](path) sets the width like Obsidian; <path with spaces> is allowed.
            const alt = /^!\[([^\]\n]*)\]/.exec(state.sliceDoc(node.from, url.from));
            const wm = alt && /\|\s*(\d+)(?:x\d+)?\s*$/.exec(alt[1]);
            const src = state.sliceDoc(url.from, url.to).replace(/^<(.*)>$/, "$1");
            decos.push(Decoration.replace({ widget: new ImageWidget(src, wm ? +wm[1] : null) }).range(node.from, node.to));
          }
          return false;
        }
        if (n === "HorizontalRule") {
          if (!isActive(node.from)) decos.push(Decoration.replace({ widget: new HrWidget() }).range(node.from, node.to));
          return;
        }
      },
    });

    // [[wikilinks]], ![[embeds]] and #tags (not standard Markdown)
    const text = state.sliceDoc(from, to);
    const inCode = (p) => codeRanges.some(([a, b]) => p >= a && p < b);
    let mm;
    const embeds = [];
    IMG_RE.lastIndex = 0;
    while ((mm = IMG_RE.exec(text))) {
      const s = from + mm.index, e = s + mm[0].length;
      if (inCode(s)) continue;
      embeds.push(s + 1);
      if (isActive(s, e)) decos.push(Decoration.mark({ class: "cm-wikilink-raw" }).range(s, e));
      else decos.push(Decoration.replace({ widget: new ImageWidget(mm[1], mm[2] ? +mm[2] : null) }).range(s, e));
    }
    AUDIO_RE.lastIndex = 0;
    while ((mm = AUDIO_RE.exec(text))) {
      const s = from + mm.index, e = s + mm[0].length;
      if (inCode(s)) continue;
      embeds.push(s + 1);
      if (isActive(s, e)) decos.push(Decoration.mark({ class: "cm-wikilink-raw" }).range(s, e));
      else decos.push(Decoration.replace({ widget: new AudioWidget(mm[1]) }).range(s, e));
    }
    const wl = /\[\[([^\]\n]+?)\]\]/g;
    while ((mm = wl.exec(text))) {
      const s = from + mm.index, e = s + mm[0].length;
      if (inCode(s) || embeds.includes(s)) continue;
      if (isActive(s, e)) {
        decos.push(Decoration.mark({ class: "cm-wikilink-raw" }).range(s, e));
      } else {
        const inner = mm[1];
        const pipe = inner.indexOf("|");
        const target = (pipe >= 0 ? inner.slice(0, pipe) : inner).trim();
        const shownFrom = pipe >= 0 ? s + 2 + pipe + 1 : s + 2;
        decos.push(hide.range(s, shownFrom));
        decos.push(Decoration.mark({ class: "cm-wikilink", attributes: { "data-wiki": target } }).range(shownFrom, e - 2));
        decos.push(hide.range(e - 2, e));
      }
    }
    const tg = /(^|[\s(])(#[\p{L}\p{M}\p{N}_\-/]*[\p{L}\p{M}_\-/][\p{L}\p{M}\p{N}_\-/]*)/gu;
    while ((mm = tg.exec(text))) {
      const s = from + mm.index + mm[1].length, e = s + mm[2].length;
      if (inCode(s)) continue;
      decos.push(Decoration.mark({ class: "cm-tag" }).range(s, e));
    }
  }
  const all = Decoration.set(decos, true);
  const atomic = Decoration.set(decos.filter((r) => r.value.point), true);
  return { all, atomic };
}

export const livePreview = ViewPlugin.fromClass(
  class {
    constructor(view) { this.set(build(view)); }
    set(r) { this.decorations = r.all; this.atomic = r.atomic; }
    update(u) {
      if (u.docChanged || u.viewportChanged || u.selectionSet || u.focusChanged ||
          syntaxTree(u.startState) !== syntaxTree(u.state)) {
        this.set(build(u.view));
      }
    }
  },
  {
    decorations: (v) => v.decorations,
    provide: (p) => EditorView.atomicRanges.of((view) => view.plugin(p)?.atomic || Decoration.none),
  }
);

// ---------------------------------------------------------------------------
// GFM tables: rendered as an HTML table while the cursor is outside; clicking a
// cell puts the cursor on that row so the raw Markdown can be edited.

function escapeHtml(s) {
  return s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
}
function inlineMd(s) {
  const codes = [];
  let t = escapeHtml(s).replace(/`([^`]+)`/g, (_, c) => { codes.push(c); return "\u0000" + (codes.length - 1) + "\u0000"; });
  t = t
    .replace(/\*\*([^*]+)\*\*|__([^_]+)__/g, (_, a, b) => "<strong>" + (a || b) + "</strong>")
    .replace(/(^|[^*])\*([^*]+)\*/g, "$1<em>$2</em>")
    .replace(/~~([^~]+)~~/g, "<del>$1</del>")
    .replace(/\[\[([^\]|]+)\|([^\]]+)\]\]/g, '<span class="cm-wikilink">$2</span>')
    .replace(/\[\[([^\]]+)\]\]/g, '<span class="cm-wikilink">$1</span>')
    .replace(/\[([^\]]+)\]\(([^)]+)\)/g, '<span class="cm-link-text">$1</span>');
  return t.replace(/\u0000(\d+)\u0000/g, (_, i) => "<code>" + codes[+i] + "</code>");
}
function splitRow(line) {
  let s = line.trim();
  if (s.startsWith("|")) s = s.slice(1);
  if (s.endsWith("|") && !s.endsWith("\\|")) s = s.slice(0, -1);
  const cells = [];
  let cur = "";
  for (let i = 0; i < s.length; i++) {
    if (s[i] === "\\" && s[i + 1] === "|") { cur += "|"; i++; continue; }
    if (s[i] === "|") { cells.push(cur.trim()); cur = ""; continue; }
    cur += s[i];
  }
  cells.push(cur.trim());
  return cells;
}

class TableWidget extends WidgetType {
  constructor(text, from) { super(); this.text = text; this.from = from; }
  eq(o) { return o.text === this.text && o.from === this.from; }
  toDOM(view) {
    const lines = this.text.split("\n");
    const align = splitRow(lines[1] || "").map((c) =>
      /^:-+:$/.test(c) ? "center" : /-+:$/.test(c) ? "right" : /^:-+/.test(c) ? "left" : "");
    const wrap = document.createElement("div");
    wrap.className = "cm-table-wrap";
    const table = document.createElement("table");
    table.className = "cm-table";
    const lineStarts = [];
    let p = this.from;
    for (const l of lines) { lineStarts.push(p); p += l.length + 1; }
    lines.forEach((line, idx) => {
      if (idx === 1) return;
      const tr = document.createElement("tr");
      splitRow(line).forEach((cell, ci) => {
        const td = document.createElement(idx === 0 ? "th" : "td");
        if (align[ci]) td.style.textAlign = align[ci];
        td.innerHTML = inlineMd(cell);
        tr.appendChild(td);
      });
      tr.addEventListener("mousedown", (e) => {
        e.preventDefault();
        const at = lineStarts[idx] + Math.max(0, line.indexOf("|") + 2);
        view.dispatch({ selection: { anchor: Math.min(at, lineStarts[idx] + line.length) } });
        view.focus();
      });
      (idx === 0 ? (table.tHead || table.createTHead()) : (table.tBodies[0] || table.createTBody())).appendChild(tr);
    });
    wrap.appendChild(table);
    return wrap;
  }
  ignoreEvent() { return false; }
}

function buildTables(state) {
  const decos = [];
  const sel = state.selection.ranges;
  syntaxTree(state).iterate({
    enter: (node) => {
      if (node.name !== "Table") return;
      const from = state.doc.lineAt(node.from).from, to = state.doc.lineAt(node.to).to;
      if (sel.some((r) => r.to >= from && r.from <= to)) {
        // editing: monospace so the columns line up
        for (let l = state.doc.lineAt(from).number, e = state.doc.lineAt(to).number; l <= e; l++)
          decos.push(Decoration.line({ class: "cm-table-raw" }).range(state.doc.line(l).from));
        return false;
      }
      const text = state.sliceDoc(from, to);
      if (text.split("\n").length < 2) return false;
      decos.push(Decoration.replace({ widget: new TableWidget(text, from), block: true }).range(from, to));
      return false;
    },
  });
  return Decoration.set(decos, true);
}

export const tablePreview = StateField.define({
  create: (state) => buildTables(state),
  update: (deco, tr) =>
    tr.docChanged || tr.selection || syntaxTree(tr.startState) !== syntaxTree(tr.state) ? buildTables(tr.state) : deco,
  provide: (f) => EditorView.decorations.from(f),
});

// Inserts an empty 3-column table at the cursor (Mod-Alt-t).
export function insertTable(view) {
  if (view.state.readOnly) return false;
  const { from } = view.state.selection.main;
  const line = view.state.doc.lineAt(from);
  const pre = line.text.trim() ? "\n\n" : "";
  const tpl = "| Columna 1 | Columna 2 | Columna 3 |\n| --- | --- | --- |\n|  |  |  |\n";
  const at = line.text.trim() ? line.to : line.from;
  const insert = pre + tpl;
  const cursor = at + pre.length + 2;
  view.dispatch({ changes: { from: at, insert }, selection: { anchor: cursor, head: cursor + 9 } });
  return true;
}
