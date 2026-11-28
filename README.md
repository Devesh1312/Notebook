# Notebook

[![CI](https://github.com/Devesh1312/Notebook/actions/workflows/ci.yml/badge.svg)](https://github.com/Devesh1312/Notebook/actions/workflows/ci.yml)

An offline, login-free note-taking app in the style of OneNote, written in Rust (Tauri 2).
Every notebook is a single `.note` file, kept in `Documents\Notebook\` by default.

## Features

| Area | What you get |
|---|---|
| Organisation | Multiple open notebooks · nested section groups · coloured sections · pages and subpages (2 levels) · rename, reorder, move and copy by drag & drop or context menu · sort pages by title / created / modified |
| Page canvas | Click anywhere to type; containers can be moved and resized; title with date/time stamp |
| Rich text | Fonts, sizes, bold/italic/underline/strike, sub/superscript, colour, highlight, clear formatting, headings, quote, code, alignment, indent |
| Lists & tables | Bullets, numbering, To Do checkboxes; tables with header row, add/remove rows and columns, merge/split, cell shading, resizable columns |
| Images | Paste (any size), insert, drag & drop; resize, rotate, alt text, copy, save as; stored once (deduplicated) with fast display renditions |
| Links | URLs auto-linked while typing/pasting, Ctrl+K, Ctrl+click opens; links to other pages (`note://page/…`) |
| Clipboard | Rich HTML (sanitised), plain text, images, image files and URLs; Ctrl+Shift+V pastes plain text |
| Tags | To Do, Important, Question, Idea, Remember for later, Critical + custom tags; Tags pane lists everything tagged |
| Search | Ctrl+E across all open notebooks (ranked, highlighted snippets), Ctrl+F on the page |
| Safety | Autosave (no Save button), undo/redo, Recycle Bin (60 days), daily backups (7 kept), crash journal, integrity checks |
| View | Follows the Windows light/dark theme or forced Light/Dark, zoom, full-page view (F11), print |
| Windows | `.note` file association, single instance (double-clicked files open in the running window), remembers window size |

Full plan: [docs/PLAN.md](docs/PLAN.md) · State machines: [docs/state-machines.md](docs/state-machines.md) ·
File format: [docs/note-format.md](docs/note-format.md) · Security: [SECURITY.md](SECURITY.md) ·
Tests: [docs/testing.md](docs/testing.md)

## Run & build

```
npm install
npx tauri dev       # development: TRACE logs in the console + %LOCALAPPDATA%\Notebook\logs
npx tauri build     # release installers: target\release\bundle\{msi,nsis}
```

## Regression gate (must pass for every feature)

```
cargo xtask ci
```
fmt → clippy (`-D warnings`) → all Rust tests (unit, contract, integration, property/fuzz) →
UI typecheck → UI tests → `cargo audit` → `npm audit` → `cargo deny` → end-to-end tests on the real app (when the drivers are installed; see docs/testing.md).

## Where things are stored

| What | Where |
|---|---|
| Notebooks | `Documents\Notebook\*.note` |
| Backups | `Documents\Notebook\Backups\` |
| Settings | `%APPDATA%\Notebook\settings.json` |
| Logs | `%LOCALAPPDATA%\Notebook\logs\` (Help → Open logs folder) |
| Crash journal | `%LOCALAPPDATA%\Notebook\recovery\` |

## Architecture

| Crate / folder | Role |
|---|---|
| `crates/notebook-domain` | Entities, invariants, state machines. Pure, no I/O. |
| `crates/notebook-app` | Ports (traits), services (use cases), content sanitiser. Depends only on the domain. |
| `crates/notebook-storage-sqlite` | The `.note` format; implements the storage ports. |
| `crates/notebook-media` | Image sniffing, bounded decoding, renditions. |
| `crates/notebook-platform` | Known folders, settings, safe file names, backups, logging. |
| `crates/notebook-testkit` | In-memory fakes + the contract suite every storage adapter must pass. |
| `src-tauri` | Composition root: storage actors, lifecycle, theme, protocol, thin commands. |
| `ui/` | React + TypeScript + TipTap. `api/client.ts` is the only module that calls the backend. |
| `xtask` | `cargo xtask ci`. |

Design rules: SOLID, composition over inheritance (services hold their collaborators as fields),
loose coupling (UI ↔ typed API; services ↔ ports), and every stateful flow is an explicit, tested state machine.
