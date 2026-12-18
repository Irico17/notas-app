// Typed facade over the WebAssembly build of notas-core (crates/notas-wasm).
import init, * as wasm from "../../../crates/notas-wasm/pkg/notas_wasm.js";
import wasmBytes from "../../../crates/notas-wasm/pkg/notas_wasm_bg.wasm";
import type { Lang } from "./i18n";

export type Destination = "new" | "daily" | "inbox" | { append: string };

export interface Layout {
  notesFolder: string;
  inboxFile: string;
  dailyFolder: string;
  dailyFormat: string;
  attachmentsFolder: string;
}

export interface CaptureInput {
  title?: string | null;
  body: string;
  tags: string[];
  /** Local ISO date-time, e.g. `2026-01-02T10:30:00`. */
  at: string;
}

export interface WritePlan {
  path: string;
  mode: "create" | "append";
  content: string;
}

export interface NoteMeta {
  path: string;
  title: string;
  preview: string;
  modifiedMs: number;
  tags: string[];
  hasAudio: boolean;
  hasImage: boolean;
  tasksOpen: number;
  tasksDone: number;
  pinned: boolean;
}

let ready: Promise<void> | null = null;

/** Instantiates the inlined wasm once. Safe to call many times. */
export function initCore(): Promise<void> {
  if (!ready) {
    // Async instantiate: sync compilation of a large module is refused on the main thread.
    ready = init({ module_or_path: wasmBytes }).then(
      () => undefined,
      (e: unknown) => {
        ready = null;
        throw e;
      },
    );
  }
  return ready;
}

export const core = {
  planCapture(
    layout: Layout,
    destination: Destination,
    capture: CaptureInput,
    lang: Lang,
    exists: (path: string) => boolean,
  ): WritePlan {
    return wasm.planCapture(layout, destination, capture, lang, exists) as WritePlan;
  },
  applyAppend(existing: string, block: string): string {
    return wasm.applyAppend(existing, block);
  },
  dailyNotePath(layout: Layout, isoDate: string, lang: Lang): string {
    return wasm.dailyNotePath(layout, isoDate, lang);
  },
  formatMoment(format: string, isoDateTime: string, lang: Lang): string {
    return wasm.formatMoment(format, isoDateTime, lang);
  },
  sanitizeFilename(s: string): string {
    return wasm.sanitizeFilename(s);
  },
  noteMeta(path: string, content: string, modifiedMs: number): NoteMeta {
    return wasm.noteMeta(path, content, modifiedMs) as NoteMeta;
  },
  search(notes: NoteMeta[], bodies: (path: string) => string | null | undefined, query: string): number[] {
    return Array.from(wasm.search(notes, bodies, query));
  },
  layoutFromObsidian(dailyNotesJson: string | null, appJson: string | null, lang: Lang): Layout {
    return wasm.layoutFromObsidian(dailyNotesJson, appJson, lang) as Layout;
  },
  normalizeTags(tags: string[]): string[] {
    return wasm.normalizeTags(tags);
  },
};

/** Local time as `YYYY-MM-DDTHH:mm:ss` (what the core expects in `Capture.at`). */
export function localIso(d: Date = new Date()): string {
  const p = (n: number, w = 2) => String(n).padStart(w, "0");
  return (
    `${p(d.getFullYear(), 4)}-${p(d.getMonth() + 1)}-${p(d.getDate())}` +
    `T${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`
  );
}
