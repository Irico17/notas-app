// PDF through Mozilla's PDF.js: pages are drawn as they come into view, with selectable text,
// working links and search. Scripts inside a PDF are never run.
import { getDocument, GlobalWorkerOptions, AnnotationMode, PasswordResponses } from "pdfjs-dist/legacy/build/pdf.mjs";
import { EventBus, PDFFindController, PDFLinkService, PDFViewer, LinkTarget } from "pdfjs-dist/legacy/web/pdf_viewer.mjs";
import { el, iconBtn, t, getLang } from "./ui.js";

// The viewer's own labels (page landmarks), without its translation bundles.
const l10n = {
  getLanguage: getLang, getDirection: () => "ltr", get: async (_, __, fallback) => fallback ?? "",
  translate: async (root) => {
    for (const n of [root, ...root.querySelectorAll("[data-l10n-id]")]) {
      let args = {};
      try { args = JSON.parse(n.dataset.l10nArgs || "{}"); } catch { /* no arguments */ }
      if (args.page) n.setAttribute("aria-label", `${t("page")} ${args.page}`);
    }
  },
  translateOnce: async () => {}, destroy: async () => {}, pause() {}, resume() {},
};

function askPassword(ctx, task) {
  task.onPassword = (reply, reason) => {
    const bad = reason === PasswordResponses.INCORRECT_PASSWORD;
    const input = el("input", { type: "password", class: "input", placeholder: t("passwordPh"), "aria-label": t("passwordPh"), autocomplete: "off" });
    ctx.status.replaceChildren(el("form", { onsubmit: (e) => { e.preventDefault(); ctx.status.textContent = t("loading"); reply(input.value); } },
      el("strong", {}, t("password")), bad ? el("p", { role: "alert" }, t("passwordBad")) : null,
      el("div", { class: "dv-row" }, input, el("button", { type: "submit", class: "btn" }, t("unlock")))));
    input.focus();
  };
}

export async function openPdf(ctx, data) {
  GlobalWorkerOptions.workerSrc = ctx.base + "pdf.worker.js";
  const task = getDocument({
    data, cMapUrl: ctx.base + "cmaps/", cMapPacked: true, standardFontDataUrl: ctx.base + "standard_fonts/",
    wasmUrl: ctx.base + "wasm/", useWorkerFetch: false, enableXfa: false, verbosity: 0,
  });
  askPassword(ctx, task);
  const pdf = await task.promise;
  if (!ctx.alive()) { task.destroy(); return null; }

  const viewer = el("div", { class: "pdfViewer" });
  const container = el("div", { class: "dv-scroll dv-pdf", tabindex: "0", role: "region", "aria-label": t("content") }, viewer);
  ctx.body.append(container);
  const off = new AbortController();
  const eventBus = new EventBus();
  const linkService = new PDFLinkService({ eventBus, externalLinkTarget: LinkTarget.BLANK, ignoreDestinationZoom: true });
  const findController = new PDFFindController({ eventBus, linkService });
  const pv = new PDFViewer({ container, viewer, eventBus, linkService, findController, l10n,
    annotationMode: AnnotationMode.ENABLE, maxCanvasPixels: 2 ** 24, abortSignal: off.signal });
  linkService.setViewer(pv);

  const input = el("input", { class: "dv-page", inputmode: "numeric", "aria-label": t("page"), value: "1" });
  const go = (n) => { if (n >= 1 && n <= pdf.numPages) pv.currentPageNumber = n; input.value = pv.currentPageNumber; };
  input.addEventListener("change", () => go(parseInt(input.value, 10)));
  input.addEventListener("focus", () => input.select());
  input.addEventListener("keydown", (e) => { if (e.key === "Enter") go(parseInt(input.value, 10)); });
  ctx.nav.append(iconBtn("prev", t("prev"), () => pv.previousPage()), iconBtn("next", t("next"), () => pv.nextPage()),
    input, el("span", { class: "dv-of" }, t("of", pdf.numPages)));

  let fitting = true;
  const fit = () => { fitting = true; pv.currentScaleValue = "page-width"; };
  eventBus.on("scalechanging", (e) => ctx.onZoom(e.scale));
  eventBus.on("pagechanging", (e) => { if (document.activeElement !== input) input.value = e.pageNumber; ctx.onPage(e.pageNumber); });
  let started;
  const ready = new Promise((r) => { started = r; });
  eventBus.on("pagesinit", () => { fit(); go(Math.min(ctx.page, pdf.numPages)); started(); });
  let width = 0, wait = 0;
  const ro = new ResizeObserver(() => {
    if (container.clientWidth === width) return;
    width = container.clientWidth;
    clearTimeout(wait);
    wait = setTimeout(() => { if (fitting && width && pv.pagesCount) pv.currentScaleValue = "page-width"; }, 80);
  });
  ro.observe(container);

  // Search
  const q = el("input", { type: "search", class: "input", placeholder: t("findPh"), "aria-label": t("find"), spellcheck: "false" });
  const count = el("span", { class: "dv-count", role: "status" });
  const search = (type, back) => eventBus.dispatch("find", { source: q, type, query: q.value, caseSensitive: false, entireWord: false, highlightAll: true, findPrevious: !!back, matchDiacritics: false });
  const shown = ({ matchesCount: m }) => { count.textContent = !q.value ? "" : m?.total ? t("matches", m.current || 1, m.total) : t("noMatches"); };
  eventBus.on("updatefindmatchescount", shown);
  eventBus.on("updatefindcontrolstate", (e) => { if (e.state !== 3) shown(e); }); // 3: still looking
  const closeFind = () => { row.hidden = true; toggle.setAttribute("aria-expanded", "false"); eventBus.dispatch("findbarclose", { source: q }); container.focus(); };
  const openFind = () => { row.hidden = false; toggle.setAttribute("aria-expanded", "true"); q.focus(); q.select(); if (q.value) search("", false); };
  let typing = 0;
  q.addEventListener("input", () => { clearTimeout(typing); typing = setTimeout(() => search("", false), 180); });
  const row = el("div", { class: "dv-find", hidden: true, role: "search" }, q, count,
    iconBtn("prev", t("findPrev"), () => search("again", true)), iconBtn("next", t("findNext"), () => search("again", false)), iconBtn("close", t("findClose"), closeFind));
  row.addEventListener("keydown", (e) => {
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closeFind(); }
    else if (e.key === "Enter" && e.target === q) { e.preventDefault(); search("again", e.shiftKey); }
  });
  const toggle = iconBtn("find", t("find"), () => (row.hidden ? openFind() : closeFind()));
  toggle.setAttribute("aria-expanded", "false");
  ctx.bar.querySelector(".dv-space").after(toggle);
  ctx.bar.after(row);

  pv.setDocument(pdf);
  linkService.setDocument(pdf, null);
  await ready;

  return {
    goto: go, fit, find: openFind,
    zoom: (d) => { fitting = false; if (d > 0) pv.increaseScale(); else pv.decreaseScale(); },
    quote: () => {
      const s = document.getSelection();
      const node = s?.rangeCount && !s.isCollapsed && viewer.contains(s.anchorNode) ? s.getRangeAt(0).startContainer : null;
      const page = (node?.nodeType === 1 ? node : node?.parentElement)?.closest(".page")?.dataset.pageNumber;
      return { text: node ? s.toString() : "", page: +page || pv.currentPageNumber };
    },
    destroy: () => { ro.disconnect(); clearTimeout(wait); clearTimeout(typing); off.abort(); pv.setDocument(null); linkService.setDocument(null); task.destroy(); },
  };
}
