// Small helpers shared by the document viewers.
const TEXT = {
  es: {
    prev: "Página anterior", next: "Página siguiente", page: "Página", of: "de {}", zoomOut: "Alejar", zoomIn: "Acercar",
    fit: "Ajustar al ancho", find: "Buscar en el documento", findPh: "Buscar en el documento", findPrev: "Resultado anterior",
    findNext: "Resultado siguiente", findClose: "Cerrar la búsqueda", matches: "{} de {}", noMatches: "Sin resultados",
    cite: "Citar", citePdf: "Añadir a la nota el texto elegido, o un enlace a esta página",
    citeDoc: "Añadir a la nota el texto elegido, o un enlace al documento",
    loading: "Abriendo el documento…", failed: "No se pudo mostrar este documento",
    failedHint: "Puede estar dañado, protegido o ser demasiado grande. Prueba a abrirlo en su programa.",
    missing: "Este documento ya no está en la bóveda", external: "Abrir en su programa",
    password: "Este PDF tiene contraseña", passwordPh: "Contraseña", passwordBad: "Esa contraseña no es correcta", unlock: "Abrir",
    sheets: "Hojas", emptySheet: "Esta hoja está vacía", noSheets: "Este libro no tiene hojas con datos",
    cut: "La hoja es más grande: aquí se ve solo una parte. Ábrela en su programa para verla entera.",
    resize: "Ancho del documento", yes: "VERDADERO", no: "FALSO", content: "Contenido del documento",
  },
  en: {
    prev: "Previous page", next: "Next page", page: "Page", of: "of {}", zoomOut: "Zoom out", zoomIn: "Zoom in",
    fit: "Fit to width", find: "Find in the document", findPh: "Find in the document", findPrev: "Previous result",
    findNext: "Next result", findClose: "Close the search", matches: "{} of {}", noMatches: "No results",
    cite: "Quote", citePdf: "Add the selected text to the note, or a link to this page",
    citeDoc: "Add the selected text to the note, or a link to the document",
    loading: "Opening the document…", failed: "This document could not be shown",
    failedHint: "It may be damaged, protected or too large. Try opening it in its own program.",
    missing: "This document is no longer in the vault", external: "Open in its program",
    password: "This PDF has a password", passwordPh: "Password", passwordBad: "That password is not right", unlock: "Open",
    sheets: "Sheets", emptySheet: "This sheet is empty", noSheets: "This workbook has no sheets with data",
    cut: "The sheet is larger: only part of it is shown here. Open it in its program to see it all.",
    resize: "Document width", yes: "TRUE", no: "FALSE", content: "Document content",
  },
};
let lang = "es";
export const setLang = (l) => { lang = l === "en" ? "en" : "es"; };
export const getLang = () => lang;
export const t = (key, ...args) => args.reduce((s, a) => s.replace("{}", a), TEXT[lang][key]);

const ICONS = {
  prev: "M6 15l6-6 6 6", next: "M6 9l6 6 6-6", out: "M5 12h14", in: "M12 5v14M5 12h14",
  find: "M4 11a7 7 0 1 0 14 0a7 7 0 1 0-14 0M20 20l-3.5-3.5", close: "M6 6l12 12M18 6L6 18",
  cite: "M5 7h6v6a4 4 0 0 1-4 4M14 7h6v6a4 4 0 0 1-4 4",
};
export function icon(name) {
  const NS = "http://www.w3.org/2000/svg";
  const s = document.createElementNS(NS, "svg");
  s.setAttribute("viewBox", "0 0 24 24"); s.setAttribute("class", "icon"); s.setAttribute("aria-hidden", "true");
  const p = document.createElementNS(NS, "path");
  p.setAttribute("d", ICONS[name]); s.append(p);
  return s;
}
export function el(tag, props = {}, ...children) {
  const n = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === "class") n.className = v;
    else if (k.startsWith("on")) n.addEventListener(k.slice(2), v);
    else if (v === true) n.setAttribute(k, "");
    else if (v !== false && v != null) n.setAttribute(k, v);
  }
  n.append(...children.filter((c) => c != null));
  return n;
}
export const iconBtn = (name, label, onclick) =>
  el("button", { type: "button", class: "icon-btn", title: label, "aria-label": label, onclick }, icon(name));

export async function load(url, as) {
  const r = await fetch(url, { cache: "no-store" });
  if (!r.ok) throw Object.assign(new Error(`HTTP ${r.status}`), { status: r.status });
  return r[as]();
}
// Only web and mail addresses leave the viewer; anything else inside a document is ignored.
export const outside = (href) => /^(https?:|mailto:)/i.test(href || "");
