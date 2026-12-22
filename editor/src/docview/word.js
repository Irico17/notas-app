// Word (.docx) through docx-preview. The result is cleaned and shown inside a shadow root, so the
// document's styles stay in and the app's stay out.
import { renderAsync } from "docx-preview";
import { el, t, outside } from "./ui.js";

const DROP = "script,iframe,object,embed,link,meta,base,form,frame,frameset,audio,video";
const cleanCss = (s) => s.replace(/@import[^;]*;?/gi, "").replace(/url\(\s*(['"]?)(?!data:|blob:|#)[^)]*\)/gi, "none");
export function clean(root) {
  root.querySelectorAll(DROP).forEach((n) => n.remove());
  for (const n of root.querySelectorAll("*")) {
    for (const a of [...n.attributes]) {
      const name = a.name.toLowerCase();
      const link = name === "href" || name === "xlink:href" || name === "src";
      const fine = n.tagName === "A" ? outside(a.value) || a.value.startsWith("#") : /^(data:image\/|blob:|#)/i.test(a.value);
      if (name.startsWith("on") || name === "srcdoc" || name === "srcset" || (link && !fine)) n.removeAttribute(a.name);
      else if (name === "style" && /url\(|@import/i.test(a.value)) n.setAttribute("style", cleanCss(a.value));
    }
    if (n.tagName === "STYLE") n.textContent = cleanCss(n.textContent);
  }
}

const PAGE_CSS = `
:host { display: block; }
.docx-wrapper { background: none !important; padding: 16px !important; display: flex; flex-flow: column; align-items: center; color: #111; color-scheme: only light; }
.docx-wrapper > section.docx { background: #fff; box-shadow: 0 1px 6px rgb(0 0 0 / .28) !important; margin-bottom: 16px !important; box-sizing: border-box; flex: none; overflow-wrap: break-word; }
a[href] { cursor: pointer; }
::selection { background: rgb(0 90 255 / .28); }`;

export async function openWord(ctx, data) {
  const holder = el("div"), styles = el("div");
  await renderAsync(data, holder, styles, {
    className: "docx", inWrapper: true, breakPages: true, useBase64URL: true, renderAltChunks: false,
    renderComments: false, renderChanges: false, experimental: false, debug: false,
  });
  if (!ctx.alive()) return null;
  clean(holder);
  clean(styles);
  const inner = el("div");
  const scroll = el("div", { class: "dv-scroll", tabindex: "0", role: "region", "aria-label": t("content") }, inner);
  const shadow = inner.attachShadow({ mode: "open" });
  shadow.append(...styles.childNodes, el("style"), holder);
  shadow.querySelector("style:last-of-type").textContent = PAGE_CSS;
  ctx.body.append(scroll);

  let zoom = 1, fitting = true;
  const set = (z) => { zoom = Math.min(4, Math.max(0.25, z)); holder.style.zoom = zoom; ctx.onZoom(zoom); };
  const natural = Math.max(200, ...[...holder.querySelectorAll("section.docx")].slice(0, 20).map((s) => s.offsetWidth)) + 34;
  const fit = () => { fitting = true; if (scroll.clientWidth) set(Math.min(1.6, scroll.clientWidth / natural)); };
  fit();
  const ro = new ResizeObserver(() => { if (fitting) fit(); });
  ro.observe(scroll);
  shadow.addEventListener("click", (e) => {
    const href = e.target.closest?.("a")?.getAttribute("href");
    if (!href?.startsWith("#")) return;
    e.preventDefault();
    if (href.length > 1) shadow.getElementById(href.slice(1))?.scrollIntoView();
  });
  return {
    fit, zoom: (d) => { fitting = false; set(zoom * (d > 0 ? 1.1 : 1 / 1.1)); },
    quote: () => {
      if (shadow.getSelection) return { text: shadow.getSelection()?.toString() || "" };
      // WebKit: selections inside a shadow root are only given as ranges.
      const r = document.getSelection()?.getComposedRanges?.({ shadowRoots: [shadow] })?.[0];
      if (!r || r.collapsed || !shadow.contains(r.startContainer)) return { text: "" };
      const range = document.createRange();
      range.setStart(r.startContainer, r.startOffset);
      range.setEnd(r.endContainer, r.endOffset);
      return { text: range.toString() };
    },
    destroy: () => ro.disconnect(),
  };
}
