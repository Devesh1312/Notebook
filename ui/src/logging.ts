// Forwards UI errors to the backend log (%LOCALAPPDATA%\Notebook\logs).
// Never forwards note content — only messages and stack locations.

import { api } from "./api/client";

let installed = false;

export function installErrorForwarding(): void {
  if (installed) return;
  installed = true;

  window.addEventListener("error", (e) => {
    api.log("error", `uncaught: ${e.message} @ ${e.filename}:${e.lineno}:${e.colno}`);
  });
  window.addEventListener("unhandledrejection", (e) => {
    const r: unknown = e.reason;
    const msg = r instanceof Error ? `${r.message}\n${r.stack ?? ""}` : JSON.stringify(r);
    api.log("error", `unhandled rejection: ${msg}`);
  });

  if (import.meta.env.DEV) {
    const original = console.error.bind(console);
    console.error = (...args: unknown[]) => {
      original(...args);
      api.log("error", args.map((a) => (a instanceof Error ? a.stack ?? a.message : String(a))).join(" "));
    };
  }
}
