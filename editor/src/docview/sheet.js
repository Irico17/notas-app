// Spreadsheets: rows read by the app (Rust), drawn in batches while scrolling.
import { el, t, getLang, load } from "./ui.js";

const BATCH = 150;
const letters = (n) => { let s = ""; for (n++; n > 0; n = Math.floor((n - 1) / 26)) s = String.fromCharCode(65 + ((n - 1) % 26)) + s; return s; };

export async function openSheet(ctx, url) {
  const area = el("div", { class: "dv-scroll dv-sheet", tabindex: "0", role: "region", "aria-label": t("content") });
  const tabs = el("div", { class: "dv-tabs", role: "group", "aria-label": t("sheets") });
  const note = el("p", { class: "dv-note", hidden: true }, t("cut"));
  let zoom = 1, asked = 0, more = null;
  const set = (z) => { zoom = Math.min(3, Math.max(0.5, z)); area.style.setProperty("--dv-zoom", zoom); ctx.onZoom(zoom); };
  const num = new Intl.NumberFormat(getLang(), { maximumFractionDigits: 10, useGrouping: false });

  function draw({ rows, cut }) {
    note.hidden = !cut;
    const cols = rows.reduce((m, r) => Math.max(m, r.length), 0);
    if (!cols) { area.replaceChildren(el("p", { class: "dv-empty" }, t("emptySheet"))); more = null; return; }
    const head = el("tr", {}, el("td"));
    for (let c = 0; c < cols; c++) head.append(el("th", { scope: "col" }, letters(c)));
    const tbody = el("tbody");
    let next = 0;
    more = () => {
      const end = Math.min(rows.length, next + BATCH);
      const part = document.createDocumentFragment();
      for (; next < end; next++) {
        const tr = el("tr", {}, el("th", { scope: "row" }, String(next + 1)));
        for (let c = 0; c < cols; c++) {
          const v = rows[next][c], td = document.createElement("td");
          if (typeof v === "number") { td.className = "n"; td.textContent = num.format(v); }
          else if (typeof v === "boolean") td.textContent = t(v ? "yes" : "no");
          else if (v != null) { td.textContent = v; if (v.length > 40) td.title = v; }
          tr.append(td);
        }
        part.append(tr);
      }
      tbody.append(part);
      if (next >= rows.length) more = null;
    };
    more();
    area.replaceChildren(el("table", {}, el("thead", {}, head), tbody));
    area.scrollTo(0, 0);
  }
  async function show(i) {
    const mine = ++asked;
    const data = await load(`${url}?sheet=${i}`, "json");
    if (mine !== asked) return null;
    draw(data);
    [...tabs.children].forEach((b, n) => b.setAttribute("aria-pressed", String(n === i)));
    ctx.onPage(i + 1);
    return data;
  }
  area.addEventListener("scroll", () => { while (more && area.scrollTop + area.clientHeight * 2 > area.scrollHeight) more(); }, { passive: true });

  let first = Math.max(0, ctx.page - 1);
  let data = await show(first);
  if (first && first >= data.sheets.length) data = await show((first = 0));
  if (!ctx.alive()) return null;
  data.sheets.forEach((name, i) => tabs.append(el("button", { type: "button", "aria-pressed": String(i === first),
    onclick: () => show(i).catch((e) => { console.error(e); area.replaceChildren(el("p", { class: "dv-empty" }, t("failed"))); }) }, name)));
  tabs.hidden = data.sheets.length < 2;
  ctx.body.append(area, note, tabs);
  set(1);
  return {
    fit: () => set(1), zoom: (d) => set(zoom + d * 0.1),
    quote: () => { const s = document.getSelection(); return { text: s && !s.isCollapsed && area.contains(s.anchorNode) ? s.toString() : "" }; },
  };
}
