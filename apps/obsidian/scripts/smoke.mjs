// Smoke test: loads the built main.js in Node with a mock of the 'obsidian' module, runs the
// plugin's onload (which instantiates the inlined wasm) and exercises the core + text helpers.
import Module, { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import path from "node:path";
import assert from "node:assert/strict";

const here = path.dirname(fileURLToPath(import.meta.url));
const mainJs = path.resolve(here, "../main.js");

class Plugin {
  constructor(app) { this.app = app; this.commands = []; this.tabs = []; this.ribbons = []; }
  async loadData() { return null; }
  async saveData() {}
  addCommand(c) { this.commands.push(c); }
  addRibbonIcon(icon, title) { this.ribbons.push([icon, title]); }
  addSettingTab(t) { this.tabs.push(t); }
}
class Stub { constructor() {} }
const mock = {
  Plugin, Modal: Stub, Notice: Stub, FuzzySuggestModal: Stub, PluginSettingTab: Stub, Setting: Stub,
  TFile: Stub, TFolder: Stub, TAbstractFile: Stub, App: Stub, Editor: Stub, MarkdownView: Stub,
  Platform: { isDesktopApp: true, isMacOS: false },
  normalizePath: (p) => p,
  moment: { locale: () => "es" },
};
const origLoad = Module._load;
Module._load = function (request, ...rest) {
  return request === "obsidian" ? mock : origLoad.call(this, request, ...rest);
};

const require = createRequire(import.meta.url);
const mod = require(mainJs);
assert.equal(typeof mod.default, "function", "default export is the plugin class");

const plugin = new mod.default({});
await plugin.onload();
assert.deepEqual(plugin.commands.map((c) => c.id), [
  "new-quick-note", "add-to-inbox", "add-to-daily", "capture-selection-to-inbox",
]);
assert.equal(plugin.ribbons.length, 1);
assert.equal(plugin.lang(), "es");

const { core } = mod;
const layout = core.layoutFromObsidian('{"folder":"Diario","format":"YYYY-MM-DD"}', null, "es");
const cap = { title: "Idea", body: "Comprar pan", tags: ["#casa", "Casa"], at: "2026-01-02T10:30:00" };

const created = core.planCapture(layout, "new", cap, "es", () => false);
console.log("planCapture new   :", JSON.stringify(created));
assert.equal(created.mode, "create");
assert.equal(created.path, "Idea.md");

const dup = core.planCapture(layout, "new", cap, "es", (p) => p.toLowerCase() === "idea.md");
assert.equal(dup.path, "Idea 2.md");

const daily = core.planCapture(layout, "daily", cap, "es", () => true);
console.log("planCapture daily :", JSON.stringify(daily));
assert.equal(daily.path, "Diario/2026-01-02.md");
assert.equal(daily.mode, "append");

const appended = core.applyAppend("# Hoy\n", daily.content);
console.log("applyAppend       :", JSON.stringify(appended));
assert.ok(appended.startsWith("# Hoy\n\n## 10:30"));

const dnp = core.dailyNotePath(layout, "2026-03-04", "es");
console.log("dailyNotePath     :", dnp);
assert.equal(dnp, "Diario/2026-03-04.md");
assert.equal(core.formatMoment("dddd D [de] MMMM", "2026-01-02T10:30:00", "es"), "viernes 2 de enero");
assert.deepEqual(core.normalizeTags(["#A", "a", "b c"]), ["A", "b-c"]);
assert.equal(core.search([{ path: "a.md", title: "Pan", tags: [], preview: "" }], () => null, "pan")[0], 0);
assert.throws(() => core.dailyNotePath(layout, "nope", "es"));

const { smartInsert } = mod;
assert.equal(smartInsert("hola mundo.", "", ""), "Hola mundo.");
assert.equal(smartInsert("Y luego salimos.", "Fuimos al parque", ""), " y luego salimos.");
assert.equal(smartInsert("Otra frase.", "Primera frase.", ""), " Otra frase.");
assert.equal(smartInsert("fin", "texto", " más"), " fin");
assert.equal(smartInsert(", dijo", "hola", ""), ", dijo");
assert.equal(smartInsert("fin", "texto", "más"), " fin ");
console.log("smoke OK");
