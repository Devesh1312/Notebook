# The `.note` file format

A `.note` file is **one SQLite 3 database file** holding one notebook: its
section groups, sections, pages, page content, images and tags.

| Property | Value |
|---|---|
| Identity | `PRAGMA application_id = 0x4E4F5445` ("NOTE"); anything else is rejected |
| Version | `PRAGMA user_version` = schema version (currently **2**) |
| Metadata | `meta(key, value)`: `name`, `notebook_id` (UUIDv7), `format_version`, `app_version_created` |
| Journal | rollback journal (`journal_mode=DELETE`), so the file is self-contained at rest |
| Durability | `synchronous=FULL`; every save is one transaction |
| Concurrency | `locking_mode=EXCLUSIVE` while open — one app instance per file |

## Tables (v2)

| Table | Purpose |
|---|---|
| `section_group(id, parent_id, name, sort_key, deleted_at)` | nested folders of sections |
| `section(id, group_id, name, color, sort_key, deleted_at)` | colour = `#RRGGBB` |
| `page(id, section_id, parent_page_id, level 0–2, title, sort_key, created_at, modified_at, deleted_at, rev)` | `rev` = optimistic concurrency |
| `container(id, page_id, kind, x, y, width, z, content_json, plain_text, rev)` | free-positioned blocks; content is **ProseMirror JSON**, never HTML |
| `blob(hash, mime, byte_len, width, height, created_at)` + `blob_chunk(hash, idx, data)` | images of any size, content-addressed (SHA-256), 4 MiB chunks |
| `rendition(hash, max_dim, mime, data)` | 2048 px display copy and 256 px thumbnail |
| `blob_ref(container_id, hash)` | which containers use which images (garbage collection) |
| `tag_def(id, name, icon, color)` / `tag_item(container_id, idx, tag, text, done)` | custom tags / tagged paragraphs |
| `page_fts` (FTS5, `unicode61 remove_diacritics 2`) | full-text search over titles and text |

Ordering uses fractional base-62 `sort_key` strings: moving an item rewrites one row.
Deleted items carry `deleted_at` and are purged after 60 days.

## Compatibility rules
- Migrations are append-only; shipped steps are never edited.
- Before migrating, the file is copied to `Documents\Notebook\Backups\<name>.pre-v<N>.note`.
- A file from a **newer** app version opens read-only and is never modified.
- Every value read from a file is re-validated; content is re-sanitised before display.
