// Whiteboard for quick diagrams: pen, rectangle, ellipse, line, arrow, text; select / move /
// resize / delete, undo / redo. Saved as an SVG that carries its own scene (re-editable) and
// draws its colors by role (ink, accent, red...) so it follows the theme:
//  - inside Notas the SVG is inlined and the roles map to the theme's CSS variables;
//  - elsewhere (Obsidian, a browser) its own <style> picks light or dark colors.

const NS = "http://www.w3.org/2000/svg";
const META_NS = "https://github.com/Irico17/notas-app/drawing";
const COLORS = ["ink", "accent", "red", "orange", "green", "blue", "purple"];
const WIDTHS = { s: 1.5, m: 2.5, l: 4.5 };
const FONT = 18;

const L = {
  es: {
    title: "Dibujo", save: "Guardar", cancel: "Cancelar", select: "Seleccionar (V)", pen: "Lápiz (P)",
    rect: "Rectángulo (R)", ellipse: "Elipse (O)", line: "Línea (L)", arrow: "Flecha (A)", text: "Texto (T)",
    undo: "Deshacer (Ctrl+Z)", redo: "Rehacer (Ctrl+Y)", del: "Borrar selección (Supr)", fill: "Relleno",
    width: "Grosor", color: "Color", discard: "¿Descartar los cambios del dibujo?",
    hint: "Arrastra para dibujar · Rueda para moverte, Ctrl+rueda para zoom · Ctrl+Enter guarda",
    empty: "El dibujo está vacío",
  },
  en: {
    title: "Drawing", save: "Save", cancel: "Cancel", select: "Select (V)", pen: "Pen (P)",
    rect: "Rectangle (R)", ellipse: "Ellipse (O)", line: "Line (L)", arrow: "Arrow (A)", text: "Text (T)",
    undo: "Undo (Ctrl+Z)", redo: "Redo (Ctrl+Y)", del: "Delete selection (Del)", fill: "Fill",
    width: "Stroke", color: "Color", discard: "Discard the changes to this drawing?",
    hint: "Drag to draw · Wheel to pan, Ctrl+wheel to zoom · Ctrl+Enter saves",
    empty: "The drawing is empty",
  },
};
const COLOR_NAMES = {
  es: { ink: "Tinta", accent: "Acento", red: "Rojo", orange: "Naranja", green: "Verde", blue: "Azul", purple: "Morado" },
  en: { ink: "Ink", accent: "Accent", red: "Red", orange: "Orange", green: "Green", blue: "Blue", purple: "Purple" },
};

const ICONS = {
  select: '<path d="M6 4l12 7-5.5 1.5L10 18z"/>',
  pen: '<path d="M4 20c3-1 4-5 7-8s6-4 8-6"/><path d="M15 5l4 4"/>',
  rect: '<rect x="4" y="6" width="16" height="12" rx="2"/>',
  ellipse: '<ellipse cx="12" cy="12" rx="8" ry="6"/>',
  line: '<path d="M5 19L19 5"/>',
  arrow: '<path d="M5 19L19 5M10 5h9v9"/>',
  text: '<path d="M5 6h14M12 6v13M9 19h6"/>',
  undo: '<path d="M9 7L4 12l5 5"/><path d="M4 12h10a6 6 0 0 1 0 12"/>',
  redo: '<path d="M15 7l5 5-5 5"/><path d="M20 12H10a6 6 0 0 0 0 12"/>',
  del: '<path d="M5 7h14M10 7V5h4v2M7 7l1 12h8l1-12"/>',
};
const icon = (k) => `<svg viewBox="0 0 24 24" aria-hidden="true">${ICONS[k]}</svg>`;

// ---- scene <-> svg -----------------------------------------------------------------------

const b64 = (s) => btoa(String.fromCharCode(...new TextEncoder().encode(s)));
const unb64 = (s) => new TextDecoder().decode(Uint8Array.from(atob(s), (c) => c.charCodeAt(0)));

/** Scene stored in a drawing's SVG, or null when it is not one of ours. */
export function sceneOf(svgText) {
  const m = /<notas-drawing[^>]*>([A-Za-z0-9+/=\s]+)<\/notas-drawing>/.exec(svgText || "");
  if (!m) return null;
  try {
    const s = JSON.parse(unb64(m[1].replace(/\s+/g, "")));
    return s && Array.isArray(s.shapes) ? s : null;
  } catch { return null; }
}
export const isDrawing = (svgText) => sceneOf(svgText) != null;

// Standalone colors (Obsidian, browsers): light by default, dark by media query.
const STANDALONE_STYLE = `
.notas-drawing{--nd-ink:#1f2328;--nd-accent:#5b5bd6;--nd-red:#d1242f;--nd-orange:#bc4c00;--nd-green:#1a7f37;--nd-blue:#0969da;--nd-purple:#8250df}
@media (prefers-color-scheme: dark){.notas-drawing{--nd-ink:#e6edf3;--nd-accent:#9d9df5;--nd-red:#ff7b72;--nd-orange:#ffa657;--nd-green:#56d364;--nd-blue:#79c0ff;--nd-purple:#d2a8ff}}
${COLORS.map((c) => `.k-${c}{stroke:var(--nd-${c})}.t-${c}{fill:var(--nd-${c})}.f-${c}{fill:var(--nd-${c});fill-opacity:.14}`).join("")}
.nf{fill:none}text{font-family:system-ui,-apple-system,"Segoe UI",sans-serif;stroke:none}
`.replace(/\n/g, "");

function el(tag, attrs = {}, parent) {
  const e = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) if (v != null) e.setAttribute(k, v);
  if (parent) parent.appendChild(e);
  return e;
}

function penPath(pts) {
  if (!pts.length) return "";
  if (pts.length < 3) return `M${pts[0][0]} ${pts[0][1]}` + pts.slice(1).map((p) => `L${p[0]} ${p[1]}`).join("") + (pts.length === 1 ? "l.01 0" : "");
  let d = `M${pts[0][0]} ${pts[0][1]}`;
  for (let i = 1; i < pts.length - 1; i++) {
    const mx = (pts[i][0] + pts[i + 1][0]) / 2, my = (pts[i][1] + pts[i + 1][1]) / 2;
    d += `Q${pts[i][0]} ${pts[i][1]} ${mx.toFixed(1)} ${my.toFixed(1)}`;
  }
  const last = pts[pts.length - 1];
  return d + `L${last[0]} ${last[1]}`;
}

function arrowHead(s) {
  const ang = Math.atan2(s.y2 - s.y1, s.x2 - s.x1);
  const len = 8 + s.width * 2.4, spread = Math.PI / 7;
  const p = (a) => `${(s.x2 - len * Math.cos(a)).toFixed(1)} ${(s.y2 - len * Math.sin(a)).toFixed(1)}`;
  return `M${p(ang - spread)}L${s.x2} ${s.y2}L${p(ang + spread)}`;
}

const norm = (s) => {
  // rect / ellipse / text boxes with positive size
  const x = Math.min(s.x, s.x + s.w), y = Math.min(s.y, s.y + s.h);
  return { x, y, w: Math.abs(s.w), h: Math.abs(s.h) };
};

function bbox(s) {
  if (s.type === "line" || s.type === "arrow") {
    return { x: Math.min(s.x1, s.x2), y: Math.min(s.y1, s.y2), w: Math.abs(s.x2 - s.x1), h: Math.abs(s.y2 - s.y1) };
  }
  if (s.type === "pen") {
    const xs = s.pts.map((p) => p[0]), ys = s.pts.map((p) => p[1]);
    const x = Math.min(...xs), y = Math.min(...ys);
    return { x, y, w: Math.max(...xs) - x, h: Math.max(...ys) - y };
  }
  if (s.type === "text") {
    const lines = (s.text || "").split("\n");
    const size = s.size || FONT;
    const w = Math.max(...lines.map((l) => l.length)) * size * 0.56;
    return { x: s.x, y: s.y, w: Math.max(w, size), h: lines.length * size * 1.3 };
  }
  return norm(s);
}

/** Draws one shape into `g` (visible elements only). */
function drawShape(g, s) {
  const k = `k-${s.color}`;
  const common = { "stroke-width": s.width, "stroke-linecap": "round", "stroke-linejoin": "round" };
  switch (s.type) {
    case "rect": {
      const b = norm(s);
      el("rect", { x: b.x, y: b.y, width: b.w, height: b.h, rx: Math.min(8, b.w / 4, b.h / 4), class: `${k} ${s.fill ? "f-" + s.color : "nf"}`, ...common }, g);
      break;
    }
    case "ellipse": {
      const b = norm(s);
      el("ellipse", { cx: b.x + b.w / 2, cy: b.y + b.h / 2, rx: b.w / 2, ry: b.h / 2, class: `${k} ${s.fill ? "f-" + s.color : "nf"}`, ...common }, g);
      break;
    }
    case "line":
      el("path", { d: `M${s.x1} ${s.y1}L${s.x2} ${s.y2}`, class: `${k} nf`, ...common }, g);
      break;
    case "arrow":
      el("path", { d: `M${s.x1} ${s.y1}L${s.x2} ${s.y2}`, class: `${k} nf`, ...common }, g);
      el("path", { d: arrowHead(s), class: `${k} nf`, ...common }, g);
      break;
    case "pen":
      el("path", { d: penPath(s.pts), class: `${k} nf`, ...common }, g);
      break;
    case "text": {
      const size = s.size || FONT;
      const t = el("text", { x: s.x, y: s.y + size, class: `t-${s.color}`, "font-size": size }, g);
      (s.text || "").split("\n").forEach((line, i) => {
        const ts = el("tspan", { x: s.x, dy: i ? size * 1.3 : 0 }, t);
        ts.textContent = line || " ";
      });
      break;
    }
  }
}

function sceneBounds(shapes) {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const s of shapes) {
    const b = bbox(s), pad = (s.width || 2) + 2;
    x0 = Math.min(x0, b.x - pad); y0 = Math.min(y0, b.y - pad);
    x1 = Math.max(x1, b.x + b.w + pad); y1 = Math.max(y1, b.y + b.h + pad);
  }
  const m = 12;
  return { x: Math.floor(x0 - m), y: Math.floor(y0 - m), w: Math.ceil(x1 - x0 + 2 * m), h: Math.ceil(y1 - y0 + 2 * m) };
}

/** The SVG file for a scene. */
export function toSvg(scene) {
  const b = sceneBounds(scene.shapes);
  const svg = el("svg", { xmlns: NS, viewBox: `${b.x} ${b.y} ${b.w} ${b.h}`, width: b.w, height: b.h, class: "notas-drawing" });
  const meta = el("metadata", {}, svg);
  const nd = document.createElementNS(META_NS, "notas-drawing");
  nd.setAttribute("version", "1");
  nd.textContent = b64(JSON.stringify({ version: 1, shapes: scene.shapes }));
  meta.appendChild(nd);
  el("style", {}, svg).textContent = STANDALONE_STYLE;
  for (const s of scene.shapes) drawShape(el("g", {}, svg), s);
  return '<?xml version="1.0" encoding="UTF-8"?>\n' + new XMLSerializer().serializeToString(svg);
}

/** A sanitized inline <svg> for a drawing file (no scripts, handlers or external refs). */
export function inlineSvg(svgText) {
  const doc = new DOMParser().parseFromString(svgText, "image/svg+xml");
  const svg = doc.documentElement;
  if (!svg || svg.nodeName !== "svg" || doc.querySelector("parsererror")) return null;
  for (const bad of svg.querySelectorAll("script, foreignObject, iframe, image, use, a")) bad.remove();
  for (const n of svg.querySelectorAll("*")) {
    for (const a of [...n.attributes]) if (/^on/i.test(a.name) || /href$/i.test(a.name)) n.removeAttribute(a.name);
  }
  // Inside Notas the theme supplies the colors.
  for (const st of svg.querySelectorAll("style")) st.remove();
  svg.removeAttribute("width"); svg.removeAttribute("height");
  return document.importNode(svg, true);
}

// ---- editor overlay ----------------------------------------------------------------------

let open = null; // the running board, one at a time

/**
 * Opens the board. `scene` to edit an existing drawing (null for a new one); `onSave(svg)`
 * gets the file text; `onClose()` runs on save or cancel.
 */
export function openBoard({ scene, lang, onSave, onClose }) {
  if (open) open.close(false);
  const T = L[lang] || L.es, CN = COLOR_NAMES[lang] || COLOR_NAMES.es;
  let shapes = scene ? JSON.parse(JSON.stringify(scene.shapes)) : [];
  const undo = [], redo = [];
  let tool = "pen", color = "ink", width = "m", fill = false;
  let selected = null; // shape id
  let dirty = false;
  let view = { x: 0, y: 0, z: 1 };
  let nextId = shapes.reduce((m, s) => Math.max(m, s.id || 0), 0) + 1;
  shapes.forEach((s) => { if (!s.id) s.id = nextId++; });

  const root = document.createElement("div");
  root.className = "nd-overlay";
  root.setAttribute("role", "dialog");
  root.setAttribute("aria-label", T.title);
  root.innerHTML = `
    <div class="nd-bar">
      <div class="nd-group nd-tools"></div>
      <span class="nd-sep"></span>
      <div class="nd-group nd-colors" role="radiogroup" aria-label="${T.color}"></div>
      <span class="nd-sep"></span>
      <div class="nd-group nd-widths" role="radiogroup" aria-label="${T.width}"></div>
      <button type="button" class="nd-btn nd-fill" aria-pressed="false" title="${T.fill}"><svg viewBox="0 0 24 24" aria-hidden="true"><rect x="5" y="5" width="14" height="14" rx="3"/></svg><span>${T.fill}</span></button>
      <span class="nd-sep"></span>
      <div class="nd-group">
        <button type="button" class="nd-btn" data-act="undo" title="${T.undo}">${icon("undo")}</button>
        <button type="button" class="nd-btn" data-act="redo" title="${T.redo}">${icon("redo")}</button>
        <button type="button" class="nd-btn" data-act="del" title="${T.del}">${icon("del")}</button>
      </div>
      <span class="nd-grow"></span>
      <button type="button" class="nd-text-btn" data-act="cancel">${T.cancel}</button>
      <button type="button" class="nd-text-btn nd-primary" data-act="save">${T.save}</button>
    </div>
    <div class="nd-stage"><svg class="nd-canvas notas-drawing" xmlns="${NS}"><g class="nd-world"><g class="nd-shapes"></g><g class="nd-sel"></g></g></svg></div>
    <div class="nd-hint">${T.hint}</div>`;
  document.body.appendChild(root);
  const prevFocus = document.activeElement;

  const tools = root.querySelector(".nd-tools");
  for (const t of ["select", "pen", "rect", "ellipse", "line", "arrow", "text"]) {
    const b = document.createElement("button");
    b.type = "button"; b.className = "nd-btn"; b.dataset.tool = t; b.title = T[t];
    b.setAttribute("aria-label", T[t]); b.innerHTML = icon(t);
    tools.appendChild(b);
  }
  const colors = root.querySelector(".nd-colors");
  for (const c of COLORS) {
    const b = document.createElement("button");
    b.type = "button"; b.className = "nd-swatch"; b.dataset.color = c; b.title = CN[c];
    b.setAttribute("role", "radio"); b.setAttribute("aria-label", CN[c]);
    b.innerHTML = `<span class="nd-dot t-${c}"></span>`;
    colors.appendChild(b);
  }
  const widths = root.querySelector(".nd-widths");
  for (const w of Object.keys(WIDTHS)) {
    const b = document.createElement("button");
    b.type = "button"; b.className = "nd-btn"; b.dataset.width = w; b.title = `${T.width} ${w.toUpperCase()}`;
    b.setAttribute("role", "radio"); b.setAttribute("aria-label", b.title);
    b.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h14" style="stroke-width:${WIDTHS[w] + 0.5}"/></svg>`;
    widths.appendChild(b);
  }

  const canvas = root.querySelector(".nd-canvas");
  const world = root.querySelector(".nd-world");
  const layer = root.querySelector(".nd-shapes");
  const selLayer = root.querySelector(".nd-sel");
  const stage = root.querySelector(".nd-stage");

  const byId = (id) => shapes.find((s) => s.id === id);
  const snapshot = () => { undo.push(JSON.stringify(shapes)); if (undo.length > 200) undo.shift(); redo.length = 0; dirty = true; };
  const applyView = () => world.setAttribute("transform", `translate(${view.x} ${view.y}) scale(${view.z})`);
  const toWorld = (e) => {
    const r = canvas.getBoundingClientRect();
    return [(e.clientX - r.left - view.x) / view.z, (e.clientY - r.top - view.y) / view.z];
  };

  function render() {
    layer.replaceChildren();
    for (const s of shapes) {
      const g = el("g", { "data-id": s.id }, layer);
      drawShape(g, s);
      // Wide invisible hit area so thin lines are easy to grab.
      const b = bbox(s);
      if (s.type === "line" || s.type === "arrow") el("path", { d: `M${s.x1} ${s.y1}L${s.x2} ${s.y2}`, class: "nd-hit", "stroke-width": 14 }, g);
      else if (s.type === "pen") el("path", { d: penPath(s.pts), class: "nd-hit", "stroke-width": 14 }, g);
      else el("rect", { x: b.x - 4, y: b.y - 4, width: b.w + 8, height: b.h + 8, class: "nd-hit nd-hit-box" }, g);
    }
    renderSel();
    refreshBar();
  }

  function handlesOf(s) {
    if (s.type === "line" || s.type === "arrow") return [["p1", s.x1, s.y1], ["p2", s.x2, s.y2]];
    const b = bbox(s);
    return [["nw", b.x, b.y], ["ne", b.x + b.w, b.y], ["sw", b.x, b.y + b.h], ["se", b.x + b.w, b.y + b.h]];
  }
  function renderSel() {
    selLayer.replaceChildren();
    const s = selected != null && byId(selected);
    if (!s) return;
    const b = bbox(s), pad = 6 / view.z;
    el("rect", { x: b.x - pad, y: b.y - pad, width: b.w + 2 * pad, height: b.h + 2 * pad, class: "nd-selbox", "stroke-width": 1 / view.z }, selLayer);
    if (s.type === "text") return;
    for (const [h, x, y] of handlesOf(s)) {
      const r = 5 / view.z;
      el("rect", { x: x - r, y: y - r, width: 2 * r, height: 2 * r, rx: r / 2, class: "nd-handle", "data-handle": h, "stroke-width": 1.5 / view.z }, selLayer);
    }
  }

  function refreshBar() {
    for (const b of tools.children) b.setAttribute("aria-pressed", String(b.dataset.tool === tool));
    for (const b of colors.children) b.setAttribute("aria-checked", String(b.dataset.color === color));
    for (const b of widths.children) b.setAttribute("aria-checked", String(b.dataset.width === width));
    root.querySelector(".nd-fill").setAttribute("aria-pressed", String(fill));
    root.querySelector('[data-act="undo"]').disabled = !undo.length;
    root.querySelector('[data-act="redo"]').disabled = !redo.length;
    root.querySelector('[data-act="del"]').disabled = selected == null;
    stage.dataset.tool = tool;
  }

  // Style buttons also restyle the selected shape.
  const restyle = (patch) => {
    const s = selected != null && byId(selected);
    if (!s) return;
    snapshot();
    Object.assign(s, patch);
    render();
  };
  root.addEventListener("click", (e) => {
    const b = e.target.closest("button");
    if (!b || !root.contains(b)) return;
    if (b.dataset.tool) { tool = b.dataset.tool; if (tool !== "select") selected = null; render(); }
    else if (b.dataset.color) { color = b.dataset.color; restyle({ color }); refreshBar(); }
    else if (b.dataset.width) { width = b.dataset.width; restyle({ width: WIDTHS[width] }); refreshBar(); }
    else if (b.classList.contains("nd-fill")) { fill = !fill; restyle({ fill }); refreshBar(); }
    else if (b.dataset.act === "undo") doUndo();
    else if (b.dataset.act === "redo") doRedo();
    else if (b.dataset.act === "del") deleteSel();
    else if (b.dataset.act === "cancel") cancel();
    else if (b.dataset.act === "save") save();
  });

  function doUndo() { if (!undo.length) return; redo.push(JSON.stringify(shapes)); shapes = JSON.parse(undo.pop()); selected = null; dirty = true; render(); }
  function doRedo() { if (!redo.length) return; undo.push(JSON.stringify(shapes)); shapes = JSON.parse(redo.pop()); selected = null; dirty = true; render(); }
  function deleteSel() { if (selected == null) return; snapshot(); shapes = shapes.filter((s) => s.id !== selected); selected = null; render(); }

  // ---- pointer -------------------------------------------------------------------------
  let drag = null;
  canvas.addEventListener("pointerdown", (e) => {
    if (editingText) commitText();
    if (e.button === 1 || (e.button === 0 && spaceDown)) {
      drag = { kind: "pan", sx: e.clientX, sy: e.clientY, vx: view.x, vy: view.y };
      canvas.setPointerCapture(e.pointerId);
      return;
    }
    if (e.button !== 0) return;
    const [x, y] = toWorld(e);
    canvas.setPointerCapture(e.pointerId);
    const handle = e.target.closest && e.target.closest("[data-handle]");
    if (handle && selected != null) {
      snapshot();
      drag = { kind: "handle", h: handle.dataset.handle, orig: JSON.parse(JSON.stringify(byId(selected))), x, y };
      return;
    }
    if (tool === "select") {
      const g = e.target.closest && e.target.closest("[data-id]");
      if (g) {
        selected = +g.dataset.id;
        snapshot();
        drag = { kind: "move", x, y, orig: JSON.parse(JSON.stringify(byId(selected))), moved: false };
      } else selected = null;
      render();
      return;
    }
    if (tool === "text") { startText(x, y, null); return; }
    snapshot();
    const base = { id: nextId++, color, width: WIDTHS[width], fill };
    let s;
    if (tool === "pen") s = { ...base, type: "pen", pts: [[+x.toFixed(1), +y.toFixed(1)]] };
    else if (tool === "line" || tool === "arrow") s = { ...base, type: tool, x1: x, y1: y, x2: x, y2: y };
    else s = { ...base, type: tool, x, y, w: 0, h: 0 };
    shapes.push(s);
    drag = { kind: "create", s, x, y };
    render();
  });
  canvas.addEventListener("pointermove", (e) => {
    if (!drag) return;
    if (drag.kind === "pan") {
      view.x = drag.vx + e.clientX - drag.sx; view.y = drag.vy + e.clientY - drag.sy;
      applyView(); return;
    }
    const [x, y] = toWorld(e);
    if (drag.kind === "create") {
      const s = drag.s;
      if (s.type === "pen") {
        const last = s.pts[s.pts.length - 1];
        if (Math.hypot(x - last[0], y - last[1]) >= 1.5 / view.z) s.pts.push([+x.toFixed(1), +y.toFixed(1)]);
      } else if (s.type === "line" || s.type === "arrow") {
        let [x2, y2] = [x, y];
        if (e.shiftKey) { // snap to 45°
          const a = Math.round(Math.atan2(y - s.y1, x - s.x1) / (Math.PI / 4)) * (Math.PI / 4);
          const d = Math.hypot(x - s.x1, y - s.y1);
          x2 = s.x1 + d * Math.cos(a); y2 = s.y1 + d * Math.sin(a);
        }
        s.x2 = x2; s.y2 = y2;
      } else {
        let w = x - drag.x, h = y - drag.y;
        if (e.shiftKey) { const m = Math.max(Math.abs(w), Math.abs(h)); w = Math.sign(w || 1) * m; h = Math.sign(h || 1) * m; }
        s.w = w; s.h = h;
      }
      render();
    } else if (drag.kind === "move") {
      const dx = x - drag.x, dy = y - drag.y, o = drag.orig, s = byId(selected);
      drag.moved = true;
      if (s.type === "line" || s.type === "arrow") Object.assign(s, { x1: o.x1 + dx, y1: o.y1 + dy, x2: o.x2 + dx, y2: o.y2 + dy });
      else if (s.type === "pen") s.pts = o.pts.map((p) => [+(p[0] + dx).toFixed(1), +(p[1] + dy).toFixed(1)]);
      else Object.assign(s, { x: o.x + dx, y: o.y + dy });
      render();
    } else if (drag.kind === "handle") {
      resizeTo(byId(selected), drag.orig, drag.h, x, y);
      render();
    }
  });
  const endDrag = () => {
    if (!drag) return;
    if (drag.kind === "create") {
      const s = drag.s, b = bbox(s);
      // A click without dragging draws nothing (except a pen dot).
      if (s.type !== "pen" && b.w < 2 && b.h < 2) { shapes = shapes.filter((x) => x !== s); undo.pop(); }
      else if (s.type === "rect" || s.type === "ellipse") Object.assign(s, norm(s));
    }
    if (drag.kind === "move" && !drag.moved) undo.pop();
    if (drag.kind === "handle") { const s = byId(selected); if (s && (s.type === "rect" || s.type === "ellipse")) Object.assign(s, norm(s)); }
    drag = null;
    render();
  };
  canvas.addEventListener("pointerup", endDrag);
  canvas.addEventListener("pointercancel", endDrag);
  canvas.addEventListener("dblclick", (e) => {
    const g = e.target.closest && e.target.closest("[data-id]");
    const s = g && byId(+g.dataset.id);
    if (s && s.type === "text") startText(s.x, s.y, s);
  });

  function resizeTo(s, o, h, x, y) {
    if (h === "p1") { s.x1 = x; s.y1 = y; return; }
    if (h === "p2") { s.x2 = x; s.y2 = y; return; }
    const b = bbox(o);
    let x0 = b.x, y0 = b.y, x1 = b.x + b.w, y1 = b.y + b.h;
    if (h.includes("w")) x0 = x; else x1 = x;
    if (h.includes("n")) y0 = y; else y1 = y;
    if (s.type === "pen") {
      const sx = (x1 - x0) / (b.w || 1), sy = (y1 - y0) / (b.h || 1);
      s.pts = o.pts.map((p) => [+(x0 + (p[0] - b.x) * sx).toFixed(1), +(y0 + (p[1] - b.y) * sy).toFixed(1)]);
    } else Object.assign(s, { x: x0, y: y0, w: x1 - x0, h: y1 - y0 });
  }

  // Wheel pans, Ctrl+wheel zooms around the pointer.
  canvas.addEventListener("wheel", (e) => {
    e.preventDefault();
    if (e.ctrlKey || e.metaKey) {
      const r = canvas.getBoundingClientRect();
      const px = e.clientX - r.left, py = e.clientY - r.top;
      const z = Math.min(4, Math.max(0.25, view.z * Math.exp(-e.deltaY * 0.0015)));
      view.x = px - (px - view.x) * (z / view.z); view.y = py - (py - view.y) * (z / view.z); view.z = z;
      renderSel();
    } else { view.x -= e.deltaX; view.y -= e.deltaY; }
    applyView();
  }, { passive: false });

  // ---- text ----------------------------------------------------------------------------
  let editingText = null; // {ta, shape|null, x, y}
  function startText(x, y, shape) {
    const ta = document.createElement("textarea");
    ta.className = "nd-textedit";
    ta.value = shape ? shape.text : "";
    ta.setAttribute("aria-label", T.text);
    const size = (shape && shape.size) || FONT;
    const r = canvas.getBoundingClientRect(), sr = stage.getBoundingClientRect();
    ta.style.left = (r.left - sr.left + view.x + x * view.z) + "px";
    ta.style.top = (r.top - sr.top + view.y + y * view.z) + "px";
    ta.style.fontSize = size * view.z + "px";
    ta.dataset.color = shape ? shape.color : color;
    stage.appendChild(ta);
    if (shape) { shape.hidden = true; layer.querySelector(`[data-id="${shape.id}"]`)?.setAttribute("visibility", "hidden"); }
    editingText = { ta, shape, x, y };
    const grow = () => { ta.style.height = "auto"; ta.style.height = ta.scrollHeight + "px"; ta.style.width = Math.max(60, ta.value.split("\n").reduce((m, l) => Math.max(m, l.length), 1) * size * view.z * 0.6 + 24) + "px"; };
    ta.addEventListener("input", grow);
    ta.addEventListener("keydown", (e) => {
      if (e.key === "Escape" || (e.key === "Enter" && (e.ctrlKey || e.metaKey))) { e.preventDefault(); e.stopPropagation(); commitText(); }
    });
    ta.addEventListener("blur", () => setTimeout(() => editingText && editingText.ta === ta && commitText(), 0));
    grow();
    setTimeout(() => ta.focus(), 0);
  }
  function commitText() {
    const { ta, shape, x, y } = editingText;
    editingText = null;
    const text = ta.value.replace(/\s+$/, "");
    ta.remove();
    if (shape) {
      delete shape.hidden;
      if (text !== shape.text) { snapshot(); if (text) shape.text = text; else shapes = shapes.filter((s) => s !== shape); }
    } else if (text) {
      snapshot();
      shapes.push({ id: nextId++, type: "text", x, y, text, color, size: FONT, width: WIDTHS[width] });
    }
    render();
  }

  // ---- keys ----------------------------------------------------------------------------
  let spaceDown = false;
  const KEYS = { v: "select", p: "pen", r: "rect", o: "ellipse", l: "line", a: "arrow", t: "text" };
  const onKey = (e) => {
    if (editingText) return;
    const mod = e.ctrlKey || e.metaKey;
    e.stopPropagation();
    if (e.key === "Escape") { e.preventDefault(); if (selected != null) { selected = null; render(); } else cancel(); }
    else if (mod && (e.key === "Enter" || e.key.toLowerCase() === "s")) { e.preventDefault(); save(); }
    else if (mod && e.key.toLowerCase() === "z" && !e.shiftKey) { e.preventDefault(); doUndo(); }
    else if (mod && (e.key.toLowerCase() === "y" || (e.key.toLowerCase() === "z" && e.shiftKey))) { e.preventDefault(); doRedo(); }
    else if (e.key === "Delete" || e.key === "Backspace") { e.preventDefault(); deleteSel(); }
    else if (e.key === " ") { e.preventDefault(); spaceDown = true; stage.classList.add("is-panning"); }
    else if (!mod && !e.altKey && KEYS[e.key.toLowerCase()]) { tool = KEYS[e.key.toLowerCase()]; if (tool !== "select") selected = null; render(); }
  };
  const onKeyUp = (e) => { if (e.key === " ") { spaceDown = false; stage.classList.remove("is-panning"); } };
  window.addEventListener("keydown", onKey, true);
  window.addEventListener("keyup", onKeyUp, true);

  // ---- open / close --------------------------------------------------------------------
  function close(saved) {
    window.removeEventListener("keydown", onKey, true);
    window.removeEventListener("keyup", onKeyUp, true);
    root.remove();
    open = null;
    try { onClose && onClose(saved); } catch (e) { console.error(e); }
    if (prevFocus && prevFocus.focus) prevFocus.focus();
  }
  function cancel() {
    if (editingText) commitText();
    if (dirty && !window.confirm(T.discard)) return;
    close(false);
  }
  function save() {
    if (editingText) commitText();
    const out = shapes.filter((s) => !(s.type === "text" && !s.text));
    if (!out.length) { flash(T.empty); return; }
    onSave(toSvg({ shapes: out }));
    close(true);
  }
  function flash(msg) {
    const h = root.querySelector(".nd-hint");
    h.textContent = msg; h.classList.add("is-alert");
    setTimeout(() => { h.textContent = T.hint; h.classList.remove("is-alert"); }, 1800);
  }

  // Center an existing drawing in view.
  if (shapes.length) {
    const b = sceneBounds(shapes), r = stage.getBoundingClientRect();
    const z = Math.min(1.5, Math.max(0.3, Math.min((r.width - 80) / b.w, (r.height - 80) / b.h)));
    view.z = z; view.x = r.width / 2 - (b.x + b.w / 2) * z; view.y = r.height / 2 - (b.y + b.h / 2) * z;
  } else {
    view.x = 0; view.y = 0;
  }
  applyView();
  render();
  canvas.setAttribute("tabindex", "-1");
  canvas.focus();
  open = { close };
  return open;
}
