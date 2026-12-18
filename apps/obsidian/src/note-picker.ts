import { App, FuzzySuggestModal, TFile } from "obsidian";

export class NotePicker extends FuzzySuggestModal<TFile> {
  private chosen = false;

  constructor(
    app: App,
    placeholder: string,
    private readonly onChoose: (file: TFile) => void,
    private readonly onCancel: () => void,
  ) {
    super(app);
    this.setPlaceholder(placeholder);
  }

  getItems(): TFile[] {
    return this.app.vault.getMarkdownFiles().sort((a, b) => b.stat.mtime - a.stat.mtime);
  }

  getItemText(file: TFile): string {
    return file.path;
  }

  onChooseItem(file: TFile): void {
    this.chosen = true;
    this.onChoose(file);
  }

  onClose(): void {
    super.onClose();
    // onChooseItem runs after onClose in some versions: defer the cancel check.
    setTimeout(() => {
      if (!this.chosen) this.onCancel();
    }, 0);
  }
}
