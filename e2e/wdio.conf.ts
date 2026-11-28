// End-to-end tests: drive the real Notebook.exe through tauri-driver + Edge WebDriver.
//
// Every run uses a fresh NOTEBOOK_DATA_DIR under e2e/.run/, so your real
// Documents\Notebook, settings and logs are never touched.

import { spawn, spawnSync, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, "..");
const exe = process.platform === "win32" ? ".exe" : "";
const app = path.join(root, "target", "debug", `notebook${exe}`);
const nativeDriver = process.env.MSEDGEDRIVER ?? path.join(root, ".tools", "msedgedriver", `msedgedriver${exe}`);
const tauriDriver = process.env.TAURI_DRIVER ?? path.join(os.homedir(), ".cargo", "bin", `tauri-driver${exe}`);

export const dataDir = path.join(here, ".run", new Date().toISOString().replace(/[:.]/g, "-"));
process.env.NOTEBOOK_DATA_DIR = dataDir;

let driver: ChildProcess | undefined;

export const config: WebdriverIO.Config = {
  runner: "local",
  specs: ["./specs/**/*.e2e.ts"],
  maxInstances: 1,
  hostname: "127.0.0.1",
  port: 4444,
  capabilities: [{ maxInstances: 1, "tauri:options": { application: app } } as WebdriverIO.Capabilities],
  logLevel: "warn",
  framework: "mocha",
  reporters: ["spec"],
  mochaOpts: { ui: "bdd", timeout: 120_000 },
  waitforTimeout: 15_000,

  // Build the app once (debug, no installers) with the production UI bundle.
  onPrepare() {
    for (const [what, p] of [["tauri-driver", tauriDriver], ["msedgedriver", nativeDriver]] as const) {
      if (!fs.existsSync(p)) throw new Error(`${what} not found at ${p} (see docs/testing.md)`);
    }
    if (process.env.E2E_SKIP_BUILD !== "1") {
      const r = spawnSync("npx", ["tauri", "build", "--debug", "--no-bundle"], { cwd: root, stdio: "inherit", shell: true });
      if (r.status !== 0) throw new Error("app build failed");
    }
    // Keep only the 5 most recent run folders.
    const runs = path.join(here, ".run");
    if (fs.existsSync(runs)) {
      for (const old of fs.readdirSync(runs).sort().reverse().slice(4)) fs.rmSync(path.join(runs, old), { recursive: true, force: true });
    }
    fs.mkdirSync(dataDir, { recursive: true });
  },

  // tauri-driver launches the app; the app inherits NOTEBOOK_DATA_DIR from here.
  beforeSession() {
    driver = spawn(tauriDriver, ["--native-driver", nativeDriver], {
      stdio: [null, process.stdout, process.stderr],
      env: { ...process.env, NOTEBOOK_DATA_DIR: dataDir },
    });
  },

  afterSession() {
    driver?.kill();
  },
};
