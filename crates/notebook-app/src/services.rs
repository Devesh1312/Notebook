//! Use-case services. Each has one responsibility and receives its
//! collaborators through the constructor (dependency injection).

use crate::content::{analyze, BUILTIN_TAGS};
use crate::ports::{
    BlobHash, BlobStore, Clock, ContentIndex, PageReader, PageWriter, Placement, SectionGroupStore, SectionStore,
    StoreError, StoreResult, TagDef, TagHit, TagIndex,
};
use crate::redact::Redacted;
use notebook_domain::machines::recycle::{RecycleEffect, RecycleEvent, RecycleItem, RecycleState};
use notebook_domain::machines::StateMachine;
use notebook_domain::{
    Container, ContainerId, Name, Page, PageId, Section, SectionGroup, SectionGroupId, SectionId, SortKey, Timestamp,
    MAX_PAGE_LEVEL,
};
use std::rc::Rc;
use tracing::{debug, info, instrument, warn};

/// Sections are coloured like OneNote's tabs; colours cycle by position.
pub const SECTION_PALETTE: &[&str] =
    &["#7B68EE", "#2E8B57", "#D2691E", "#1E90FF", "#C71585", "#B8860B", "#008B8B", "#6B8E23", "#CD5C5C"];

fn invalid(e: impl ToString) -> StoreError {
    StoreError::Invalid(e.to_string())
}

fn parse_name(raw: &str) -> StoreResult<Name> {
    Name::parse(raw).map_err(invalid)
}

/// Key for a new last item after `last`.
fn append_key(last: Option<&SortKey>) -> StoreResult<SortKey> {
    match last {
        None => Ok(SortKey::first()),
        Some(k) => SortKey::between(Some(k), None).map_err(invalid),
    }
}

/// Key placing an item between neighbours `before` and `after` (either may be open).
pub fn key_between(before: Option<&SortKey>, after: Option<&SortKey>) -> StoreResult<SortKey> {
    match (before, after) {
        (None, None) => Ok(SortKey::first()),
        _ => SortKey::between(before, after).map_err(invalid),
    }
}

fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s.bytes().skip(1).all(|b| b.is_ascii_hexdigit())
}

// ── Sections & groups ──────────────────────────────────────

pub struct SectionService {
    sections: Rc<dyn SectionStore>,
    groups: Rc<dyn SectionGroupStore>,
    clock: Rc<dyn Clock>,
}

impl SectionService {
    pub fn new(sections: Rc<dyn SectionStore>, groups: Rc<dyn SectionGroupStore>, clock: Rc<dyn Clock>) -> Self {
        Self { sections, groups, clock }
    }

    /// Creates a section at the end of `group` (or the notebook's top level).
    #[instrument(skip(self, raw_name))]
    pub fn create(&self, raw_name: &str, group: Option<SectionGroupId>) -> StoreResult<Section> {
        let name = parse_name(raw_name)?;
        if let Some(g) = group {
            self.groups.get_group(g)?;
        }
        let all = self.sections.list_sections()?;
        let siblings: Vec<_> = all.iter().filter(|s| s.group_id == group).collect();
        let sort_key = append_key(siblings.last().map(|s| &s.sort_key))?;
        let color = SECTION_PALETTE.get(all.len() % SECTION_PALETTE.len()).copied().unwrap_or("#7B68EE").to_owned();
        let section = Section { id: SectionId::new(), name, group_id: group, color, sort_key, deleted_at: None };
        self.sections.insert_section(&section)?;
        info!(section_id = %section.id, "section created");
        Ok(section)
    }

    pub fn list(&self) -> StoreResult<Vec<Section>> {
        self.sections.list_sections()
    }

    pub fn rename(&self, id: SectionId, raw_name: &str) -> StoreResult<()> {
        self.sections.rename_section(id, &parse_name(raw_name)?)
    }

    pub fn set_color(&self, id: SectionId, color: &str) -> StoreResult<()> {
        if !is_hex_color(color) {
            return Err(invalid("colour must be #RRGGBB"));
        }
        self.sections.set_section_color(id, color)
    }

    /// Move to `group`, between `before` and `after` siblings (ids from the UI).
    pub fn move_to(
        &self,
        id: SectionId,
        group: Option<SectionGroupId>,
        before: Option<SectionId>,
        after: Option<SectionId>,
    ) -> StoreResult<()> {
        if let Some(g) = group {
            self.groups.get_group(g)?;
        }
        let key_of = |sid: Option<SectionId>| -> StoreResult<Option<SortKey>> {
            sid.map(|s| self.sections.get_section(s).map(|s| s.sort_key)).transpose()
        };
        let (b, a) = (key_of(before)?, key_of(after)?);
        let key = key_between(b.as_ref(), a.as_ref())?;
        self.sections.move_section(id, group, &key)
    }

    pub fn delete(&self, id: SectionId) -> StoreResult<()> {
        self.sections.get_section(id)?;
        self.sections.set_section_deleted(id, Some(self.clock.now()))
    }

    pub fn restore(&self, id: SectionId) -> StoreResult<()> {
        let s = self.sections.get_section(id)?;
        // Parent group gone? Re-home to top level so the section is reachable.
        if let Some(g) = s.group_id {
            if self.groups.get_group(g).map(|g| g.deleted_at.is_some()).unwrap_or(true) {
                let last = self.sections.list_sections()?.into_iter().rfind(|x| x.group_id.is_none());
                self.sections.move_section(id, None, &append_key(last.as_ref().map(|s| &s.sort_key))?)?;
            }
        }
        self.sections.set_section_deleted(id, None)
    }

    pub fn list_deleted(&self) -> StoreResult<Vec<Section>> {
        self.sections.list_deleted_sections()
    }

    pub fn purge(&self, id: SectionId) -> StoreResult<()> {
        self.sections.purge_section(id)
    }

    /// Purge sections whose 60-day retention elapsed.
    pub fn sweep(&self) -> StoreResult<usize> {
        let now = self.clock.now();
        let mut n = 0;
        for s in self.sections.list_deleted_sections()? {
            if let Some(at) = s.deleted_at {
                let (_, fx) = RecycleItem::transition(&RecycleState::Deleted { at }, &RecycleEvent::Sweep { now })
                    .map_err(invalid)?;
                if fx.contains(&RecycleEffect::DeletePermanently) {
                    self.sections.purge_section(s.id)?;
                    n += 1;
                }
            }
        }
        Ok(n)
    }

    // groups

    pub fn create_group(&self, raw_name: &str, parent: Option<SectionGroupId>) -> StoreResult<SectionGroup> {
        let name = parse_name(raw_name)?;
        if let Some(p) = parent {
            self.groups.get_group(p)?;
        }
        let siblings: Vec<_> = self.groups.list_groups()?.into_iter().filter(|g| g.parent_id == parent).collect();
        let g = SectionGroup {
            id: SectionGroupId::new(),
            parent_id: parent,
            name,
            sort_key: append_key(siblings.last().map(|g| &g.sort_key))?,
            deleted_at: None,
        };
        self.groups.insert_group(&g)?;
        Ok(g)
    }

    pub fn list_groups(&self) -> StoreResult<Vec<SectionGroup>> {
        self.groups.list_groups()
    }

    pub fn rename_group(&self, id: SectionGroupId, raw_name: &str) -> StoreResult<()> {
        self.groups.rename_group(id, &parse_name(raw_name)?)
    }

    /// Move a group under `parent`; refuses cycles (a group into its own subtree).
    pub fn move_group(
        &self,
        id: SectionGroupId,
        parent: Option<SectionGroupId>,
        before: Option<SectionGroupId>,
        after: Option<SectionGroupId>,
    ) -> StoreResult<()> {
        let all = self.groups.list_groups()?;
        let mut cursor = parent;
        while let Some(c) = cursor {
            if c == id {
                return Err(invalid("a group cannot be moved into itself"));
            }
            cursor = all.iter().find(|g| g.id == c).and_then(|g| g.parent_id);
        }
        let key_of = |gid: Option<SectionGroupId>| all.iter().find(|g| Some(g.id) == gid).map(|g| g.sort_key.clone());
        let key = key_between(key_of(before).as_ref(), key_of(after).as_ref())?;
        self.groups.move_group(id, parent, &key)
    }

    pub fn delete_group(&self, id: SectionGroupId) -> StoreResult<()> {
        self.groups.set_group_deleted(id, Some(self.clock.now()))
    }
}

// ── Pages ──────────────────────────────────────────────────

pub struct PageService {
    reader: Rc<dyn PageReader>,
    writer: Rc<dyn PageWriter>,
    sections: Rc<dyn SectionStore>,
    clock: Rc<dyn Clock>,
}

/// A loaded page: metadata + sanitised containers.
#[derive(Debug, Clone, PartialEq)]
pub struct PageContent {
    pub page: Page,
    pub containers: Vec<Container>,
}

impl PageService {
    pub fn new(
        reader: Rc<dyn PageReader>,
        writer: Rc<dyn PageWriter>,
        sections: Rc<dyn SectionStore>,
        clock: Rc<dyn Clock>,
    ) -> Self {
        Self { reader, writer, sections, clock }
    }

    pub fn list(&self, section: SectionId) -> StoreResult<Vec<Page>> {
        self.reader.list_pages(section)
    }

    pub fn get(&self, id: PageId) -> StoreResult<Page> {
        self.reader.get_page(id)
    }

    #[instrument(skip(self, title), fields(title = %Redacted(title)))]
    pub fn create_page(&self, section: SectionId, title: &str) -> StoreResult<Page> {
        let pages = self.reader.list_pages(section)?;
        let sort_key = append_key(pages.last().map(|p| &p.sort_key))?;
        let page = Page::new_top_level(section, Self::clean_title(title), sort_key, self.clock.now());
        self.writer.insert_page(&page)?;
        info!(page_id = %page.id, "page created");
        Ok(page)
    }

    /// Creates a subpage directly after `parent` (and after its existing children).
    #[instrument(skip(self, title), fields(title = %Redacted(title)))]
    pub fn create_subpage(&self, parent: PageId, title: &str) -> StoreResult<Page> {
        let parent = self.reader.get_page(parent)?;
        let siblings = self.reader.list_pages(parent.section_id)?;
        let pos = siblings.iter().position(|p| p.id == parent.id).ok_or(StoreError::NotFound("page"))?;
        let last_desc = siblings.iter().skip(pos + 1).take_while(|p| p.level > parent.level).last();
        let lower = last_desc.unwrap_or(&parent);
        let upper = siblings.iter().skip_while(|p| p.id != lower.id).nth(1);
        let sort_key = key_between(Some(&lower.sort_key), upper.map(|p| &p.sort_key))?;
        let page =
            Page::new_child_of(&parent, Self::clean_title(title), sort_key, self.clock.now()).map_err(invalid)?;
        self.writer.insert_page(&page)?;
        Ok(page)
    }

    /// Titles are free text, but never control or bidi-override characters (spoofing).
    fn clean_title(title: &str) -> String {
        title
            .chars()
            .filter(|c| !c.is_control() && !matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'))
            .collect()
    }

    pub fn rename_page(&self, id: PageId, title: &str, expected_rev: u64) -> StoreResult<u64> {
        if title.chars().count() > 1_000 {
            return Err(invalid("page titles can be at most 1000 characters"));
        }
        self.writer.rename_page(id, &Self::clean_title(title), expected_rev, self.clock.now())
    }

    /// Page with containers whose content is re-sanitised on the way out
    /// (defence against tampered files).
    pub fn load(&self, id: PageId) -> StoreResult<PageContent> {
        let page = self.reader.get_page(id)?;
        let mut containers = self.reader.list_containers(id)?;
        for c in &mut containers {
            match analyze(&c.content_json) {
                Ok(a) => {
                    if a.removed > 0 {
                        warn!(container_id = %c.id, removed = a.removed, "stripped disallowed content on load");
                    }
                    c.content_json = a.json;
                }
                Err(e) => {
                    warn!(container_id = %c.id, error = %e, "unreadable container content replaced");
                    c.content_json = crate::content::empty_doc().to_string();
                }
            }
        }
        Ok(PageContent { page, containers })
    }

    /// Sanitises, indexes and saves atomically. Returns `(new_rev, sanitised_json)`.
    #[instrument(skip(self, c), fields(container_id = %c.id, page_id = %c.page_id, bytes = c.content_json.len()))]
    pub fn save_container(&self, mut c: Container, expected_rev: Option<u64>) -> StoreResult<(u64, String)> {
        c.clamp_geometry();
        let analysis = analyze(&c.content_json).map_err(StoreError::Invalid)?;
        if analysis.removed > 0 {
            warn!(removed = analysis.removed, "stripped disallowed content on save");
        }
        c.content_json = analysis.json;
        let rev = self.writer.upsert_container(&c, &analysis.index, expected_rev, self.clock.now())?;
        debug!(rev, tags = analysis.index.tags.len(), images = analysis.index.images.len(), "container saved");
        Ok((rev, c.content_json))
    }

    pub fn delete_container(&self, id: ContainerId) -> StoreResult<()> {
        self.writer.delete_container(id, self.clock.now())
    }

    /// Move a page (with its subpages) to `section`, placed between the
    /// `before`/`after` pages, optionally under `parent`. Levels are recomputed;
    /// moves that would nest deeper than OneNote allows are rejected.
    #[instrument(skip(self))]
    pub fn move_page(
        &self,
        id: PageId,
        section: SectionId,
        parent: Option<PageId>,
        before: Option<PageId>,
        after: Option<PageId>,
    ) -> StoreResult<()> {
        self.sections.get_section(section)?;
        let page = self.reader.get_page(id)?;
        let source = self.reader.list_pages(page.section_id)?;
        let tree = subtree(&source, id);
        let in_tree = |p: Option<PageId>| p.is_some_and(|p| tree.iter().any(|t| t.id == p));
        if in_tree(parent) || in_tree(before) || in_tree(after) {
            return Err(invalid("a page cannot be moved relative to itself or its own subpages"));
        }
        let new_level = match parent {
            None => 0,
            Some(p) => {
                let parent = self.reader.get_page(p)?;
                if parent.section_id != section {
                    return Err(invalid("parent page is in another section"));
                }
                parent.level + 1
            }
        };
        let depth = tree.iter().map(|p| p.level - page.level).max().unwrap_or(0);
        if new_level + depth > MAX_PAGE_LEVEL {
            return Err(invalid("pages can be nested at most 2 levels deep"));
        }
        let key_of = |pid: Option<PageId>| -> StoreResult<Option<SortKey>> {
            pid.map(|p| self.reader.get_page(p).map(|p| p.sort_key)).transpose()
        };
        let (mut b, a) = (key_of(before)?, key_of(after)?);
        if before.is_none() && after.is_none() {
            // No neighbours given (e.g. "Move to section"): append after the target's last page.
            b = self
                .reader
                .list_pages(section)?
                .into_iter()
                .filter(|p| !tree.iter().any(|t| t.id == p.id))
                .map(|p| p.sort_key)
                .max();
        }
        // Descendants keep their relative order: give them keys after the root.
        let root_key = key_between(b.as_ref(), a.as_ref())?;
        let mut placements = vec![Placement {
            id,
            section_id: section,
            parent_page_id: parent,
            level: new_level,
            sort_key: root_key.clone(),
        }];
        let mut prev = root_key;
        for d in tree.iter().filter(|p| p.id != id) {
            let k = key_between(Some(&prev), a.as_ref())?;
            placements.push(Placement {
                id: d.id,
                section_id: section,
                parent_page_id: d.parent_page_id,
                level: new_level + (d.level - page.level),
                sort_key: k.clone(),
            });
            prev = k;
        }
        self.writer.place_pages(&placements, self.clock.now())
    }

    /// Duplicate a page (not its subpages) at the end of `section`.
    pub fn copy_page(&self, id: PageId, section: SectionId) -> StoreResult<Page> {
        let src = self.load(id)?;
        let title = if src.page.title.trim().is_empty() { String::new() } else { format!("{} (copy)", src.page.title) };
        let copy = self.create_page(section, &title)?;
        for c in src.containers {
            let dup = Container { id: ContainerId::new(), page_id: copy.id, rev: 0, ..c };
            self.save_container(dup, None)?;
        }
        Ok(copy)
    }

    pub fn delete_page(&self, id: PageId) -> StoreResult<()> {
        let page = self.reader.get_page(id)?;
        self.apply_recycle(&page, RecycleEvent::Delete { now: self.clock.now() })
    }

    /// Restore from the recycle bin; if its section is gone, it goes to the first section.
    pub fn restore_page(&self, id: PageId) -> StoreResult<()> {
        let page = self.reader.get_page(id)?;
        let section_alive = self.sections.get_section(page.section_id).map(|s| s.deleted_at.is_none()).unwrap_or(false);
        self.apply_recycle(&page, RecycleEvent::Restore { parent_exists: section_alive })
    }

    pub fn purge_page(&self, id: PageId) -> StoreResult<()> {
        let page = self.reader.get_page(id)?;
        self.apply_recycle(&page, RecycleEvent::PurgeNow)
    }

    pub fn list_deleted(&self) -> StoreResult<Vec<Page>> {
        // Show only roots of deleted trees (children come back with them).
        let all = self.reader.list_deleted_pages()?;
        Ok(all
            .iter()
            .filter(|p| p.parent_page_id.is_none_or(|pid| !all.iter().any(|x| x.id == pid)))
            .cloned()
            .collect())
    }

    /// Purges pages whose retention elapsed. Returns how many were purged.
    #[instrument(skip(self))]
    pub fn sweep_recycle_bin(&self) -> StoreResult<usize> {
        let now = self.clock.now();
        let mut purged = 0;
        for page in self.list_deleted()? {
            if page.should_purge(now) {
                self.apply_recycle(&page, RecycleEvent::Sweep { now })?;
                purged += 1;
            }
        }
        info!(purged, "recycle bin swept");
        Ok(purged)
    }

    fn apply_recycle(&self, page: &Page, event: RecycleEvent) -> StoreResult<()> {
        let state = page.deleted_at.map_or(RecycleState::Active, |at| RecycleState::Deleted { at });
        let (_, effects) = RecycleItem::transition(&state, &event).map_err(invalid)?;
        for fx in effects {
            match fx {
                RecycleEffect::MarkDeleted(at) => self.writer.set_page_deleted(page.id, Some(at))?,
                RecycleEffect::ClearDeleted => self.writer.set_page_deleted(page.id, None)?,
                RecycleEffect::DeletePermanently => self.writer.purge_page(page.id)?,
                RecycleEffect::MoveToRestoredSection => {
                    // First live section, or a new "Restored Pages" section if none is left.
                    let target = match self.sections.list_sections()?.into_iter().next() {
                        Some(s) => s,
                        None => {
                            let s = Section {
                                id: SectionId::new(),
                                name: parse_name("Restored Pages")?,
                                group_id: None,
                                color: "#708090".into(),
                                sort_key: SortKey::first(),
                                deleted_at: None,
                            };
                            self.sections.insert_section(&s)?;
                            s
                        }
                    };
                    let last = self.reader.list_pages(target.id)?.into_iter().last();
                    // `ClearDeleted` ran first, so the tree is listed in its old section again.
                    let tree = subtree(&self.reader.list_pages(page.section_id)?, page.id);
                    let mut prev = append_key(last.as_ref().map(|p| &p.sort_key))?;
                    let mut placements = vec![];
                    for p in &tree {
                        placements.push(Placement {
                            id: p.id,
                            section_id: target.id,
                            parent_page_id: if p.id == page.id { None } else { p.parent_page_id },
                            level: p.level - page.level,
                            sort_key: prev.clone(),
                        });
                        prev = append_key(Some(&prev))?;
                    }
                    self.writer.place_pages(&placements, self.clock.now())?;
                }
            }
        }
        Ok(())
    }
}

/// `root` followed by its descendants, in display order (input must be ordered).
fn subtree(pages: &[Page], root: PageId) -> Vec<Page> {
    let mut ids = vec![root];
    let mut i = 0;
    while let Some(&cur) = ids.get(i) {
        ids.extend(pages.iter().filter(|p| p.parent_page_id == Some(cur)).map(|p| p.id));
        i += 1;
    }
    pages.iter().filter(|p| ids.contains(&p.id)).cloned().collect()
}

// ── Tags ───────────────────────────────────────────────────

pub struct TagService {
    tags: Rc<dyn TagIndex>,
}

impl TagService {
    pub fn new(tags: Rc<dyn TagIndex>) -> Self {
        Self { tags }
    }

    /// Built-in tags followed by custom ones.
    pub fn defs(&self) -> StoreResult<Vec<TagDef>> {
        let mut out: Vec<TagDef> = BUILTIN_TAGS
            .iter()
            .map(|(id, name, icon, color)| TagDef {
                id: (*id).into(),
                name: (*name).into(),
                icon: (*icon).into(),
                color: (*color).into(),
            })
            .collect();
        out.extend(self.tags.list_tag_defs()?.into_iter().filter(|d| !BUILTIN_TAGS.iter().any(|b| b.0 == d.id)));
        Ok(out)
    }

    pub fn create_custom(&self, name: &str, icon: &str, color: &str) -> StoreResult<TagDef> {
        let name = parse_name(name)?;
        let icon: String = icon.trim().chars().filter(|c| !c.is_control()).take(4).collect();
        if icon.is_empty() || !is_hex_color(color) {
            return Err(invalid("a tag needs a symbol and a #RRGGBB colour"));
        }
        let slug: String = name
            .as_str()
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .take(24)
            .collect();
        let id = format!("c-{}-{}", slug.trim_matches('-'), &notebook_domain::PageId::new().to_string()[..8]);
        let def = TagDef { id, name: name.as_str().to_owned(), icon, color: color.to_owned() };
        self.tags.put_tag_def(&def)?;
        Ok(def)
    }

    pub fn delete_custom(&self, id: &str) -> StoreResult<()> {
        if BUILTIN_TAGS.iter().any(|b| b.0 == id) {
            return Err(invalid("built-in tags cannot be deleted"));
        }
        self.tags.delete_tag_def(id)
    }

    pub fn summary(&self) -> StoreResult<Vec<TagHit>> {
        self.tags.list_tagged()
    }
}

// ── Images ─────────────────────────────────────────────────

/// Facts about an image, read from its header without full decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageMeta {
    pub mime: String,
    pub width: u32,
    pub height: u32,
}

/// Port implemented by the media adapter.
pub trait ImageProcessor {
    /// Sniff by magic bytes; reject anything that is not a supported raster image.
    fn inspect(&self, bytes: &[u8]) -> Result<ImageMeta, String>;
    /// Downscale so the longest side is ≤ `max_dim`. `Ok(None)` = no rendition
    /// needed (already small, or animated).
    fn downscale(&self, bytes: &[u8], meta: &ImageMeta, max_dim: u32) -> Result<Option<(String, Vec<u8>)>, String>;
}

/// Display rendition size (longest side, px).
pub const DISPLAY_DIM: u32 = 2048;
pub const THUMB_DIM: u32 = 256;

pub struct ImageService {
    blobs: Rc<dyn BlobStore>,
    processor: Rc<dyn ImageProcessor>,
    clock: Rc<dyn Clock>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedImage {
    pub hash: BlobHash,
    pub mime: String,
    pub width: u32,
    pub height: u32,
    pub byte_len: u64,
}

impl ImageService {
    pub fn new(blobs: Rc<dyn BlobStore>, processor: Rc<dyn ImageProcessor>, clock: Rc<dyn Clock>) -> Self {
        Self { blobs, processor, clock }
    }

    /// Store an image of any size. The original is kept byte-for-byte; a
    /// display-size rendition is generated when possible (failure is not fatal:
    /// the original is then served).
    #[instrument(skip(self, bytes), fields(bytes = bytes.len()))]
    pub fn import(&self, bytes: &[u8]) -> StoreResult<ImportedImage> {
        let meta = self.processor.inspect(bytes).map_err(StoreError::Invalid)?;
        let info = self.blobs.put_blob(bytes, &meta.mime, Some((meta.width, meta.height)), self.clock.now())?;
        for dim in [DISPLAY_DIM, THUMB_DIM] {
            if self.blobs.get_rendition(&info.hash, dim)?.is_some() {
                continue;
            }
            match self.processor.downscale(bytes, &meta, dim) {
                Ok(Some((mime, data))) => self.blobs.put_rendition(&info.hash, dim, &mime, &data)?,
                Ok(None) => {}
                Err(e) => warn!(error = %e, dim, "rendition failed; original will be served"),
            }
        }
        info!(hash = info.hash.as_str(), w = meta.width, h = meta.height, "image imported");
        Ok(ImportedImage {
            hash: info.hash,
            mime: meta.mime,
            width: meta.width,
            height: meta.height,
            byte_len: info.byte_len,
        })
    }

    /// Bytes to display: the best rendition ≤ `max_dim`, else the original.
    pub fn serve(&self, hash: &BlobHash, max_dim: Option<u32>) -> StoreResult<(String, Vec<u8>)> {
        if let Some(want) = max_dim {
            let dim = if want <= THUMB_DIM { THUMB_DIM } else { DISPLAY_DIM };
            if let Some(r) = self.blobs.get_rendition(hash, dim)? {
                return Ok(r);
            }
        }
        let info = self.blobs.blob_info(hash)?;
        Ok((info.mime, self.blobs.get_blob(hash)?))
    }

    pub fn original(&self, hash: &BlobHash) -> StoreResult<(String, Vec<u8>)> {
        let info = self.blobs.blob_info(hash)?;
        Ok((info.mime, self.blobs.get_blob(hash)?))
    }

    /// Remove images no page uses any more (after a 1-day grace period for undo).
    pub fn collect_garbage(&self) -> StoreResult<usize> {
        let cutoff = self.clock.now().plus_millis(-Timestamp::MS_PER_DAY);
        self.blobs.purge_orphan_blobs(cutoff)
    }
}

/// The index for a JSON document (empty if invalid). Handy for tests and tools.
#[must_use]
pub fn index_of(json: &str) -> ContentIndex {
    analyze(json).map(|a| a.index).unwrap_or_default()
}
