# Test strategy & catalogue

**Rule:** every feature adds tests here, and `cargo xtask ci` must pass before it lands.
Old fixtures are never deleted, so backward compatibility is checked forever.

## How to run

```
cargo xtask ci                 # everything (the regression gate)
cargo test --workspace         # Rust only
npm test                       # UI only (Vitest + jsdom)
```

## Layers

| Layer | Where | What it proves |
|---|---|---|
| Domain unit + property | `crates/notebook-domain` | invariants (names, sort keys, nesting, retention) and **every state machine** over all (state × event) pairs; proptest: autosave never forgets an edit |
| Contract (CON-*) | `crates/notebook-testkit/src/contract.rs` | the *same* 24 behavioural tests run against the in-memory fake **and** the SQLite `.note` adapter (Liskov) |
| Service (SVC-*) | `crates/notebook-app/tests/services.rs` | use cases: sections/groups, page moves/copies, recycle bin, tags, image import & renditions |
| Format (FMT-*) | `crates/notebook-storage-sqlite/tests/note_format.rs` | round-trip, single file at rest, identity, refusal to overwrite, newer-version read-only (bytes unchanged), lock, migrations (incl. real v1 → v2), large chunked blobs, backups |
| Security (SEC-*) | across crates and UI | planted triggers, tampered rows, hostile FTS queries, link schemes, CSS values, path traversal, asset URL parsing, decompression bombs, SVG, clipboard XSS, log redaction |
| Fuzz (FUZZ-*) | `content.rs::fuzz`, `note_format.rs::fuzz` | 512 random content trees (safe + idempotent), random/bit-flipped `.note` files never panic |
| Media (PASTE-*) | `crates/notebook-media` | PNG/JPEG/GIF/BMP detection, renditions, transparency, GIF animation kept |
| Platform (PLAT-*) | `crates/notebook-platform` | Documents path (incl. fallbacks), settings atomic/corrupt/oversized, safe file names, backup naming/rotation, recent list |
| App shell | `src-tauri` | storage actor lifecycle/panic isolation, backups, crash journal, CLI `.note` args, asset protocol parsing |
| UI logic (SM-*) | `ui/src/lib/*.test.ts`, `ui/src/editor/*.test.ts` | UI state machines (#3, #5, #7, #9, #10, #11), tree/links/paste helpers, custom-colour storage (only `#rrggbb` kept), mini-toolbar placement / font steps, double-click word selection without the trailing space (`wordAt`, `editor/wordSelect`), table size parsing (`tableSize`: columns × rows within limits), table actions (`editor/tableCommands`: any-size insert, add/delete rows and columns, right-click menu with what cannot apply disabled), sticky typing font (`typingFont`: only listed families/sizes stored; `editor/stickyFont`: new text on an empty line keeps the picked font/size, across Enter; existing text, headings untouched) |
| UI integration (UI-*) | `ui/src/test/app.test.tsx`, `ui/src/components/*.test.tsx` | whole app against a fake backend: boot, theme, add/rename page, delete + undo, search, find bar; UI-07 ribbon colour dropdown is fixed-positioned (not clipped by the ribbon); UI-08 10×8 colour palette + custom colours (picker, remembered, eyedropper); UI-09 mini toolbar over a mouse text selection; picking a font/size remembers it as the typing font; UI-10 Insert → Table size grid (hover, arrow keys, "Insert table…"); UI-11 delete a whole block (hover button or right-click; table right-click menu) after confirming; UI-12 image resize: corner handle (its events kept from ProseMirror's image drag), Picture → Size (width box, Smaller/Larger), block grows to fit a wider image (`editor/ImageNode.test.tsx`, `lib/imageSize`) |
| End-to-end (E2E-*) | `e2e/specs/notebook.e2e.ts` | the **real** `notebook.exe` in WebView2, driven by WebDriver: first launch, typing + autosave, formatting/To Do/auto-link, picture stored and served from the `.note` file, hostile paste neutralised, search, Ctrl+E inside a note does not toggle formatting, delete + undo, theme, persistence across a restart, isolation + no note text in logs |

## End-to-end setup (one time)

| Tool | Install |
|---|---|
| tauri-driver | `cargo install tauri-driver --locked` |
| Edge WebDriver matching WebView2 | `powershell -ExecutionPolicy Bypass -File scripts\get-edgedriver.ps1` (downloads into `.tools\msedgedriver\`, verifies the Microsoft signature) |
| WebdriverIO | already in `devDependencies` (`npm install`) |

Run with `npm run e2e` (builds a debug app first; `E2E_SKIP_BUILD=1` reuses it).
Each run uses a fresh `NOTEBOOK_DATA_DIR` in `e2e\.run\` (last 5 kept), so your real notes,
settings and logs are never touched. WebView2 updates itself: if tests fail with
"session not created", run the download script again. `cargo xtask ci` runs the e2e step
automatically when both drivers are present.

## Manual end-to-end script (run before a release)

1. First launch → `Documents\Notebook\My Notebook.note` is created; window opens in the Windows theme.
2. Click on the page, type text, bold, Ctrl+1 (To Do); Ctrl+N new page; switch back → content is there.
3. Win+Shift+S a screenshot, Ctrl+V → image appears; resize it; Picture tab → Save As.
4. Ctrl+E search a word → result with highlight → click opens the page.
5. View → Tags lists the To Do; delete a page → Undo; Recycle Bin → Restore.
6. Close the window → reopen → everything persisted; `Documents\Notebook\Backups` has a daily backup.
7. Double-click the `.note` file in Explorer while the app runs → same window comes to front.
8. Toggle Windows Settings → Personalization → Colors → app follows live.
