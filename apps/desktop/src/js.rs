//! JavaScript run inside the webview through `document::eval` channels.

/// Long-lived editor channel: mounts NotasEditor into `#editor-host`, forwards its events with
/// `dioxus.send` and applies commands received with `dioxus.recv`.
pub const EDITOR_BRIDGE: &str = r##"
const ID = "editor-host";
const wait = () => new Promise((r) => setTimeout(r, 16));
while (!window.NotasEditor || !document.getElementById(ID)) await wait();
const E = window.NotasEditor;
E.resolveMedia = (name) => "/attachment/" + encodeURIComponent(String(name).split("|")[0].split("#")[0].trim());
const init = await dioxus.recv();
E.mount(ID, init);
let timer = null;
const sendChange = () => { timer = null; dioxus.send({ ev: "change", value: E.get(ID) }); };
const flush = () => { if (timer) { clearTimeout(timer); } sendChange(); };
E.onChange(ID, () => { if (timer) clearTimeout(timer); timer = setTimeout(sendChange, 60); });
E.onPaste(ID, (p) => dioxus.send({ ev: "paste", name: p.name, orig: p.orig || "", data: p.dataUrl }));
E.onDocFile(ID, (d) => dioxus.send({ ev: "docfile", name: d.name, data: d.dataUrl }));
E.resolveDocInfo = (name) => "/docdata/" + encodeURIComponent(String(name).split("|")[0].split("#")[0].trim()) + "?info";
E.onLink(ID, (l) => dioxus.send({ ev: "link", kind: l.kind, target: l.target }));
E.onBoard(ID, (on) => dioxus.send({ ev: "board", value: on ? "open" : "closed" }));
E.onDrawing(ID, (d) => dioxus.send({ ev: "drawing", name: d.name, data: d.svg }));
const mod = /Mac|iPhone|iPad/.test(navigator.platform) ? { metaKey: true } : { ctrlKey: true };
dioxus.send({ ev: "ready" });
for (;;) {
  const m = await dioxus.recv();
  try {
    switch (m.op) {
      case "set": E.set(ID, m.text); if (m.start) E.setCursor(ID, "start"); break;
      case "reload": E.reload(ID, m.text); break;
      case "margin": E.setMargin(ID, "margin-host", m.items); break;
      case "focus": E.focus(ID); break;
      case "ghost": E.ghost(ID, m.text); break;
      case "commit": E.commit(ID, m.text); break;
      case "insert": E.insert(ID, m.text); break;
      case "gotoLine": E.gotoLine(ID, m.line); break;
      case "table": E.insertTable(ID); break;
      case "draw": E.openDraw(ID, null, null); break;
      case "media": E.addMedia(ID, m.name, m.url, m.text, m.anchor); break;
      case "voiceAnchor": E.voiceAnchor(ID, m.on); break;
      case "register": E.registerMedia(m.name, m.url); break;
      case "replaceAll": E.set(ID, m.text); flush(); break;
      case "replaceDoc": E.replaceDoc(ID, m.text); flush(); break;
      case "replaceSel": E.replaceSelection(ID, m.text); break;
      case "appendEnd": {
        E.setCursor(ID, "end");
        const cur = E.get(ID);
        const sep = cur.length === 0 ? "" : cur.endsWith("\n\n") ? "" : cur.endsWith("\n") ? "\n" : "\n\n";
        E.insert(ID, sep + m.text);
        break;
      }
      case "task": {
        E.focus(ID);
        const el = document.querySelector("#" + ID + " .cm-content");
        if (el) el.dispatchEvent(new KeyboardEvent("keydown", { key: "l", code: "KeyL", bubbles: true, cancelable: true, ...mod }));
        break;
      }
      case "replaceText": if (E.replaceText(ID, m.from, m.to)) flush(); break;
      case "notes": E.setNotes(m.list); break;
      case "placeholder": E.setPlaceholder(ID, m.text); break;
      case "readonly": E.setReadOnly(ID, m.on); break;
      case "get": if (timer) { clearTimeout(timer); timer = null; } dioxus.send({ ev: "reply", id: m.id, text: E.get(ID) }); break;
      case "word": dioxus.send({ ev: "reply", id: m.id, text: E.word(ID) }); break;
      case "sel": dioxus.send({ ev: "reply", id: m.id, text: E.selection(ID) }); break;
    }
  } catch (e) {
    dioxus.send({ ev: "error", msg: String((e && e.stack) || e) });
  }
}
"##;

/// Document channel (one per open viewer pane): shows what it receives in `#doc-host` and
/// forwards what the viewer asks for.
pub const DOC_BRIDGE: &str = r##"
const send = (m) => dioxus.send({ text: "", page: 0, ...m });
let V = null;
try {
  V = window.NotasDoc = await import(new URL("/docview/docview.js", location.href).href);
  V.splitter(document.getElementById("doc-split"), document.querySelector(".app"), document.documentElement.lang);
} catch (e) {
  document.getElementById("doc-host").textContent = String(e);
  send({ ev: "error", text: "viewer: " + String(e) });
}
while (V) {
  const d = await dioxus.recv();
  const host = document.getElementById("doc-host");
  if (host) V.open(host, d, d.lang, send);
}
"##;

/// Shell channel: global keyboard shortcuts (capture phase, before CodeMirror), theme
/// attributes, focusing fields and the clipboard.
pub const SHELL: &str = r##"
const isMac = /Mac|iPhone|iPad/.test(navigator.platform);
const COMBOS = new Set(["Mod+N", "Mod+Enter", "Mod+F", "Mod+J", "Mod+Shift+Space", "Mod+Shift+T",
  "Escape", "Alt+1", "Alt+2", "Alt+3", "Alt+4", "Mod+,", "Mod+\\", "Mod+O", "Mod+P", "Mod+Shift+N", "Mod+Shift+R", "Mod+Shift+D", "Mod+Shift+G"]);
window.addEventListener("keydown", (e) => {
  if (e.isComposing || e.repeat && e.key !== "Escape") return;
  const a = document.activeElement;
  if (a && a.dataset && a.dataset.capture) return;
  if (document.querySelector(".nd-overlay")) return; // the whiteboard has its own keys
  const mod = isMac ? e.metaKey : e.ctrlKey;
  let k = e.key && e.key.length === 1 ? e.key.toUpperCase() : e.key;
  if (e.code === "Space") k = "Space";
  else if (/^Key[A-Z]$/.test(e.code)) k = e.code.slice(3);
  else if (/^Digit\d$/.test(e.code)) k = e.code.slice(5);
  else if (e.code === "Comma") k = ",";
  else if (e.code === "Backslash" || e.code === "IntlBackslash") k = "\\";
  const combo = (mod ? "Mod+" : "") + (e.altKey ? "Alt+" : "") + (e.shiftKey ? "Shift+" : "") + k;
  if (!COMBOS.has(combo)) return;
  // The open document has its own search.
  if (combo === "Mod+F" && a && a.closest && a.closest(".doc-pane")) return;
  if (combo === "Escape" && a && a.closest && a.closest(".dv-find")) return;
  if (combo === "Escape" && document.querySelector(".cm-tooltip-autocomplete, .cm-panel.cm-search")) return;
  e.preventDefault();
  e.stopPropagation();
  dioxus.send({ ev: "key", combo });
}, true);
// Keyboard use of menus, lists and dialogs (the ARIA authoring practices patterns): arrows move
// inside a menu or the notes list, Tab stays inside a dialog, and closing it gives focus back.
const usable = (el) => !el.disabled && el.offsetParent !== null;
const TOP_SHEET = () => [...document.querySelectorAll('.sheet, [aria-modal="true"]')].pop();
window.addEventListener("keydown", (e) => {
  if (e.isComposing || e.ctrlKey || e.metaKey || e.altKey) return;
  const a = document.activeElement;
  const move = (items, i) => { e.preventDefault(); items[(i + items.length) % items.length].focus(); };
  const dir = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  const menu = document.querySelector('.pop[role="menu"]');
  if (menu && (dir || e.key === "Home" || e.key === "End")) {
    const items = [...menu.querySelectorAll(".pop-item")].filter(usable);
    if (!items.length || (a && a.matches("input") && menu.contains(a) && !dir)) return;
    const i = items.indexOf(a);
    if (e.key === "Home") return move(items, 0);
    if (e.key === "End") return move(items, -1);
    return move(items, i < 0 ? (dir > 0 ? 0 : -1) : i + dir);
  }
  if (e.key === "Tab") {
    const sheet = TOP_SHEET();
    if (!sheet) return;
    const items = [...sheet.querySelectorAll('button, input, select, textarea, a[href], [tabindex="0"]')].filter(usable);
    if (!items.length) return e.preventDefault();
    const i = items.indexOf(a);
    if (i < 0) return move(items, e.shiftKey ? -1 : 0);
    if (e.shiftKey ? i === 0 : i === items.length - 1) move(items, e.shiftKey ? -1 : 0);
    return;
  }
  const row = a && a.closest && a.closest(".list-item, .side-item");
  const search = a && a.matches && a.matches(".search-input");
  if (row && (dir || e.key === "Home" || e.key === "End")) {
    const items = [...row.closest(".list, .side").querySelectorAll(".list-item, .side-item")].filter(usable);
    const i = items.indexOf(row);
    e.preventDefault();
    if (e.key === "Home") items[0].focus();
    else if (e.key === "End") items[items.length - 1].focus();
    else if (i === 0 && dir < 0) { const s = document.querySelector(".list .search-input"); if (s && row.matches(".list-item")) s.focus(); }
    else if (items[i + dir]) items[i + dir].focus();
  } else if (search && dir > 0) {
    const first = document.querySelector(".list-item");
    if (first) { e.preventDefault(); first.focus(); }
  }
});
let before = null, open = false;
document.addEventListener("focusin", (e) => { if (!e.target.closest(".sheet-backdrop, .pop, .palette-backdrop")) before = e.target; });
new MutationObserver(() => {
  const sheet = document.querySelector(".sheet");
  if (sheet && !open) {
    open = true;
    // A sheet that focuses its own control does it on mount; else the sheet itself takes it.
    setTimeout(() => { if (sheet.isConnected && !sheet.contains(document.activeElement)) { sheet.tabIndex = -1; sheet.focus({ preventScroll: true }); } }, 60);
  } else if (!sheet && open) {
    open = false;
    if (document.activeElement === document.body && before && before.isConnected) before.focus({ preventScroll: true });
  }
}).observe(document.getElementById("main") || document.body, { childList: true, subtree: true });
document.addEventListener("contextmenu", (e) => {
  if (!e.target.closest || !e.target.closest("input, textarea, .cm-content")) e.preventDefault();
});
document.addEventListener("dragover", (e) => { if (!e.target.closest || !e.target.closest(".cm-editor")) e.preventDefault(); });
document.addEventListener("drop", (e) => { if (!e.target.closest || !e.target.closest(".cm-editor")) e.preventDefault(); });
for (;;) {
  const m = await dioxus.recv();
  try {
    if (m.op === "theme") {
      const r = document.documentElement;
      r.dataset.theme = m.theme;
      r.dataset.appearance = m.appearance;
      r.dataset.tone = m.tone;
      r.lang = m.lang;
      document.title = "Notas";
      r.style.colorScheme = m.appearance;
    } else if (m.op === "focus") {
      const el = document.querySelector(m.sel);
      if (el) { el.focus(); if (m.select && el.select) el.select(); }
    } else if (m.op === "copy") {
      try { await navigator.clipboard.writeText(m.text); }
      catch (_) {
        const t = document.createElement("textarea");
        t.value = m.text; document.body.appendChild(t); t.select(); document.execCommand("copy"); t.remove();
      }
    }
  } catch (e) { console.error(e); }
}
"##;
