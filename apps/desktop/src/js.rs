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
E.onLink(ID, (l) => dioxus.send({ ev: "link", kind: l.kind, target: l.target }));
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
      case "sel": dioxus.send({ ev: "reply", id: m.id, text: E.selection(ID) }); break;
    }
  } catch (e) {
    dioxus.send({ ev: "error", msg: String((e && e.stack) || e) });
  }
}
"##;

/// Shell channel: global keyboard shortcuts (capture phase, before CodeMirror), theme
/// attributes, focusing fields and the clipboard.
pub const SHELL: &str = r##"
const isMac = /Mac|iPhone|iPad/.test(navigator.platform);
const COMBOS = new Set(["Mod+N", "Mod+Enter", "Mod+F", "Mod+J", "Mod+Shift+Space", "Mod+Shift+T",
  "Escape", "Alt+1", "Alt+2", "Alt+3", "Alt+4", "Mod+,", "Mod+\\", "Mod+O", "Mod+P", "Mod+Shift+N", "Mod+Shift+R", "Mod+Shift+D"]);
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
  if (combo === "Escape" && document.querySelector(".cm-tooltip-autocomplete, .cm-panel.cm-search")) return;
  e.preventDefault();
  e.stopPropagation();
  dioxus.send({ ev: "key", combo });
}, true);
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
      r.lang = m.lang;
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
