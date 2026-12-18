import { PluginSettingTab, Setting } from "obsidian";
import type NotasQuickPlugin from "./main";
import { resolveLang, strings, type LanguageSetting } from "./i18n";

export interface NotasSettings {
  language: LanguageSetting;
  defaultDestination: "new" | "daily" | "inbox";
  openAfterSave: boolean;
  inboxFile: string;
  newNoteFolder: string;
  showDictation: boolean;
}

export const DEFAULT_SETTINGS: NotasSettings = {
  language: "auto",
  defaultDestination: "new",
  openAfterSave: false,
  inboxFile: "",
  newNoteFolder: "",
  showDictation: true,
};

export class NotasSettingTab extends PluginSettingTab {
  constructor(private readonly plugin: NotasQuickPlugin) {
    super(plugin.app, plugin);
  }

  display(): void {
    const { containerEl } = this;
    containerEl.empty();
    const s = this.plugin.settings;
    const t = strings(resolveLang(s.language));
    const save = () => void this.plugin.saveSettings();

    new Setting(containerEl)
      .setName(t.setLanguage)
      .setDesc(t.setLanguageDesc)
      .addDropdown((d) =>
        d
          .addOption("auto", t.langAuto)
          .addOption("es", "Español")
          .addOption("en", "English")
          .setValue(s.language)
          .onChange((v) => {
            s.language = v as LanguageSetting;
            save();
            this.display();
          }),
      );

    new Setting(containerEl)
      .setName(t.setDefaultDest)
      .setDesc(t.setDefaultDestDesc)
      .addDropdown((d) =>
        d
          .addOption("new", t.destNew)
          .addOption("daily", t.destDaily)
          .addOption("inbox", t.destInbox)
          .setValue(s.defaultDestination)
          .onChange((v) => {
            s.defaultDestination = v as NotasSettings["defaultDestination"];
            save();
          }),
      );

    new Setting(containerEl)
      .setName(t.setOpen)
      .setDesc(t.setOpenDesc)
      .addToggle((x) =>
        x.setValue(s.openAfterSave).onChange((v) => {
          s.openAfterSave = v;
          save();
        }),
      );

    new Setting(containerEl)
      .setName(t.setInbox)
      .setDesc(t.setInboxDesc)
      .addText((x) =>
        x
          .setPlaceholder("Bandeja.md")
          .setValue(s.inboxFile)
          .onChange((v) => {
            s.inboxFile = v.trim();
            save();
          }),
      );

    new Setting(containerEl)
      .setName(t.setFolder)
      .setDesc(t.setFolderDesc)
      .addText((x) =>
        x
          .setPlaceholder("Notas")
          .setValue(s.newNoteFolder)
          .onChange((v) => {
            s.newNoteFolder = v.trim();
            save();
          }),
      );

    new Setting(containerEl)
      .setName(t.setDictation)
      .setDesc(t.setDictationDesc)
      .addToggle((x) =>
        x.setValue(s.showDictation).onChange((v) => {
          s.showDictation = v;
          save();
        }),
      );
  }
}
