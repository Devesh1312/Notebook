# Security review & threat model

Notebook is offline-only and has no accounts, so the realistic threats are:
**hostile files** (a `.note` someone sends you), **hostile clipboard content**
(pasted web pages), **hostile links**, and **local data loss/corruption**.

## Trust boundaries

| Boundary | Untrusted input | Defences (code) |
|---|---|---|
| `.note` file → app | every byte of the file | identity check (`application_id`), version gate (newer ⇒ read-only, never written), `quick_check`, refusal of planted triggers/views, `trusted_schema=OFF`, per-value size limit, no `ATTACH`; every row re-validated into domain types (`store.rs`); content re-sanitised on load (`content.rs`) |
| Clipboard / drag-drop → editor | HTML, text, files | DOMPurify allow-list (`ui/src/lib/paste.ts`) → editor schema (only known nodes/marks) → Rust sanitiser on save; remote `<img>` never fetched; SVG rejected |
| Image bytes → decoder | any bytes | magic-byte sniffing (`infer`), raster formats only, `image::Limits` (40 000 px side, 1 GiB alloc) — decompression bombs refused; renditions re-encoded (EXIF/GPS dropped) |
| Links → OS | `href` strings | allow-list `http`, `https`, `mailto`, `note://page/<uuid>`; checked in UI (`links.ts`), sanitiser (`is_safe_href`) and again in `open_url` |
| Webview → backend | IPC arguments | thin commands parse every id as a UUID, enforce sizes (titles ≤ 1000 chars, images ≤ 2 GiB, search ≤ 500 chars, logs ≤ 2000 chars) |
| Asset URLs | `note-asset://…/<nb>/<hash>` | strict parser (36-char id, 64-hex hash, no extra segments), `nosniff`, `Content-Security-Policy: default-src 'none'` on responses |
| Paths | notebook names, journal ids | `safe_stem` (no separators, `..`, reserved device names), journal files named only from parsed UUIDs, `open_folder` limited to the app's own folders |

## Checklist (from the plan) — status

1. **Untrusted `.note` files** — ✅ `fmt_*`, `sec_planted_trigger_is_rejected`, `sec_tampered_rows_are_reported_as_corrupt_not_panics`, `fuzz_open_random_or_damaged_files_never_panics`
2. **XSS** — ✅ content is ProseMirror JSON rendered through the schema (no `innerHTML`); strict CSP (`script-src 'self'`, `object-src 'none'`, `frame-src 'none'`, `base-uri 'none'`, `form-action 'none'`), `freezePrototype`; tests `sec_unknown_nodes_marks_and_attrs_are_stripped`, `fuzz_analyze_random_trees_is_safe_and_idempotent`, UI `paste sanitising (SEC / PASTE)`
3. **Tauri capabilities** — ✅ the UI may only call our commands and listen to events; no `fs`/`shell`/`http` plugins exposed; dialogs and the opener are driven from Rust
4. **Links** — ✅ scheme allow-list in three layers; tests `sec_link_schemes_are_allow_listed`, UI `links (SEC)`
5. **Images** — ✅ `sec_svg_and_non_images_are_rejected`, `sec_decompression_bomb_is_refused_without_allocating`
6. **SQL / FTS** — ✅ only bound parameters; FTS input quoted (`fts_query`); `con_search_handles_hostile_queries`, `sec_search_with_hostile_queries_never_errors_on_real_fts`
7. **Memory & panics** — ✅ `#![forbid(unsafe_code)]` (workspace lint), clippy denies `unwrap`/`expect`/`panic`/indexing outside tests; storage jobs run under `catch_unwind`; panic hook logs
8. **Integrity** — ✅ exclusive lock, transactions, atomic settings/journal writes, backup before every migration, daily backups (7 kept), crash journal
9. **Privacy** — ✅ logs carry ids/sizes/counts only (`Redacted`, `sec_redacted_never_prints_content`); nothing leaves the machine (no network code at all)
10. **Supply chain** — ✅ `cargo audit`, `cargo deny` (licences, advisories, sources) and `npm audit` in `cargo xtask ci`; lockfiles committed
11. **Fuzzing** — ✅ property-based fuzzers run on every `cargo test` (sanitiser, file open). Coverage-guided `cargo-fuzz` needs a nightly toolchain and is a future addition.

## Hardening from the final code sweep
- Blocks whose stored content fails the editor schema open **locked read-only** instead of being silently replaced by an empty block (prevents data loss from damaged files).
- Page titles drop control and bidi-override characters (spoofing).
- The image protocol answers cross-origin reads only for the app's own origin (was `*`).
- Concurrent settings writes are serialised (no torn `settings.json`).
- Old crash-journal entries (> 30 days) are pruned at startup.

## Known limitations
- A `.note` file is **not encrypted** (password-protected sections were deferred). Protect sensitive notebooks with BitLocker/EFS.
- `style-src 'unsafe-inline'` is allowed for the editor's inline styles (colours/sizes come only from validated values).
- A `.note` file on read-only media (write-protected USB, CD) cannot be opened; there is no read-only fallback yet.
- Deleted section groups leave small hidden rows in the file (their sections are purged normally).
- Ordering keys grow when an item is repeatedly inserted at the *same* spot; after thousands of such moves a move fails with an error (no automatic re-numbering yet).
- WebdriverIO's dev-only dependencies carry moderate `npm audit` advisories; they are not part of the shipped app (`npm audit --omit=dev` is clean).

## Reporting
This is a personal project; open an issue or contact the maintainer privately.
