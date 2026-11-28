//! `SqliteNotebook`: implements every storage port over one `.note` connection.
//!
//! All SQL uses bound parameters — no string-built queries with user data.

use crate::error::{corrupt, map, SqlResultExt};
use crate::schema::CHUNK_SIZE;
use notebook_app::{
    BlobHash, BlobInfo, BlobStore, ContentIndex, PageReader, PageWriter, Placement, SearchHit, SearchIndex,
    SectionGroupStore, SectionStore, StoreError, StoreResult, TagDef, TagHit, TagIndex,
};
use notebook_domain::{
    Container, ContainerId, ContainerKind, Name, Page, PageId, Section, SectionGroup, SectionGroupId, SectionId,
    SortKey, Timestamp, MAX_PAGE_LEVEL,
};
use rusqlite::{params, Connection, OptionalExtension, Row};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tracing::{debug, instrument, warn};

pub struct SqliteNotebook {
    pub(crate) conn: Connection,
    pub(crate) path: PathBuf,
    pub(crate) read_only: bool,
}

impl std::fmt::Debug for SqliteNotebook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SqliteNotebook").field("path", &self.path).field("read_only", &self.read_only).finish()
    }
}

const PAGE_TREE: &str =
    "WITH RECURSIVE tree(id) AS (SELECT ?1 UNION ALL SELECT p.id FROM page p JOIN tree t ON p.parent_page_id = t.id)";
const GROUP_TREE: &str = "WITH RECURSIVE tree(id) AS (SELECT ?1 UNION ALL SELECT g.id FROM section_group g JOIN tree t ON g.parent_id = t.id)";
/// A page is visible iff neither it nor its section is deleted.
const VISIBLE: &str = "p.deleted_at IS NULL AND s.deleted_at IS NULL";

impl SqliteNotebook {
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    #[must_use]
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    fn meta(&self, key: &str) -> StoreResult<Option<String>> {
        self.conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).optional().store()
    }

    /// Notebook display name stored in `meta`.
    pub fn notebook_name(&self) -> StoreResult<String> {
        self.meta("name")?.ok_or_else(|| corrupt("notebook name"))
    }

    /// Stable notebook id stored in `meta`.
    pub fn notebook_id(&self) -> StoreResult<notebook_domain::NotebookId> {
        self.meta("notebook_id")?.and_then(|s| s.parse().ok()).ok_or_else(|| corrupt("notebook id"))
    }

    pub fn rename_notebook(&self, name: &Name) -> StoreResult<()> {
        self.writable()?;
        self.conn.execute("UPDATE meta SET value = ?1 WHERE key = 'name'", [name.as_str()]).store()?;
        Ok(())
    }

    /// Write a consistent snapshot to `dest` (SQLite Online Backup API); safe while open.
    #[instrument(skip(self))]
    pub fn backup_to(&self, dest: &Path) -> StoreResult<()> {
        let mut out = Connection::open(dest).store()?;
        let backup = rusqlite::backup::Backup::new(&self.conn, &mut out).store()?;
        backup.run_to_completion(256, std::time::Duration::ZERO, None).store()?;
        Ok(())
    }

    /// Close and release the exclusive lock, reporting any flush error.
    pub fn close(self) -> StoreResult<()> {
        self.conn.close().map_err(|(_, e)| map(e))
    }

    fn writable(&self) -> StoreResult<()> {
        if self.read_only {
            Err(StoreError::ReadOnly)
        } else {
            Ok(())
        }
    }

    fn refresh_fts(&self, page: PageId) -> StoreResult<()> {
        let id = page.to_string();
        self.conn.execute("DELETE FROM page_fts WHERE page_id = ?1", [&id]).store()?;
        self.conn
            .execute(
                "INSERT INTO page_fts (title, body, page_id)
                 SELECT p.title, COALESCE((SELECT group_concat(c.plain_text, char(10)) FROM container c WHERE c.page_id = p.id), ''), p.id
                 FROM page p WHERE p.id = ?1",
                [&id],
            )
            .store()?;
        Ok(())
    }

    fn touch_page(&self, page: PageId, now: Timestamp) -> StoreResult<()> {
        self.conn
            .execute("UPDATE page SET modified_at = ?2 WHERE id = ?1", params![page.to_string(), now.0])
            .store()?;
        Ok(())
    }

    fn expect_changed(n: usize, what: &'static str) -> StoreResult<()> {
        if n == 0 {
            Err(StoreError::NotFound(what))
        } else {
            Ok(())
        }
    }
}

// ── row decoding: re-validate everything coming from the (untrusted) file ──

fn parse_id<T: std::str::FromStr>(s: &str, what: &str) -> StoreResult<T> {
    s.parse().map_err(|_| corrupt(what))
}

fn rev(v: i64) -> StoreResult<u64> {
    u64::try_from(v).map_err(|_| corrupt("revision"))
}

fn rev_i(v: u64) -> StoreResult<i64> {
    i64::try_from(v).map_err(|_| StoreError::Invalid("revision".into()))
}

fn sort_key(s: &str) -> StoreResult<SortKey> {
    SortKey::parse(s).map_err(|_| corrupt("sort key"))
}

/// Only `#RRGGBB` reaches the UI (prevents CSS injection via colour strings).
fn valid_color(s: &str) -> Option<String> {
    let hex = s.strip_prefix('#')?;
    (hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| s.to_owned())
}

const SECTION_COLS: &str = "id, name, color, sort_key, deleted_at, group_id";
type RawSection = (String, String, String, String, Option<i64>, Option<String>);
fn raw_section(r: &Row<'_>) -> rusqlite::Result<RawSection> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
}
fn section_from(r: RawSection) -> StoreResult<Section> {
    Ok(Section {
        id: parse_id(&r.0, "section id")?,
        name: Name::parse(&r.1).map_err(|_| corrupt("section name"))?,
        color: valid_color(&r.2).ok_or_else(|| corrupt("section color"))?,
        sort_key: sort_key(&r.3)?,
        deleted_at: r.4.map(Timestamp),
        group_id: r.5.as_deref().map(|g| parse_id(g, "group id")).transpose()?,
    })
}

const GROUP_COLS: &str = "id, parent_id, name, sort_key, deleted_at";
type RawGroup = (String, Option<String>, String, String, Option<i64>);
fn raw_group(r: &Row<'_>) -> rusqlite::Result<RawGroup> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
}
fn group_from(r: RawGroup) -> StoreResult<SectionGroup> {
    Ok(SectionGroup {
        id: parse_id(&r.0, "group id")?,
        parent_id: r.1.as_deref().map(|g| parse_id(g, "group id")).transpose()?,
        name: Name::parse(&r.2).map_err(|_| corrupt("group name"))?,
        sort_key: sort_key(&r.3)?,
        deleted_at: r.4.map(Timestamp),
    })
}

const PAGE_COLS: &str =
    "id, section_id, parent_page_id, level, title, sort_key, created_at, modified_at, deleted_at, rev";
type RawPage = (String, String, Option<String>, i64, String, String, i64, i64, Option<i64>, i64);
fn raw_page(r: &Row<'_>) -> rusqlite::Result<RawPage> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?))
}
fn page_from(r: RawPage) -> StoreResult<Page> {
    let level = u8::try_from(r.3).ok().filter(|l| *l <= MAX_PAGE_LEVEL).ok_or_else(|| corrupt("page level"))?;
    Ok(Page {
        id: parse_id(&r.0, "page id")?,
        section_id: parse_id(&r.1, "section id")?,
        parent_page_id: r.2.as_deref().map(|s| parse_id(s, "parent page id")).transpose()?,
        level,
        title: r.4,
        sort_key: sort_key(&r.5)?,
        created_at: Timestamp(r.6),
        modified_at: Timestamp(r.7),
        deleted_at: r.8.map(Timestamp),
        rev: rev(r.9)?,
    })
}

type RawContainer = (String, String, String, f64, f64, f64, i64, String, i64);
fn raw_container(r: &Row<'_>) -> rusqlite::Result<RawContainer> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?))
}
fn container_from(r: RawContainer) -> StoreResult<Container> {
    let mut c = Container {
        id: parse_id(&r.0, "container id")?,
        page_id: parse_id(&r.1, "page id")?,
        kind: ContainerKind::parse(&r.2).ok_or_else(|| corrupt("container kind"))?,
        x: r.3,
        y: r.4,
        width: r.5,
        z: i32::try_from(r.6).map_err(|_| corrupt("z-order"))?,
        content_json: r.7,
        rev: rev(r.8)?,
    };
    c.clamp_geometry();
    Ok(c)
}

fn collect<T, R>(
    rows: impl Iterator<Item = rusqlite::Result<R>>,
    f: impl Fn(R) -> StoreResult<T>,
) -> StoreResult<Vec<T>> {
    rows.map(|r| r.map_err(map).and_then(&f)).collect()
}

impl SectionStore for SqliteNotebook {
    fn insert_section(&self, s: &Section) -> StoreResult<()> {
        self.writable()?;
        self.conn
            .execute(
                &format!("INSERT INTO section ({SECTION_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6)"),
                params![
                    s.id.to_string(),
                    s.name.as_str(),
                    s.color,
                    s.sort_key.as_str(),
                    s.deleted_at.map(|t| t.0),
                    s.group_id.map(|g| g.to_string())
                ],
            )
            .store()?;
        Ok(())
    }

    fn list_sections(&self) -> StoreResult<Vec<Section>> {
        let sql = format!("SELECT {SECTION_COLS} FROM section WHERE deleted_at IS NULL ORDER BY sort_key, id");
        let mut st = self.conn.prepare_cached(&sql).store()?;
        let rows = st.query_map([], raw_section).store()?;
        collect(rows, section_from)
    }

    fn get_section(&self, id: SectionId) -> StoreResult<Section> {
        let sql = format!("SELECT {SECTION_COLS} FROM section WHERE id = ?1");
        let raw = self
            .conn
            .query_row(&sql, [id.to_string()], raw_section)
            .optional()
            .store()?
            .ok_or(StoreError::NotFound("section"))?;
        section_from(raw)
    }

    fn rename_section(&self, id: SectionId, name: &Name) -> StoreResult<()> {
        self.writable()?;
        let n = self
            .conn
            .execute("UPDATE section SET name = ?2 WHERE id = ?1", params![id.to_string(), name.as_str()])
            .store()?;
        Self::expect_changed(n, "section")
    }

    fn set_section_color(&self, id: SectionId, color: &str) -> StoreResult<()> {
        self.writable()?;
        let color = valid_color(color).ok_or_else(|| StoreError::Invalid("colour".into()))?;
        let n =
            self.conn.execute("UPDATE section SET color = ?2 WHERE id = ?1", params![id.to_string(), color]).store()?;
        Self::expect_changed(n, "section")
    }

    fn move_section(&self, id: SectionId, group: Option<SectionGroupId>, key: &SortKey) -> StoreResult<()> {
        self.writable()?;
        let n = self
            .conn
            .execute(
                "UPDATE section SET group_id = ?2, sort_key = ?3 WHERE id = ?1",
                params![id.to_string(), group.map(|g| g.to_string()), key.as_str()],
            )
            .store()?;
        Self::expect_changed(n, "section")
    }

    fn set_section_deleted(&self, id: SectionId, at: Option<Timestamp>) -> StoreResult<()> {
        self.writable()?;
        let n = self
            .conn
            .execute("UPDATE section SET deleted_at = ?2 WHERE id = ?1", params![id.to_string(), at.map(|t| t.0)])
            .store()?;
        Self::expect_changed(n, "section")
    }

    fn list_deleted_sections(&self) -> StoreResult<Vec<Section>> {
        let sql = format!("SELECT {SECTION_COLS} FROM section WHERE deleted_at IS NOT NULL ORDER BY deleted_at");
        let mut st = self.conn.prepare_cached(&sql).store()?;
        let rows = st.query_map([], raw_section).store()?;
        collect(rows, section_from)
    }

    fn purge_section(&self, id: SectionId) -> StoreResult<()> {
        self.writable()?;
        self.get_section(id)?;
        let tx = self.conn.unchecked_transaction().store()?;
        tx.execute(
            "DELETE FROM page_fts WHERE page_id IN (SELECT id FROM page WHERE section_id = ?1)",
            [id.to_string()],
        )
        .store()?;
        // FK cascades: pages → containers → tag items / blob refs.
        tx.execute("DELETE FROM section WHERE id = ?1", [id.to_string()]).store()?;
        tx.commit().store()
    }
}

impl SectionGroupStore for SqliteNotebook {
    fn insert_group(&self, g: &SectionGroup) -> StoreResult<()> {
        self.writable()?;
        self.conn
            .execute(
                &format!("INSERT INTO section_group ({GROUP_COLS}) VALUES (?1, ?2, ?3, ?4, ?5)"),
                params![
                    g.id.to_string(),
                    g.parent_id.map(|p| p.to_string()),
                    g.name.as_str(),
                    g.sort_key.as_str(),
                    g.deleted_at.map(|t| t.0)
                ],
            )
            .store()?;
        Ok(())
    }

    fn list_groups(&self) -> StoreResult<Vec<SectionGroup>> {
        let sql = format!("SELECT {GROUP_COLS} FROM section_group WHERE deleted_at IS NULL ORDER BY sort_key, id");
        let mut st = self.conn.prepare_cached(&sql).store()?;
        let rows = st.query_map([], raw_group).store()?;
        collect(rows, group_from)
    }

    fn get_group(&self, id: SectionGroupId) -> StoreResult<SectionGroup> {
        let sql = format!("SELECT {GROUP_COLS} FROM section_group WHERE id = ?1");
        let raw = self
            .conn
            .query_row(&sql, [id.to_string()], raw_group)
            .optional()
            .store()?
            .ok_or(StoreError::NotFound("section group"))?;
        group_from(raw)
    }

    fn rename_group(&self, id: SectionGroupId, name: &Name) -> StoreResult<()> {
        self.writable()?;
        let n = self
            .conn
            .execute("UPDATE section_group SET name = ?2 WHERE id = ?1", params![id.to_string(), name.as_str()])
            .store()?;
        Self::expect_changed(n, "section group")
    }

    fn move_group(&self, id: SectionGroupId, parent: Option<SectionGroupId>, key: &SortKey) -> StoreResult<()> {
        self.writable()?;
        let n = self
            .conn
            .execute(
                "UPDATE section_group SET parent_id = ?2, sort_key = ?3 WHERE id = ?1",
                params![id.to_string(), parent.map(|p| p.to_string()), key.as_str()],
            )
            .store()?;
        Self::expect_changed(n, "section group")
    }

    fn set_group_deleted(&self, id: SectionGroupId, at: Option<Timestamp>) -> StoreResult<()> {
        self.writable()?;
        self.get_group(id)?;
        let tx = self.conn.unchecked_transaction().store()?;
        let p = params![id.to_string(), at.map(|t| t.0)];
        tx.execute(&format!("{GROUP_TREE} UPDATE section_group SET deleted_at = ?2 WHERE id IN tree"), p).store()?;
        tx.execute(&format!("{GROUP_TREE} UPDATE section SET deleted_at = ?2 WHERE group_id IN tree"), p).store()?;
        tx.commit().store()
    }
}

impl PageReader for SqliteNotebook {
    fn list_pages(&self, section: SectionId) -> StoreResult<Vec<Page>> {
        let sql =
            format!("SELECT {PAGE_COLS} FROM page WHERE section_id = ?1 AND deleted_at IS NULL ORDER BY sort_key, id");
        let mut st = self.conn.prepare_cached(&sql).store()?;
        let rows = st.query_map([section.to_string()], raw_page).store()?;
        collect(rows, page_from)
    }

    fn get_page(&self, id: PageId) -> StoreResult<Page> {
        let sql = format!("SELECT {PAGE_COLS} FROM page WHERE id = ?1");
        let raw = self
            .conn
            .query_row(&sql, [id.to_string()], raw_page)
            .optional()
            .store()?
            .ok_or(StoreError::NotFound("page"))?;
        page_from(raw)
    }

    fn list_containers(&self, page: PageId) -> StoreResult<Vec<Container>> {
        let mut st = self
            .conn
            .prepare_cached(
                "SELECT id, page_id, kind, x, y, width, z, content_json, rev FROM container WHERE page_id = ?1 ORDER BY z, id",
            )
            .store()?;
        let rows = st.query_map([page.to_string()], raw_container).store()?;
        collect(rows, container_from)
    }

    fn list_deleted_pages(&self) -> StoreResult<Vec<Page>> {
        let sql = format!("SELECT {PAGE_COLS} FROM page WHERE deleted_at IS NOT NULL ORDER BY deleted_at, sort_key");
        let mut st = self.conn.prepare_cached(&sql).store()?;
        let rows = st.query_map([], raw_page).store()?;
        collect(rows, page_from)
    }
}

impl PageWriter for SqliteNotebook {
    #[instrument(skip(self, p), fields(page_id = %p.id))]
    fn insert_page(&self, p: &Page) -> StoreResult<()> {
        self.writable()?;
        self.get_section(p.section_id)?;
        let tx = self.conn.unchecked_transaction().store()?;
        tx.execute(
            &format!("INSERT INTO page ({PAGE_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"),
            params![
                p.id.to_string(),
                p.section_id.to_string(),
                p.parent_page_id.map(|i| i.to_string()),
                i64::from(p.level),
                p.title,
                p.sort_key.as_str(),
                p.created_at.0,
                p.modified_at.0,
                p.deleted_at.map(|t| t.0),
                rev_i(p.rev)?,
            ],
        )
        .store()?;
        self.refresh_fts(p.id)?;
        tx.commit().store()
    }

    fn rename_page(&self, id: PageId, title: &str, expected_rev: u64, now: Timestamp) -> StoreResult<u64> {
        self.writable()?;
        let tx = self.conn.unchecked_transaction().store()?;
        let current = self.get_page(id)?.rev;
        if current != expected_rev {
            return Err(StoreError::Conflict { expected: expected_rev, actual: current });
        }
        let next = current + 1;
        tx.execute(
            "UPDATE page SET title = ?2, rev = ?3, modified_at = ?4 WHERE id = ?1",
            params![id.to_string(), title, rev_i(next)?, now.0],
        )
        .store()?;
        self.refresh_fts(id)?;
        tx.commit().store()?;
        Ok(next)
    }

    #[instrument(skip(self, c, ix), fields(container_id = %c.id, bytes = c.content_json.len()))]
    fn upsert_container(
        &self,
        c: &Container,
        ix: &ContentIndex,
        expected: Option<u64>,
        now: Timestamp,
    ) -> StoreResult<u64> {
        self.writable()?;
        let tx = self.conn.unchecked_transaction().store()?;
        self.get_page(c.page_id)?;
        let current: Option<i64> = tx
            .query_row("SELECT rev FROM container WHERE id = ?1", [c.id.to_string()], |r| r.get(0))
            .optional()
            .store()?;
        let current = current.map(rev).transpose()?;
        let next = match (current, expected) {
            (None, None) => 1,
            (Some(cur), Some(exp)) if cur == exp => cur + 1,
            (Some(cur), exp) => return Err(StoreError::Conflict { expected: exp.unwrap_or(0), actual: cur }),
            (None, Some(_)) => return Err(StoreError::NotFound("container")),
        };
        let cid = c.id.to_string();
        tx.execute(
            "INSERT INTO container (id, page_id, kind, x, y, width, z, content_json, plain_text, rev)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET kind = excluded.kind, x = excluded.x, y = excluded.y,
               width = excluded.width, z = excluded.z, content_json = excluded.content_json,
               plain_text = excluded.plain_text, rev = excluded.rev",
            params![
                cid,
                c.page_id.to_string(),
                c.kind.as_str(),
                c.x,
                c.y,
                c.width,
                c.z,
                c.content_json,
                ix.text,
                rev_i(next)?
            ],
        )
        .store()?;
        tx.execute("DELETE FROM tag_item WHERE container_id = ?1", [&cid]).store()?;
        {
            let mut st = tx
                .prepare_cached("INSERT INTO tag_item (container_id, idx, tag, text, done) VALUES (?1, ?2, ?3, ?4, ?5)")
                .store()?;
            for (i, t) in ix.tags.iter().enumerate() {
                st.execute(params![cid, i64::try_from(i).unwrap_or(i64::MAX), t.tag, t.text, t.done]).store()?;
            }
        }
        tx.execute("DELETE FROM blob_ref WHERE container_id = ?1", [&cid]).store()?;
        {
            // Only blobs that exist can be referenced (FK); unknown hashes are ignored.
            let mut st = tx
                .prepare_cached(
                    "INSERT OR IGNORE INTO blob_ref (container_id, hash) SELECT ?1, hash FROM blob WHERE hash = ?2",
                )
                .store()?;
            for h in &ix.images {
                st.execute(params![cid, h.as_str()]).store()?;
            }
        }
        self.touch_page(c.page_id, now)?;
        self.refresh_fts(c.page_id)?;
        tx.commit().store()?;
        debug!(rev = next, "container upserted");
        Ok(next)
    }

    fn delete_container(&self, id: ContainerId, now: Timestamp) -> StoreResult<()> {
        self.writable()?;
        let tx = self.conn.unchecked_transaction().store()?;
        let page: Option<String> = tx
            .query_row("SELECT page_id FROM container WHERE id = ?1", [id.to_string()], |r| r.get(0))
            .optional()
            .store()?;
        let page: PageId = parse_id(&page.ok_or(StoreError::NotFound("container"))?, "page id")?;
        tx.execute("DELETE FROM container WHERE id = ?1", [id.to_string()]).store()?;
        self.touch_page(page, now)?;
        self.refresh_fts(page)?;
        tx.commit().store()
    }

    fn place_pages(&self, placements: &[Placement], now: Timestamp) -> StoreResult<()> {
        self.writable()?;
        let tx = self.conn.unchecked_transaction().store()?;
        for pl in placements {
            if pl.level > MAX_PAGE_LEVEL {
                return Err(StoreError::Invalid("page level".into()));
            }
            self.get_section(pl.section_id)?;
            let n = tx
                .execute(
                    "UPDATE page SET section_id = ?2, parent_page_id = ?3, level = ?4, sort_key = ?5, modified_at = ?6 WHERE id = ?1",
                    params![
                        pl.id.to_string(),
                        pl.section_id.to_string(),
                        pl.parent_page_id.map(|p| p.to_string()),
                        i64::from(pl.level),
                        pl.sort_key.as_str(),
                        now.0
                    ],
                )
                .store()?;
            Self::expect_changed(n, "page")?; // drops `tx` → rollback
        }
        tx.commit().store()
    }

    fn set_page_deleted(&self, id: PageId, at: Option<Timestamp>) -> StoreResult<()> {
        self.writable()?;
        self.get_page(id)?;
        self.conn
            .execute(
                &format!("{PAGE_TREE} UPDATE page SET deleted_at = ?2 WHERE id IN tree"),
                params![id.to_string(), at.map(|t| t.0)],
            )
            .store()?;
        Ok(())
    }

    fn purge_page(&self, id: PageId) -> StoreResult<()> {
        self.writable()?;
        self.get_page(id)?;
        let tx = self.conn.unchecked_transaction().store()?;
        tx.execute(&format!("{PAGE_TREE} DELETE FROM page_fts WHERE page_id IN tree"), [id.to_string()]).store()?;
        // FK cascades remove subpages, containers, blob refs and tag items.
        tx.execute("DELETE FROM page WHERE id = ?1", [id.to_string()]).store()?;
        tx.commit().store()
    }
}

/// Turn raw user input into a safe FTS5 expression: every term becomes a
/// quoted prefix phrase (`"term"*`), AND-ed together. Operators, column
/// filters and syntax characters in the input are therefore inert.
pub(crate) fn fts_query(raw: &str) -> Option<String> {
    let terms: Vec<String> = raw
        .split_whitespace()
        .filter(|t| t.chars().any(char::is_alphanumeric))
        .take(32)
        .map(|t| {
            let cleaned: String = t.chars().filter(|c| !c.is_control()).collect();
            format!("\"{}\"*", cleaned.replace('"', "\"\""))
        })
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

impl SearchIndex for SqliteNotebook {
    #[instrument(skip(self, query), fields(query_len = query.len()))]
    fn search(&self, query: &str, limit: usize) -> StoreResult<Vec<SearchHit>> {
        let Some(expr) = fts_query(query) else { return Ok(vec![]) };
        let limit = i64::try_from(limit.min(500)).unwrap_or(500);
        let sql = format!(
            "SELECT p.id, p.section_id, p.title, snippet(page_fts, 1, '[', ']', '…', 12)
             FROM page_fts JOIN page p ON p.id = page_fts.page_id JOIN section s ON s.id = p.section_id
             WHERE page_fts MATCH ?1 AND {VISIBLE}
             ORDER BY rank LIMIT ?2"
        );
        let mut st = self.conn.prepare_cached(&sql).store()?;
        let rows = st.query_map(params![expr, limit], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
        });
        let rows = match rows {
            Ok(r) => r,
            Err(e) => {
                // Defence in depth: even if escaping missed a case, a bad query is "no results".
                warn!(error = %e, "search query rejected by FTS");
                return Ok(vec![]);
            }
        };
        let mut out = vec![];
        for r in rows {
            match r {
                Ok((id, sid, title, snippet)) => out.push(SearchHit {
                    page_id: parse_id(&id, "page id")?,
                    section_id: parse_id(&sid, "section id")?,
                    title,
                    snippet,
                }),
                Err(e) => {
                    warn!(error = %e, "search query failed while stepping");
                    return Ok(vec![]);
                }
            }
        }
        Ok(out)
    }
}

impl TagIndex for SqliteNotebook {
    fn list_tagged(&self) -> StoreResult<Vec<TagHit>> {
        let sql = format!(
            "SELECT p.id, p.section_id, p.title, t.tag, t.text, t.done
             FROM tag_item t JOIN container c ON c.id = t.container_id
             JOIN page p ON p.id = c.page_id JOIN section s ON s.id = p.section_id
             WHERE {VISIBLE} ORDER BY t.tag, p.sort_key, c.z, t.idx"
        );
        let mut st = self.conn.prepare_cached(&sql).store()?;
        let rows = st
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, bool>(5)?,
                ))
            })
            .store()?;
        collect(rows, |(pid, sid, page_title, tag, text, done)| {
            Ok(TagHit {
                page_id: parse_id(&pid, "page id")?,
                section_id: parse_id(&sid, "section id")?,
                page_title,
                tag,
                text,
                done,
            })
        })
    }

    fn list_tag_defs(&self) -> StoreResult<Vec<TagDef>> {
        let mut st = self.conn.prepare_cached("SELECT id, name, icon, color FROM tag_def ORDER BY name").store()?;
        let rows = st
            .query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
            })
            .store()?;
        collect(rows, |(id, name, icon, color)| {
            Ok(TagDef { id, name, icon, color: valid_color(&color).ok_or_else(|| corrupt("tag color"))? })
        })
    }

    fn put_tag_def(&self, d: &TagDef) -> StoreResult<()> {
        self.writable()?;
        self.conn
            .execute(
                "INSERT INTO tag_def (id, name, icon, color) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(id) DO UPDATE SET name = excluded.name, icon = excluded.icon, color = excluded.color",
                params![d.id, d.name, d.icon, d.color],
            )
            .store()?;
        Ok(())
    }

    fn delete_tag_def(&self, id: &str) -> StoreResult<()> {
        self.writable()?;
        let n = self.conn.execute("DELETE FROM tag_def WHERE id = ?1", [id]).store()?;
        Self::expect_changed(n, "tag")
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::with_capacity(64), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

impl BlobStore for SqliteNotebook {
    #[instrument(skip(self, bytes), fields(bytes = bytes.len(), mime))]
    fn put_blob(&self, bytes: &[u8], mime: &str, dims: Option<(u32, u32)>, now: Timestamp) -> StoreResult<BlobInfo> {
        self.writable()?;
        let hash = BlobHash::parse(&hex(&Sha256::digest(bytes)))?;
        if let Ok(existing) = self.blob_info(&hash) {
            debug!("blob already stored (dedup)");
            return Ok(existing);
        }
        let byte_len = bytes.len() as u64;
        let tx = self.conn.unchecked_transaction().store()?;
        tx.execute(
            "INSERT INTO blob (hash, mime, byte_len, width, height, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                hash.as_str(),
                mime,
                i64::try_from(byte_len).map_err(|_| StoreError::Invalid("blob size".into()))?,
                dims.map(|d| d.0),
                dims.map(|d| d.1),
                now.0
            ],
        )
        .store()?;
        {
            let mut st = tx.prepare_cached("INSERT INTO blob_chunk (hash, idx, data) VALUES (?1, ?2, ?3)").store()?;
            for (i, chunk) in bytes.chunks(CHUNK_SIZE).enumerate() {
                st.execute(params![hash.as_str(), i64::try_from(i).unwrap_or(i64::MAX), chunk]).store()?;
            }
        }
        tx.commit().store()?;
        Ok(BlobInfo { hash, mime: mime.to_owned(), byte_len, width: dims.map(|d| d.0), height: dims.map(|d| d.1) })
    }

    fn get_blob(&self, hash: &BlobHash) -> StoreResult<Vec<u8>> {
        let info = self.blob_info(hash)?;
        let cap = usize::try_from(info.byte_len).map_err(|_| corrupt("blob size"))?;
        let mut out = Vec::with_capacity(cap.min(1 << 30));
        let mut st = self.conn.prepare_cached("SELECT data FROM blob_chunk WHERE hash = ?1 ORDER BY idx").store()?;
        let mut rows = st.query([hash.as_str()]).store()?;
        while let Some(row) = rows.next().store()? {
            let chunk: Vec<u8> = row.get(0).store()?;
            out.extend_from_slice(&chunk);
            if out.len() > cap {
                return Err(corrupt("blob length"));
            }
        }
        if out.len() != cap {
            return Err(corrupt("blob length"));
        }
        Ok(out)
    }

    fn blob_info(&self, hash: &BlobHash) -> StoreResult<BlobInfo> {
        let (mime, len, w, h): (String, i64, Option<i64>, Option<i64>) = self
            .conn
            .query_row("SELECT mime, byte_len, width, height FROM blob WHERE hash = ?1", [hash.as_str()], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .optional()
            .store()?
            .ok_or(StoreError::NotFound("blob"))?;
        Ok(BlobInfo {
            hash: hash.clone(),
            mime,
            byte_len: u64::try_from(len).map_err(|_| corrupt("blob size"))?,
            width: w.and_then(|v| u32::try_from(v).ok()),
            height: h.and_then(|v| u32::try_from(v).ok()),
        })
    }

    fn put_rendition(&self, hash: &BlobHash, max_dim: u32, mime: &str, bytes: &[u8]) -> StoreResult<()> {
        self.writable()?;
        self.blob_info(hash)?;
        self.conn
            .execute(
                "INSERT OR REPLACE INTO rendition (hash, max_dim, mime, data) VALUES (?1, ?2, ?3, ?4)",
                params![hash.as_str(), max_dim, mime, bytes],
            )
            .store()?;
        Ok(())
    }

    fn get_rendition(&self, hash: &BlobHash, max_dim: u32) -> StoreResult<Option<(String, Vec<u8>)>> {
        self.conn
            .query_row(
                "SELECT mime, data FROM rendition WHERE hash = ?1 AND max_dim = ?2",
                params![hash.as_str(), max_dim],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .store()
    }

    fn purge_orphan_blobs(&self, older_than: Timestamp) -> StoreResult<usize> {
        self.writable()?;
        // FK cascades remove chunks and renditions.
        let n = self
            .conn
            .execute(
                "DELETE FROM blob WHERE created_at < ?1 AND hash NOT IN (SELECT hash FROM blob_ref)",
                [older_than.0],
            )
            .store()?;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sec_fts_query_neutralises_syntax() {
        assert_eq!(fts_query("hello world").as_deref(), Some("\"hello\"* \"world\"*"));
        assert_eq!(fts_query("a\"b").as_deref(), Some("\"a\"\"b\"*"));
        assert_eq!(fts_query("title:x OR y").as_deref(), Some("\"title:x\"* \"OR\"* \"y\"*"));
        assert_eq!(fts_query("* - ( )"), None);
        assert_eq!(fts_query(""), None);
    }

    #[test]
    fn sec_color_validation() {
        assert!(valid_color("#a1B2c3").is_some());
        assert!(valid_color("red").is_none());
        assert!(valid_color("#123;background:url(x)").is_none());
    }
}
