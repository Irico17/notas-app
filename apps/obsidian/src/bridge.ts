// Client of the local voice server of the Notas desktop app.
//
// The app writes <config_dir>/notas/bridge.json = {"port": n, "token": "..."} and listens on
// ws://127.0.0.1:<port>/?token=<token>. Messages (JSON):
//   plugin -> app: {"type":"start"} | {"type":"stop"}
//   app -> plugin: partial{text} | final{text} | level{value} | error{message} | stopped
import { Platform } from "obsidian";

export interface BridgeInfo {
  port: number;
  token: string;
}

export interface DictationHandlers {
  onPartial(text: string): void;
  onFinal(text: string): void;
  onLevel(value: number): void;
  onError(message: string): void;
  onStopped(): void;
  /** The socket closed (after start, or unexpectedly). */
  onClose(): void;
}

export const RELEASES_URL = "https://github.com/Irico17/notas-app/releases";

/** Directory that contains the `notas` config folder, per OS. Desktop only. */
export function configDir(): string | null {
  if (!Platform.isDesktopApp) return null;
  try {
    // Lazy requires: this module is also loaded on mobile, where Node modules do not exist.
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    const os = require("os") as typeof import("os");
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    const path = require("path") as typeof import("path");
    const home = os.homedir();
    if (process.platform === "win32") return process.env.APPDATA ?? path.join(home, "AppData", "Roaming");
    if (process.platform === "darwin") return path.join(home, "Library", "Application Support");
    return process.env.XDG_CONFIG_HOME || path.join(home, ".config");
  } catch {
    return null;
  }
}

/** Reads bridge.json; `null` if the app never ran / is not running / the file is invalid. */
export function readBridge(): BridgeInfo | null {
  const dir = configDir();
  if (!dir) return null;
  try {
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    const fs = require("fs") as typeof import("fs");
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    const path = require("path") as typeof import("path");
    const raw = fs.readFileSync(path.join(dir, "notas", "bridge.json"), "utf8");
    const j = JSON.parse(raw) as Partial<BridgeInfo>;
    if (typeof j.port === "number" && j.port > 0 && typeof j.token === "string") {
      return { port: j.port, token: j.token };
    }
  } catch {
    /* missing or unreadable */
  }
  return null;
}

export class DictationSession {
  private ws: WebSocket | null = null;
  private closed = false;

  private constructor(private readonly handlers: DictationHandlers) {}

  /**
   * Connects and starts dictating. Resolves with the session, or `null` when the app is not
   * reachable (no bridge file, connection refused, timeout).
   */
  static connect(handlers: DictationHandlers, timeoutMs = 3000): Promise<DictationSession | null> {
    const info = readBridge();
    if (!info || typeof WebSocket === "undefined") return Promise.resolve(null);
    const session = new DictationSession(handlers);
    return new Promise((resolve) => {
      let settled = false;
      const finish = (v: DictationSession | null) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        if (!v) session.dispose();
        resolve(v);
      };
      let ws: WebSocket;
      try {
        ws = new WebSocket(`ws://127.0.0.1:${info.port}/?token=${encodeURIComponent(info.token)}`);
      } catch {
        resolve(null);
        return;
      }
      session.ws = ws;
      const timer = setTimeout(() => finish(null), timeoutMs);
      ws.onopen = () => {
        ws.send(JSON.stringify({ type: "start" }));
        finish(session);
      };
      ws.onerror = () => finish(null);
      ws.onclose = () => {
        if (!settled) finish(null);
        else if (!session.closed) {
          session.closed = true;
          handlers.onClose();
        }
      };
      ws.onmessage = (ev: MessageEvent) => session.handle(ev.data);
    });
  }

  private handle(data: unknown): void {
    if (typeof data !== "string") return;
    let m: { type?: string; text?: string; value?: number; message?: string };
    try {
      m = JSON.parse(data);
    } catch {
      return;
    }
    switch (m.type) {
      case "partial":
        this.handlers.onPartial(String(m.text ?? ""));
        break;
      case "final":
        this.handlers.onFinal(String(m.text ?? ""));
        break;
      case "level":
        this.handlers.onLevel(Number(m.value ?? 0));
        break;
      case "error":
        this.handlers.onError(String(m.message ?? ""));
        break;
      case "stopped":
        this.handlers.onStopped();
        break;
    }
  }

  /** Asks the app to stop; the socket closes after `stopped` (or after a short grace period). */
  stop(): void {
    const ws = this.ws;
    if (!ws || this.closed) return;
    try {
      if (ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify({ type: "stop" }));
    } catch {
      /* ignore */
    }
    setTimeout(() => this.dispose(), 2500);
  }

  /** Closes the socket right away. */
  dispose(): void {
    const ws = this.ws;
    this.ws = null;
    if (!ws) return;
    this.closed = true;
    ws.onopen = ws.onerror = ws.onclose = ws.onmessage = null;
    try {
      ws.close();
    } catch {
      /* ignore */
    }
  }
}
