// Viewer of the documents attached to a note, beside the editor. Each kind lives in its own file
// (`pdf.js`, `word.js`), loaded the first time it is needed; spreadsheets arrive as rows from Rust.
import { el, icon, iconBtn, t, setLang, load, outside } from "./ui.js";
import { openSheet } from "./sheet.js";

const BASE = new URL("./", import.meta.url).href;
const css = el("link", { rel: "stylesheet", href: BASE + "docview.css" });
const cssReady = new Promise((r) => { css.onload = css.onerror = r; });
document.head.append(css);

// Where each document was left, so opening it again goes on from there.
const PLACES = "notas.docs.places", WIDTH = "notas.docs.width";
const stored = (key, d) => { try { return JSON.parse(localStorage.getItem(key)) ?? d; } catch { return d; } };
const store = (key, v) => { try { localStorage.setItem(key, JSON.stringify(v)); } catch { /* private storage off */ } };
function remember(key, page) {
  const all = stored(PLACES, {});
  delete all[key];
  all[key] = page;
  const keys = Object.keys(all);
  for (const k of keys.slice(0, Math.max(0, keys.length - 200))) delete all[k];
  store(PLACES, all);
}

let view = null, turn = 0;

export function close() {
  turn++;
  try { view?.destroy?.(); } catch (e) { console.error(e); }
  view = null;
}

// doc: { url, key, kind, page (0 = where it was left) }; send(event) talks to the app.
export async function open(host, doc, lang, send) {
  if (view && view.key === doc.key && host.contains(view.root)) {
    if (doc.page) view.goto?.(doc.page);
    return;
  }
  close();
  const mine = turn;
  setLang(lang);
  await cssReady;
  if (mine !== turn) return;

  const body = el("div", { class: "dv-body" });
  const status = el("div", { class: "dv-status", role: "status" }, t("loading"));
  const nav = el("div", { class: "dv-group" });
  const zoomLabel = el("button", { type: "button", class: "dv-zoom", title: t("fit"), "aria-label": t("fit"), onclick: () => view?.fit?.() }, "100 %");
  const cite = el("button", { type: "button", class: "dv-cite", title: t(doc.kind === "pdf" ? "citePdf" : "citeDoc"),
    onmousedown: (e) => e.preventDefault(), // keeps the selection
    onclick: () => { const q = view?.quote?.() || {}; send({ ev: "cite", text: q.text || "", page: q.page || 0 }); } },
    icon("cite"), el("span", {}, t("cite")));
  const bar = el("div", { class: "dv-bar", role: "toolbar", "aria-label": doc.name }, nav,
    el("div", { class: "dv-group" }, iconBtn("out", t("zoomOut"), () => view?.zoom?.(-1)), zoomLabel, iconBtn("in", t("zoomIn"), () => view?.zoom?.(1))),
    el("span", { class: "dv-space" }), cite);
  const root = el("div", { class: "dv" }, bar, body, status);
  host.replaceChildren(root);
  bar.inert = true;

  // Links of the document open in the browser, never in the app's window.
  const onLink = (e) => {
    const a = e.composedPath().find((n) => n.tagName === "A");
    const href = a?.getAttribute("href");
    if (!a || href?.startsWith("#")) return;
    e.preventDefault();
    if (outside(href)) send({ ev: "url", text: href });
  };
  body.addEventListener("click", onLink, true);
  body.addEventListener("auxclick", onLink, true);
  root.addEventListener("keydown", (e) => {
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    const act = { f: () => view?.find?.(), "+": () => view?.zoom?.(1), "=": () => view?.zoom?.(1), "-": () => view?.zoom?.(-1), 0: () => view?.fit?.() }[e.key.toLowerCase()];
    if (act) { e.preventDefault(); act(); }
  });

  const ctx = {
    root, bar, body, nav, base: BASE, status,
    page: doc.page || stored(PLACES, {})[doc.key] || 1,
    onZoom: (z) => { zoomLabel.textContent = `${Math.round(z * 100)} %`; },
    onPage: (p) => remember(doc.key, p),
    alive: () => mine === turn,
  };
  try {
    let v;
    if (doc.kind === "pdf") v = await (await import(BASE + "pdf.js")).openPdf(ctx, await load(doc.url, "arrayBuffer"));
    else if (doc.kind === "word") v = await (await import(BASE + "word.js")).openWord(ctx, await load(doc.url, "arrayBuffer"));
    else v = await openSheet(ctx, doc.url);
    if (mine !== turn) { v?.destroy?.(); return; }
    view = { ...v, key: doc.key, root };
    status.textContent = "";
    bar.inert = false;
  } catch (e) {
    if (mine !== turn) return;
    console.error(e);
    send({ ev: "error", text: String(e?.message || e) });
    const gone = e?.status === 404;
    status.replaceChildren(el("strong", {}, t(gone ? "missing" : "failed")));
    body.replaceChildren();
    if (!gone) status.append(el("p", {}, t("failedHint")), el("button", { type: "button", class: "btn", onclick: () => send({ ev: "external" }) }, t("external")));
  }
}

// The divider between the note and the document: drag, or arrow keys.
export function splitter(handle, app, lang) {
  setLang(lang);
  handle.setAttribute("aria-label", t("resize"));
  const apply = (pct) => {
    pct = Math.min(70, Math.max(25, pct));
    app.style.setProperty("--doc-w", pct + "%");
    handle.setAttribute("aria-valuenow", Math.round(pct));
    return pct;
  };
  let pct = apply(+stored(WIDTH, 45) || 45);
  handle.addEventListener("pointerdown", (e) => {
    e.preventDefault();
    handle.setPointerCapture(e.pointerId);
    app.classList.add("is-resizing");
    const move = (ev) => { const r = app.getBoundingClientRect(); pct = apply(((r.right - ev.clientX) / r.width) * 100); };
    const end = () => {
      handle.removeEventListener("pointermove", move);
      app.classList.remove("is-resizing");
      store(WIDTH, pct);
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("lostpointercapture", end, { once: true });
  });
  handle.addEventListener("keydown", (e) => {
    const d = { ArrowLeft: 2, ArrowRight: -2 }[e.key];
    if (!d) return;
    e.preventDefault();
    pct = apply(pct + d);
    store(WIDTH, pct);
  });
}
