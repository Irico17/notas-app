import { moment } from "obsidian";

export type Lang = "es" | "en";
export type LanguageSetting = "auto" | Lang;

const es = {
  cmdNew: "Nueva nota rápida",
  cmdInbox: "Añadir a la bandeja",
  cmdDaily: "Añadir al diario",
  cmdSelection: "Capturar selección en la bandeja",
  ribbon: "Nueva nota rápida",

  modalTitle: "Nota rápida",
  titlePlaceholder: "Título (opcional)",
  bodyPlaceholder: "Escribe tu nota…",
  tagsPlaceholder: "Etiquetas: idea, trabajo",
  destination: "Destino",
  destNew: "Nota nueva",
  destDaily: "Diario",
  destInbox: "Bandeja",
  destAppend: "Añadir a…",
  pickNote: "Elegir nota…",
  pickPlaceholder: "Busca una nota…",
  noNoteChosen: "Ninguna nota elegida",
  save: "Guardar",
  cancel: "Cancelar",
  saveHintMac: "⌘ Intro para guardar",
  saveHint: "Ctrl Intro para guardar",

  dictate: "Dictar",
  dictateStop: "Detener dictado",
  listening: "Escuchando…",
  openApp: "Abre la app Notas para dictar sin conexión",
  getApp: "Descargar Notas",
  dictationError: "Dictado: {msg}",

  emptyNote: "Escribe algo antes de guardar.",
  pickFirst: "Elige primero la nota de destino.",
  selectionEmpty: "Selecciona texto para capturarlo.",
  saved: "Guardado en {path}",
  saveFailed: "No se pudo guardar: {msg}",
  coreFailed: "Notas: no se pudo cargar el núcleo WebAssembly ({msg}).",

  setLanguage: "Idioma",
  setLanguageDesc:
    "Idioma de la interfaz y de los nombres de fecha. «Automático» sigue el idioma de Obsidian. Reinicia el plugin para actualizar los nombres de los comandos.",
  langAuto: "Automático",
  setDefaultDest: "Destino predeterminado",
  setDefaultDestDesc: "Destino que aparece al abrir «Nueva nota rápida».",
  setOpen: "Abrir la nota al guardar",
  setOpenDesc: "Abre la nota creada o ampliada después de guardar.",
  setInbox: "Archivo de la bandeja",
  setInboxDesc: "Ruta dentro de la bóveda. Vacío = Bandeja.md / Inbox.md en la raíz.",
  setFolder: "Carpeta de las notas nuevas",
  setFolderDesc: "Vacío = la carpeta configurada en Obsidian (Archivos y enlaces).",
  setDictation: "Mostrar el botón de dictado",
  setDictationDesc:
    "Solo en escritorio. Requiere la app Notas abierta: el plugin se conecta a su servidor de voz local.",
};

export type Strings = typeof es;

const en: Strings = {
  cmdNew: "New quick note",
  cmdInbox: "Add to inbox",
  cmdDaily: "Add to daily note",
  cmdSelection: "Capture selection to inbox",
  ribbon: "New quick note",

  modalTitle: "Quick note",
  titlePlaceholder: "Title (optional)",
  bodyPlaceholder: "Write your note…",
  tagsPlaceholder: "Tags: idea, work",
  destination: "Destination",
  destNew: "New note",
  destDaily: "Daily",
  destInbox: "Inbox",
  destAppend: "Append to…",
  pickNote: "Choose note…",
  pickPlaceholder: "Search for a note…",
  noNoteChosen: "No note chosen",
  save: "Save",
  cancel: "Cancel",
  saveHintMac: "⌘ Enter to save",
  saveHint: "Ctrl Enter to save",

  dictate: "Dictate",
  dictateStop: "Stop dictation",
  listening: "Listening…",
  openApp: "Open the Notas app to dictate offline",
  getApp: "Download Notas",
  dictationError: "Dictation: {msg}",

  emptyNote: "Write something before saving.",
  pickFirst: "Choose the target note first.",
  selectionEmpty: "Select some text to capture it.",
  saved: "Saved to {path}",
  saveFailed: "Could not save: {msg}",
  coreFailed: "Notas: could not load the WebAssembly core ({msg}).",

  setLanguage: "Language",
  setLanguageDesc:
    "Interface language and date names. “Automatic” follows Obsidian’s language. Reload the plugin to refresh command names.",
  langAuto: "Automatic",
  setDefaultDest: "Default destination",
  setDefaultDestDesc: "Destination preselected when opening “New quick note”.",
  setOpen: "Open the note after saving",
  setOpenDesc: "Opens the created or extended note after saving.",
  setInbox: "Inbox file",
  setInboxDesc: "Path inside the vault. Empty = Bandeja.md / Inbox.md at the root.",
  setFolder: "Folder for new notes",
  setFolderDesc: "Empty = the folder configured in Obsidian (Files & links).",
  setDictation: "Show the dictation button",
  setDictationDesc:
    "Desktop only. Needs the Notas app running: the plugin connects to its local voice server.",
};

const TABLE: Record<Lang, Strings> = { es, en };

/** `auto` follows Obsidian's locale (`moment.locale()`); anything not Spanish is English. */
export function resolveLang(setting: LanguageSetting): Lang {
  if (setting === "es" || setting === "en") return setting;
  let loc = "en";
  try {
    loc = moment.locale() || "en";
  } catch {
    /* keep default */
  }
  return loc.toLowerCase().startsWith("es") ? "es" : "en";
}

export function strings(lang: Lang): Strings {
  return TABLE[lang];
}

export function fmt(template: string, vars: Record<string, string>): string {
  return template.replace(/\{(\w+)\}/g, (_, k: string) => vars[k] ?? "");
}
