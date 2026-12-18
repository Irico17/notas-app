import { Editor, Notice, Plugin } from "obsidian";
import { CaptureModal, type ModalOptions } from "./capture-modal";
import { core, initCore } from "./core";
import { fmt, resolveLang, strings, type Lang } from "./i18n";
import { DEFAULT_SETTINGS, NotasSettingTab, type NotasSettings } from "./settings";
import { saveCapture } from "./vault-io";

export { smartInsert } from "./dictation-text";
export { core, initCore };

export default class NotasQuickPlugin extends Plugin {
  settings: NotasSettings = { ...DEFAULT_SETTINGS };

  lang(): Lang {
    return resolveLang(this.settings.language);
  }

  async onload(): Promise<void> {
    await this.loadSettings();
    const t = strings(this.lang());

    try {
      await initCore();
    } catch (e) {
      console.error("[notas-quick] wasm init failed", e);
      new Notice(fmt(t.coreFailed, { msg: e instanceof Error ? e.message : String(e) }));
      return;
    }

    this.addRibbonIcon("notebook-pen", t.ribbon, () => this.openModal());

    this.addCommand({ id: "new-quick-note", name: t.cmdNew, callback: () => this.openModal() });
    this.addCommand({
      id: "add-to-inbox",
      name: t.cmdInbox,
      callback: () => this.openModal({ destination: "inbox" }),
    });
    this.addCommand({
      id: "add-to-daily",
      name: t.cmdDaily,
      callback: () => this.openModal({ destination: "daily" }),
    });
    this.addCommand({
      id: "capture-selection-to-inbox",
      name: t.cmdSelection,
      editorCallback: (editor: Editor) => void this.captureSelection(editor),
    });

    this.addSettingTab(new NotasSettingTab(this));
  }

  openModal(opts: ModalOptions = {}): void {
    new CaptureModal(this, opts).open();
  }

  private async captureSelection(editor: Editor): Promise<void> {
    const t = strings(this.lang());
    const text = editor.getSelection();
    if (!text.trim()) {
      new Notice(t.selectionEmpty);
      return;
    }
    try {
      const res = await saveCapture(this.app, this.settings, this.lang(), "inbox", {
        title: null,
        body: text,
        tags: [],
      });
      new Notice(fmt(t.saved, { path: res.file.path }));
    } catch (e) {
      console.error("[notas-quick]", e);
      new Notice(fmt(t.saveFailed, { msg: e instanceof Error ? e.message : String(e) }));
    }
  }

  async loadSettings(): Promise<void> {
    const data = (await this.loadData()) as Partial<NotasSettings> | null;
    this.settings = { ...DEFAULT_SETTINGS, ...(data ?? {}) };
  }

  async saveSettings(): Promise<void> {
    await this.saveData(this.settings);
  }
}
