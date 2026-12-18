import { Modal, Notice, Platform, TFile } from "obsidian";
import type NotasQuickPlugin from "./main";
import { DictationSession, RELEASES_URL } from "./bridge";
import { smartInsert } from "./dictation-text";
import { fmt, resolveLang, strings, type Strings } from "./i18n";
import { NotePicker } from "./note-picker";
import { saveCapture } from "./vault-io";

export type DestKind = "new" | "daily" | "inbox" | "append";

export interface ModalOptions {
  destination?: DestKind;
  body?: string;
  appendPath?: string;
}

export class CaptureModal extends Modal {
  private readonly t: Strings;
  private dest: DestKind;
  private appendPath: string;
  private titleInput!: HTMLInputElement;
  private bodyEl!: HTMLTextAreaElement;
  private tagsEl!: HTMLInputElement;
  private ghostEl!: HTMLElement;
  private meterFill!: HTMLElement;
  private micBtn: HTMLButtonElement | null = null;
  private appendLabel!: HTMLElement;
  private segButtons = new Map<DestKind, HTMLButtonElement>();
  private session: DictationSession | null = null;
  private dictating = false;
  private saving = false;

  constructor(private readonly plugin: NotasQuickPlugin, private readonly opts: ModalOptions = {}) {
    super(plugin.app);
    this.t = strings(resolveLang(plugin.settings.language));
    this.dest = opts.destination ?? plugin.settings.defaultDestination;
    this.appendPath = opts.appendPath ?? "";
  }

  onOpen(): void {
    const { t } = this;
    this.modalEl.addClass("notas-modal");
    this.titleEl.setText(t.modalTitle);
    const root = this.contentEl.createDiv({ cls: "notas-root" });

    this.titleInput = root.createEl("input", {
      cls: "notas-title",
      type: "text",
      attr: { placeholder: t.titlePlaceholder, "aria-label": t.titlePlaceholder },
    });

    this.bodyEl = root.createEl("textarea", {
      cls: "notas-body",
      attr: { placeholder: t.bodyPlaceholder, rows: "5", "aria-label": t.bodyPlaceholder },
    });
    this.bodyEl.value = this.opts.body ?? "";
    this.bodyEl.addEventListener("input", () => this.autosize());

    this.ghostEl = root.createDiv({ cls: "notas-ghost is-empty" });

    this.tagsEl = root.createEl("input", {
      cls: "notas-tags",
      type: "text",
      attr: { placeholder: t.tagsPlaceholder, "aria-label": t.tagsPlaceholder },
    });

    const destRow = root.createDiv({ cls: "notas-dest-row" });
    const seg = destRow.createDiv({ cls: "notas-seg", attr: { role: "radiogroup", "aria-label": t.destination } });
    const labels: [DestKind, string][] = [
      ["new", t.destNew],
      ["daily", t.destDaily],
      ["inbox", t.destInbox],
      ["append", t.destAppend],
    ];
    for (const [kind, label] of labels) {
      const b = seg.createEl("button", { cls: "notas-seg-btn", text: label, attr: { type: "button", role: "radio" } });
      b.addEventListener("click", () => this.chooseDest(kind));
      this.segButtons.set(kind, b);
    }
    this.appendLabel = root.createDiv({ cls: "notas-append" });
    this.appendLabel.addEventListener("click", () => this.pickNote());

    const footer = root.createDiv({ cls: "notas-footer" });
    const left = footer.createDiv({ cls: "notas-footer-left" });
    if (Platform.isDesktopApp && this.plugin.settings.showDictation) {
      this.micBtn = left.createEl("button", {
        cls: "notas-mic",
        attr: { type: "button", "aria-label": t.dictate, title: t.dictate },
      });
      this.micBtn.createSpan({ cls: "notas-mic-dot" });
      this.micBtn.createSpan({ cls: "notas-mic-text", text: t.dictate });
      this.micBtn.addEventListener("click", () => void this.toggleDictation());
      const meter = left.createDiv({ cls: "notas-meter", attr: { "aria-hidden": "true" } });
      this.meterFill = meter.createDiv({ cls: "notas-meter-fill" });
    }
    left.createSpan({ cls: "notas-hint", text: Platform.isMacOS ? t.saveHintMac : t.saveHint });

    const right = footer.createDiv({ cls: "notas-footer-right" });
    const cancel = right.createEl("button", { text: t.cancel, attr: { type: "button" } });
    cancel.addEventListener("click", () => this.close());
    const save = right.createEl("button", { cls: "mod-cta", text: t.save, attr: { type: "button" } });
    save.addEventListener("click", () => void this.save());

    this.scope.register(["Mod"], "Enter", (e) => {
      e.preventDefault();
      void this.save();
      return false;
    });

    this.refreshDest();
    this.autosize();
    window.setTimeout(() => (this.opts.body ? this.bodyEl : this.titleInput).focus(), 0);
    if (this.dest === "append" && !this.appendPath) this.pickNote();
  }

  onClose(): void {
    this.stopDictation();
    this.contentEl.empty();
  }

  private autosize(): void {
    this.bodyEl.setCssProps({ height: "auto" });
    this.bodyEl.setCssProps({ height: `${this.bodyEl.scrollHeight}px` });
  }

  private chooseDest(kind: DestKind): void {
    if (kind === "append") {
      this.pickNote();
      return;
    }
    this.dest = kind;
    this.refreshDest();
  }

  private refreshDest(): void {
    for (const [k, b] of this.segButtons) {
      const on = k === this.dest;
      b.toggleClass("is-active", on);
      b.setAttr("aria-checked", String(on));
    }
    const show = this.dest === "append";
    this.appendLabel.toggleClass("is-hidden", !show);
    this.appendLabel.setText(this.appendPath ? `→ ${this.appendPath}` : this.t.noNoteChosen);
  }

  private pickNote(): void {
    const previous = this.dest;
    new NotePicker(
      this.app,
      this.t.pickPlaceholder,
      (file: TFile) => {
        this.appendPath = file.path;
        this.dest = "append";
        this.refreshDest();
      },
      () => {
        if (!this.appendPath) {
          this.dest = previous === "append" ? "new" : previous;
          this.refreshDest();
        }
      },
    ).open();
  }

  private async save(): Promise<void> {
    if (this.saving) return;
    const { t } = this;
    const title = this.titleInput.value.trim();
    const body = this.bodyEl.value;
    if (!title && !body.trim()) {
      new Notice(t.emptyNote);
      return;
    }
    if (this.dest === "append" && !this.appendPath) {
      new Notice(t.pickFirst);
      return;
    }
    this.saving = true;
    try {
      this.stopDictation();
      const destination = this.dest === "append" ? { append: this.appendPath } : this.dest;
      const tags = this.tagsEl.value.split(/[,\s]+/).filter(Boolean);
      const res = await saveCapture(this.app, this.plugin.settings, this.plugin.lang(), destination, {
        title: title || null,
        body,
        tags,
      });
      new Notice(fmt(t.saved, { path: res.file.path }));
      this.close();
      if (this.plugin.settings.openAfterSave) await this.app.workspace.getLeaf(false).openFile(res.file);
    } catch (e) {
      console.error("[notas-quick]", e);
      new Notice(fmt(t.saveFailed, { msg: e instanceof Error ? e.message : String(e) }));
    } finally {
      this.saving = false;
    }
  }

  // ───────────── dictation ─────────────

  private async toggleDictation(): Promise<void> {
    if (this.dictating) {
      this.stopDictation();
      return;
    }
    this.setDictating(true);
    const session = await DictationSession.connect({
      onPartial: (text) => this.setGhost(text),
      onFinal: (text) => {
        this.setGhost("");
        this.insertFinal(text);
      },
      onLevel: (v) => this.setLevel(v),
      onError: (msg) => new Notice(fmt(this.t.dictationError, { msg })),
      onStopped: () => this.setDictating(false),
      onClose: () => this.setDictating(false),
    });
    if (!session) {
      this.setDictating(false);
      this.notifyAppMissing();
      return;
    }
    if (!this.dictating) {
      // The user stopped (or closed) while connecting.
      session.stop();
      return;
    }
    this.session = session;
  }

  private stopDictation(): void {
    this.session?.stop();
    this.session = null;
    this.setGhost("");
    this.setLevel(0);
    this.setDictating(false);
  }

  private setDictating(on: boolean): void {
    this.dictating = on;
    if (!this.micBtn) return;
    this.micBtn.toggleClass("is-recording", on);
    const label = on ? this.t.dictateStop : this.t.dictate;
    this.micBtn.setAttr("aria-label", label);
    this.micBtn.setAttr("title", label);
    this.micBtn.setAttr("aria-pressed", String(on));
    this.micBtn.querySelector(".notas-mic-text")?.setText(on ? this.t.listening : this.t.dictate);
  }

  private setGhost(text: string): void {
    const clean = text.trim();
    this.ghostEl.setText(clean);
    this.ghostEl.toggleClass("is-empty", clean === "");
  }

  private setLevel(v: number): void {
    const pct = Math.max(0, Math.min(1, v)) * 100;
    this.meterFill?.setCssProps({ width: `${pct.toFixed(0)}%` });
  }

  private insertFinal(text: string): void {
    const ta = this.bodyEl;
    const start = ta.selectionStart ?? ta.value.length;
    const end = ta.selectionEnd ?? start;
    const ins = smartInsert(text, ta.value.slice(0, start), ta.value.slice(end));
    if (!ins) return;
    ta.setRangeText(ins, start, end, "end");
    this.autosize();
  }

  private notifyAppMissing(): void {
    const frag = document.createDocumentFragment();
    frag.append(`${this.t.openApp} `);
    const a = frag.createEl("a", { text: this.t.getApp, href: RELEASES_URL });
    a.setAttr("target", "_blank");
    new Notice(frag, 10000);
  }
}
