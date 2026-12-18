// Vault IO for captures: the core decides path and text, this applies it through the Vault API.
import { App, TAbstractFile, TFile, TFolder, normalizePath } from "obsidian";
import { core, localIso, type CaptureInput, type Destination, type Layout, type WritePlan } from "./core";
import type { Lang } from "./i18n";
import type { NotasSettings } from "./settings";

async function readConfig(app: App, name: string): Promise<string | null> {
  try {
    const p = `${app.vault.configDir}/${name}`;
    if (!(await app.vault.adapter.exists(p))) return null;
    return await app.vault.adapter.read(p);
  } catch {
    return null;
  }
}

/** Layout from the vault's `.obsidian/daily-notes.json` + `app.json`, plus the plugin overrides. */
export async function loadLayout(app: App, lang: Lang, settings: NotasSettings): Promise<Layout> {
  const daily = await readConfig(app, "daily-notes.json");
  const appJson = await readConfig(app, "app.json");
  const layout = core.layoutFromObsidian(daily, appJson, lang);
  if (settings.inboxFile.trim()) layout.inboxFile = settings.inboxFile.trim();
  if (settings.newNoteFolder.trim()) layout.notesFolder = settings.newNoteFolder.trim();
  return layout;
}

/** Case-insensitive lookup (Windows/macOS disks are case-insensitive). */
function makeLookup(app: App): (path: string) => TAbstractFile | null {
  let lower: Map<string, TAbstractFile> | null = null;
  return (path: string) => {
    const direct = app.vault.getAbstractFileByPath(path);
    if (direct) return direct;
    if (!lower) {
      lower = new Map();
      for (const f of app.vault.getAllLoadedFiles()) lower.set(f.path.toLowerCase(), f);
    }
    return lower.get(path.toLowerCase()) ?? null;
  };
}

async function ensureFolder(app: App, folder: string): Promise<void> {
  if (!folder) return;
  let cur = "";
  for (const part of folder.split("/").filter(Boolean)) {
    cur = cur ? `${cur}/${part}` : part;
    if (!app.vault.getAbstractFileByPath(cur)) {
      try {
        await app.vault.createFolder(cur);
      } catch (e) {
        if (!app.vault.getAbstractFileByPath(cur)) throw e;
      }
    }
  }
}

export interface SaveResult {
  file: TFile;
  plan: WritePlan;
}

export async function saveCapture(
  app: App,
  settings: NotasSettings,
  lang: Lang,
  destination: Destination,
  capture: Omit<CaptureInput, "at">,
): Promise<SaveResult> {
  const layout = await loadLayout(app, lang, settings);
  const lookup = makeLookup(app);
  const plan = core.planCapture(
    layout,
    destination,
    { ...capture, at: localIso() },
    lang,
    (p) => lookup(p) !== null,
  );
  const path = normalizePath(plan.path);

  if (plan.mode === "append") {
    const existing = lookup(path);
    if (existing instanceof TFile) {
      await app.vault.process(existing, (s) => core.applyAppend(s, plan.content));
      return { file: existing, plan };
    }
  }
  const slash = path.lastIndexOf("/");
  if (slash > 0) await ensureFolder(app, path.slice(0, slash));
  const clash = lookup(path);
  if (clash instanceof TFolder) throw new Error(`${path} is a folder`);
  if (clash instanceof TFile) {
    await app.vault.process(clash, (s) => core.applyAppend(s, plan.content));
    return { file: clash, plan };
  }
  const file = await app.vault.create(path, plan.content);
  return { file, plan };
}
