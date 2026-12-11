# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

Notebook is an offline, OneNote-style desktop note app: Rust core + Tauri 2 shell + React/TypeScript/TipTap UI. Windows-first; OS-specific code sits behind traits. Each notebook is one `.note` file (a SQLite database).

## Commands

```
npm install
npx tauri dev                 # run the app (TRACE logs in console + %LOCALAPPDATA%\Notebook\logs)
npx tauri build               # release installers → target\release\bundle\{msi,nsis}
npm run build                 # UI typecheck + vite build into ui/dist — required before cargo builds
                              # src-tauri (tauri::generate_context! embeds it)

cargo xtask ci                # THE regression gate — must pass before any feature lands
cargo test --workspace        # all Rust tests
cargo test -p notebook-domain <name_filter>               # one crate / one test
cargo test -p notebook-storage-sqlite --test note_format  # one integration test file
npm test                      # UI tests (Vitest + jsdom, root = ui/)
npx vitest run --root ui src/lib/dnd.test.ts              # one UI test file (add -t "<name>" for one test)
npm run typecheck             # UI typecheck
npm run e2e                   # real app via tauri-driver + Edge WebDriver (E2E_SKIP_BUILD=1 reuses the debug build)
```

`cargo xtask ci` runs, in order: `cargo fmt --check` → `cargo clippy --workspace --all-targets -D warnings` → Rust tests → UI typecheck → UI tests → `cargo audit` → `npm audit --omit=dev --audit-level=high` (not optional: a high-severity runtime advisory fails the gate) → `cargo deny` → e2e typecheck → e2e. cargo-audit/cargo-deny and e2e are skipped when not installed (e2e needs `tauri-driver` and `.tools\msedgedriver\` from `scripts\get-edgedriver.ps1`; see `docs/testing.md`). Steps are a data table in `xtask/src/main.rs` — add a row to add a step.

`cargo xtask clean` (`xtask/src/clean.rs`) frees disk space by deleting disposable build output: `<profile>/incremental`, `<profile>/bundle`, `target/doc`, `target/tmp`, `node_modules/.vite`. It keeps compiled crates, so builds stay incremental. It runs automatically as npm `predev`/`prebuild` (and so before every `tauri dev`/`tauri build`/`npm run e2e`) and as the first step of `cargo xtask ci`. Never make it delete `ui/dist`: `src-tauri` cannot compile without it. Full wipe: `npm run clean:all` (= `cargo clean`).

Default data locations: notebooks `Documents\Notebook\*.note`, backups `Documents\Notebook\Backups\`, settings `%APPDATA%\Notebook\settings.json`, logs `%LOCALAPPDATA%\Notebook\logs\`, crash journal `%LOCALAPPDATA%\Notebook\recovery\`. `NOTEBOOK_DATA_DIR` relocates every data folder (notebooks, settings, logs, backups) and disables single-instance/window-state; e2e uses it so real user data is never touched.

## Lints and style (enforced)

- Workspace lints: `unsafe_code = forbid`; clippy `unwrap_used`, `expect_used`, `panic`, `indexing_slicing` are **deny**. Use `?`, `.get()`, `unwrap_or`, etc. — even in non-test code paths that "can't fail".
- `rustfmt.toml`: `max_width = 120`, `use_small_heuristics = "Max"`.
- Dependency versions are pinned exactly in `package.json`; shared Rust deps live in `[workspace.dependencies]`.

## Architecture

Hexagonal / ports-and-adapters, layered by crate:

- `crates/notebook-domain` — entities, value objects (`Name`, `SortKey`, ids, `Timestamp`), invariants, and the state machines in `src/machines/`. Pure: no I/O, no dependency on other crates.
- `crates/notebook-app` — use-case services (`services.rs`: `SectionService`, `PageService`, `TagService`, `ImageService`) and **ports** (`ports.rs`: small role traits like `SectionStore`, `PageReader`, `Clock`, …). Also `content.rs`, the ProseMirror-JSON sanitiser, and `redact.rs` for logs. Depends only on the domain.
- `crates/notebook-storage-sqlite` — adapter implementing the storage ports; owns the `.note` format, schema, and migrations.
- `crates/notebook-media` — image sniffing, bounded decoding, renditions (2048px display + 256px thumbnail).
- `crates/notebook-platform` — known folders, settings, safe file names, backup rotation, logging setup.
- `crates/notebook-testkit` — in-memory fakes plus `contract.rs`, a shared contract suite that **both** the fake and the SQLite adapter must pass. A new storage behaviour needs a contract test here, not just an adapter test.
- `src-tauri` — composition root only. Key pieces:
  - `actor.rs`: each open notebook gets a dedicated **storage actor thread** owning the (non-`Sync`) SQLite connection and its services (`NotebookCtx`, using `Rc`). Commands send closures to the actor and await a oneshot reply; panics are isolated per actor.
  - `commands.rs`: thin `#[tauri::command]` controllers — parse ids → delegate to one service on the right actor → map to DTOs (`dto.rs`) / `ApiError`. No business logic here. New commands must be registered in `generate_handler!` in `lib.rs`.
  - `protocol.rs`: the `note-asset://localhost/<notebook-id>/<sha256>[?w=px]` scheme that serves images out of `.note` files.
  - `bootstrap.rs` (lifecycle runner), `notebooks.rs` (open/close, backups, external-open), `journal.rs` (crash journal), `theme.rs`.
- `ui/` — React + TipTap. `ui/src/api/client.ts` is the **only** module that calls `invoke`; components depend on the `NotebookApi` interface, and UI tests swap in `ui/src/test/fakeApi.ts`. Workspace state is in `ui/src/state/workspace.tsx`; editor pieces in `ui/src/editor/`; pure logic/state machines in `ui/src/lib/`.

### State machines

Every stateful flow is an explicit pure transition function `(state, event) → (next state, effects-as-data)` run by a thin runner; invalid events are rejected (logged at WARN / ignored in UI), never panic. Each machine has a test over all (state × event) pairs. `docs/state-machines.md` maps all 14 machines to their code, runner, and tests — consult it before changing lifecycle, autosave, session open, paste, search, undo, dnd, recycle, backup, or theme behaviour. Autosave exists in both Rust (`machines/autosave.rs`) and a UI mirror (`ui/src/lib/autosave.ts`); keep them consistent.

### `.note` format rules (see `docs/note-format.md`)

- SQLite with `application_id = 0x4E4F5445`, `user_version` = schema version (`CURRENT_SCHEMA_VERSION` in the domain session machine; migrations in `notebook-storage-sqlite/src/schema.rs`).
- Migrations are **append-only** — never edit a shipped step; add a new `Migration`. Files are backed up before migrating; files from a newer version open read-only and must never be written.
- Container content is stored as ProseMirror JSON, never HTML, and is re-sanitised on read. Images are content-addressed (SHA-256) and chunked. Ordering uses fractional base-62 `SortKey` strings. Pages carry `rev` for optimistic concurrency (`StoreError::Conflict`).
- Old test fixtures are never deleted, so backward compatibility stays tested.

## Testing conventions

Tests are catalogued by prefix (CON-, SVC-, FMT-, SEC-, FUZZ-, PASTE-, PLAT-, SM-, UI-, E2E-) in `docs/testing.md`; every feature adds tests there. Security-sensitive areas (HTML/clipboard sanitisation, link schemes, CSS values, path traversal, asset URL parsing, decompression bombs, log redaction — no note text in logs) have SEC tests; extend them when touching those paths. See `SECURITY.md` for the threat model.

## Design rules (from the project owner)

SOLID; composition over inheritance (services hold collaborators as fields, e.g. `Rc<dyn Port>`); small role-specific ports; extension by adding rows/handlers rather than editing control flow; detailed `tracing` logging in development; every state handled explicitly. `docs/PLAN.md` is the full design plan (some planned crates such as `notebook-sanitize`/`fuzz/` were folded elsewhere — trust the code over the plan).
