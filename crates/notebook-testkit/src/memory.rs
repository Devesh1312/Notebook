//! In-memory implementation of all storage ports. Must pass the `contract` suite.

use notebook_app::{
    BlobHash, BlobInfo, BlobStore, ContentIndex, PageReader, PageWriter, Placement, SearchHit, SearchIndex,
    SectionGroupStore, SectionStore, StoreError, StoreResult, TagDef, TagHit, TagIndex,
};
use notebook_domain::{
    Container, ContainerId, Name, Page, PageId, Section, SectionGroup, SectionGroupId, SectionId, SortKey, Timestamp,
};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::HashMap;

struct Blob {
    mime: String,
    bytes: Vec<u8>,
    dims: Option<(u32, u32)>,
    created: Timestamp,
}

#[derive(Default)]
struct Data {
    sections: HashMap<SectionId, Section>,
    groups: HashMap<SectionGroupId, SectionGroup>,
    pages: HashMap<PageId, Page>,
    containers: HashMap<ContainerId, (Container, ContentIndex)>,
    blobs: HashMap<String, Blob>,
    renditions: HashMap<(String, u32), (String, Vec<u8>)>,
    tag_defs: HashMap<String, TagDef>,
}

#[derive(Default)]
pub struct InMemoryStore {
    d: RefCell<Data>,
}

impl InMemoryStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

fn page_tree(d: &Data, root: PageId) -> Vec<PageId> {
    let mut out = vec![root];
    let mut i = 0;
    while let Some(&cur) = out.get(i) {
        out.extend(d.pages.values().filter(|p| p.parent_page_id == Some(cur)).map(|p| p.id));
        i += 1;
    }
    out
}

fn group_tree(d: &Data, root: SectionGroupId) -> Vec<SectionGroupId> {
    let mut out = vec![root];
    let mut i = 0;
    while let Some(&cur) = out.get(i) {
        out.extend(d.groups.values().filter(|g| g.parent_id == Some(cur)).map(|g| g.id));
        i += 1;
    }
    out
}

fn page_visible(d: &Data, p: &Page) -> bool {
    p.deleted_at.is_none() && d.sections.get(&p.section_id).is_some_and(|s| s.deleted_at.is_none())
}

impl SectionStore for InMemoryStore {
    fn insert_section(&self, s: &Section) -> StoreResult<()> {
        self.d.borrow_mut().sections.insert(s.id, s.clone());
        Ok(())
    }

    fn list_sections(&self) -> StoreResult<Vec<Section>> {
        let mut v: Vec<_> = self.d.borrow().sections.values().filter(|s| s.deleted_at.is_none()).cloned().collect();
        v.sort_by(|a, b| a.sort_key.cmp(&b.sort_key).then(a.id.cmp(&b.id)));
        Ok(v)
    }

    fn get_section(&self, id: SectionId) -> StoreResult<Section> {
        self.d.borrow().sections.get(&id).cloned().ok_or(StoreError::NotFound("section"))
    }

    fn rename_section(&self, id: SectionId, name: &Name) -> StoreResult<()> {
        let mut d = self.d.borrow_mut();
        d.sections.get_mut(&id).ok_or(StoreError::NotFound("section"))?.name = name.clone();
        Ok(())
    }

    fn set_section_color(&self, id: SectionId, color: &str) -> StoreResult<()> {
        let mut d = self.d.borrow_mut();
        d.sections.get_mut(&id).ok_or(StoreError::NotFound("section"))?.color = color.to_owned();
        Ok(())
    }

    fn move_section(&self, id: SectionId, group: Option<SectionGroupId>, key: &SortKey) -> StoreResult<()> {
        let mut d = self.d.borrow_mut();
        let s = d.sections.get_mut(&id).ok_or(StoreError::NotFound("section"))?;
        s.group_id = group;
        s.sort_key = key.clone();
        Ok(())
    }

    fn set_section_deleted(&self, id: SectionId, at: Option<Timestamp>) -> StoreResult<()> {
        let mut d = self.d.borrow_mut();
        d.sections.get_mut(&id).ok_or(StoreError::NotFound("section"))?.deleted_at = at;
        Ok(())
    }

    fn list_deleted_sections(&self) -> StoreResult<Vec<Section>> {
        Ok(self.d.borrow().sections.values().filter(|s| s.deleted_at.is_some()).cloned().collect())
    }

    fn purge_section(&self, id: SectionId) -> StoreResult<()> {
        let mut d = self.d.borrow_mut();
        d.sections.remove(&id).ok_or(StoreError::NotFound("section"))?;
        let pages: Vec<PageId> = d.pages.values().filter(|p| p.section_id == id).map(|p| p.id).collect();
        for p in pages {
            d.pages.remove(&p);
            d.containers.retain(|_, (c, _)| c.page_id != p);
        }
        Ok(())
    }
}

impl SectionGroupStore for InMemoryStore {
    fn insert_group(&self, g: &SectionGroup) -> StoreResult<()> {
        self.d.borrow_mut().groups.insert(g.id, g.clone());
        Ok(())
    }

    fn list_groups(&self) -> StoreResult<Vec<SectionGroup>> {
        let mut v: Vec<_> = self.d.borrow().groups.values().filter(|g| g.deleted_at.is_none()).cloned().collect();
        v.sort_by(|a, b| a.sort_key.cmp(&b.sort_key).then(a.id.cmp(&b.id)));
        Ok(v)
    }

    fn get_group(&self, id: SectionGroupId) -> StoreResult<SectionGroup> {
        self.d.borrow().groups.get(&id).cloned().ok_or(StoreError::NotFound("section group"))
    }

    fn rename_group(&self, id: SectionGroupId, name: &Name) -> StoreResult<()> {
        let mut d = self.d.borrow_mut();
        d.groups.get_mut(&id).ok_or(StoreError::NotFound("section group"))?.name = name.clone();
        Ok(())
    }

    fn move_group(&self, id: SectionGroupId, parent: Option<SectionGroupId>, key: &SortKey) -> StoreResult<()> {
        let mut d = self.d.borrow_mut();
        let g = d.groups.get_mut(&id).ok_or(StoreError::NotFound("section group"))?;
        g.parent_id = parent;
        g.sort_key = key.clone();
        Ok(())
    }

    fn set_group_deleted(&self, id: SectionGroupId, at: Option<Timestamp>) -> StoreResult<()> {
        let mut d = self.d.borrow_mut();
        if !d.groups.contains_key(&id) {
            return Err(StoreError::NotFound("section group"));
        }
        let tree = group_tree(&d, id);
        for g in &tree {
            if let Some(g) = d.groups.get_mut(g) {
                g.deleted_at = at;
            }
        }
        for s in d.sections.values_mut().filter(|s| s.group_id.is_some_and(|g| tree.contains(&g))) {
            s.deleted_at = at;
        }
        Ok(())
    }
}

impl PageReader for InMemoryStore {
    fn list_pages(&self, section: SectionId) -> StoreResult<Vec<Page>> {
        let mut v: Vec<_> = self
            .d
            .borrow()
            .pages
            .values()
            .filter(|p| p.section_id == section && p.deleted_at.is_none())
            .cloned()
            .collect();
        v.sort_by(|a, b| a.sort_key.cmp(&b.sort_key).then(a.id.cmp(&b.id)));
        Ok(v)
    }

    fn get_page(&self, id: PageId) -> StoreResult<Page> {
        self.d.borrow().pages.get(&id).cloned().ok_or(StoreError::NotFound("page"))
    }

    fn list_containers(&self, page: PageId) -> StoreResult<Vec<Container>> {
        let mut v: Vec<_> =
            self.d.borrow().containers.values().filter(|(c, _)| c.page_id == page).map(|(c, _)| c.clone()).collect();
        v.sort_by_key(|c| (c.z, c.id));
        Ok(v)
    }

    fn list_deleted_pages(&self) -> StoreResult<Vec<Page>> {
        Ok(self.d.borrow().pages.values().filter(|p| p.deleted_at.is_some()).cloned().collect())
    }
}

impl PageWriter for InMemoryStore {
    fn insert_page(&self, page: &Page) -> StoreResult<()> {
        let mut d = self.d.borrow_mut();
        if !d.sections.contains_key(&page.section_id) {
            return Err(StoreError::NotFound("section"));
        }
        d.pages.insert(page.id, page.clone());
        Ok(())
    }

    fn rename_page(&self, id: PageId, title: &str, expected_rev: u64, now: Timestamp) -> StoreResult<u64> {
        let mut d = self.d.borrow_mut();
        let p = d.pages.get_mut(&id).ok_or(StoreError::NotFound("page"))?;
        if p.rev != expected_rev {
            return Err(StoreError::Conflict { expected: expected_rev, actual: p.rev });
        }
        p.title = title.to_owned();
        p.rev += 1;
        p.modified_at = now;
        Ok(p.rev)
    }

    fn upsert_container(
        &self,
        c: &Container,
        ix: &ContentIndex,
        expected: Option<u64>,
        now: Timestamp,
    ) -> StoreResult<u64> {
        let mut d = self.d.borrow_mut();
        if !d.pages.contains_key(&c.page_id) {
            return Err(StoreError::NotFound("page"));
        }
        let current = d.containers.get(&c.id).map(|(c, _)| c.rev);
        let new_rev = match (current, expected) {
            (None, None) => 1,
            (Some(cur), Some(exp)) if cur == exp => cur + 1,
            (Some(cur), exp) => return Err(StoreError::Conflict { expected: exp.unwrap_or(0), actual: cur }),
            (None, Some(_)) => return Err(StoreError::NotFound("container")),
        };
        let mut stored = c.clone();
        stored.rev = new_rev;
        d.containers.insert(c.id, (stored, ix.clone()));
        if let Some(p) = d.pages.get_mut(&c.page_id) {
            p.modified_at = now;
        }
        Ok(new_rev)
    }

    fn delete_container(&self, id: ContainerId, now: Timestamp) -> StoreResult<()> {
        let mut d = self.d.borrow_mut();
        let (c, _) = d.containers.remove(&id).ok_or(StoreError::NotFound("container"))?;
        if let Some(p) = d.pages.get_mut(&c.page_id) {
            p.modified_at = now;
        }
        Ok(())
    }

    fn place_pages(&self, placements: &[Placement], now: Timestamp) -> StoreResult<()> {
        let mut d = self.d.borrow_mut();
        for pl in placements {
            if !d.pages.contains_key(&pl.id) {
                return Err(StoreError::NotFound("page"));
            }
            if !d.sections.contains_key(&pl.section_id) {
                return Err(StoreError::NotFound("section"));
            }
            if pl.level > notebook_domain::MAX_PAGE_LEVEL {
                return Err(StoreError::Invalid("page level".into()));
            }
        }
        for pl in placements {
            if let Some(p) = d.pages.get_mut(&pl.id) {
                p.section_id = pl.section_id;
                p.parent_page_id = pl.parent_page_id;
                p.level = pl.level;
                p.sort_key = pl.sort_key.clone();
                p.modified_at = now;
            }
        }
        Ok(())
    }

    fn set_page_deleted(&self, id: PageId, at: Option<Timestamp>) -> StoreResult<()> {
        let mut d = self.d.borrow_mut();
        if !d.pages.contains_key(&id) {
            return Err(StoreError::NotFound("page"));
        }
        for pid in page_tree(&d, id) {
            if let Some(p) = d.pages.get_mut(&pid) {
                p.deleted_at = at;
            }
        }
        Ok(())
    }

    fn purge_page(&self, id: PageId) -> StoreResult<()> {
        let mut d = self.d.borrow_mut();
        if !d.pages.contains_key(&id) {
            return Err(StoreError::NotFound("page"));
        }
        for pid in page_tree(&d, id) {
            d.pages.remove(&pid);
            d.containers.retain(|_, (c, _)| c.page_id != pid);
        }
        Ok(())
    }
}

impl SearchIndex for InMemoryStore {
    fn search(&self, query: &str, limit: usize) -> StoreResult<Vec<SearchHit>> {
        let terms: Vec<String> =
            query.split_whitespace().filter(|t| t.chars().any(char::is_alphanumeric)).map(str::to_lowercase).collect();
        if terms.is_empty() {
            return Ok(vec![]);
        }
        let d = self.d.borrow();
        let mut hits = vec![];
        for p in d.pages.values().filter(|p| page_visible(&d, p)) {
            let body: String = d
                .containers
                .values()
                .filter(|(c, _)| c.page_id == p.id)
                .map(|(_, ix)| ix.text.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let hay = format!("{}\n{}", p.title, body).to_lowercase();
            // Prefix-of-word semantics, like the FTS adapter.
            let words: Vec<&str> = hay.split(|c: char| !c.is_alphanumeric()).collect();
            if terms.iter().all(|t| {
                let t: String = t.chars().filter(|c| c.is_alphanumeric()).collect();
                words.iter().any(|w| w.starts_with(t.as_str()))
            }) {
                hits.push(SearchHit { page_id: p.id, section_id: p.section_id, title: p.title.clone(), snippet: body });
            }
        }
        hits.truncate(limit);
        Ok(hits)
    }
}

impl TagIndex for InMemoryStore {
    fn list_tagged(&self) -> StoreResult<Vec<TagHit>> {
        let d = self.d.borrow();
        let mut out = vec![];
        for (c, ix) in d.containers.values() {
            let Some(p) = d.pages.get(&c.page_id).filter(|p| page_visible(&d, p)) else { continue };
            for t in &ix.tags {
                out.push(TagHit {
                    page_id: p.id,
                    section_id: p.section_id,
                    page_title: p.title.clone(),
                    tag: t.tag.clone(),
                    text: t.text.clone(),
                    done: t.done,
                });
            }
        }
        Ok(out)
    }

    fn list_tag_defs(&self) -> StoreResult<Vec<TagDef>> {
        let mut v: Vec<_> = self.d.borrow().tag_defs.values().cloned().collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(v)
    }

    fn put_tag_def(&self, def: &TagDef) -> StoreResult<()> {
        self.d.borrow_mut().tag_defs.insert(def.id.clone(), def.clone());
        Ok(())
    }

    fn delete_tag_def(&self, id: &str) -> StoreResult<()> {
        self.d.borrow_mut().tag_defs.remove(id).map(|_| ()).ok_or(StoreError::NotFound("tag"))
    }
}

impl BlobStore for InMemoryStore {
    fn put_blob(&self, bytes: &[u8], mime: &str, dims: Option<(u32, u32)>, now: Timestamp) -> StoreResult<BlobInfo> {
        let hash = hex(&Sha256::digest(bytes));
        let mut d = self.d.borrow_mut();
        let b = d.blobs.entry(hash.clone()).or_insert_with(|| Blob {
            mime: mime.to_owned(),
            bytes: bytes.to_vec(),
            dims,
            created: now,
        });
        Ok(BlobInfo {
            hash: BlobHash::parse(&hash)?,
            mime: b.mime.clone(),
            byte_len: b.bytes.len() as u64,
            width: b.dims.map(|x| x.0),
            height: b.dims.map(|x| x.1),
        })
    }

    fn get_blob(&self, hash: &BlobHash) -> StoreResult<Vec<u8>> {
        self.d.borrow().blobs.get(hash.as_str()).map(|b| b.bytes.clone()).ok_or(StoreError::NotFound("blob"))
    }

    fn blob_info(&self, hash: &BlobHash) -> StoreResult<BlobInfo> {
        let d = self.d.borrow();
        let b = d.blobs.get(hash.as_str()).ok_or(StoreError::NotFound("blob"))?;
        Ok(BlobInfo {
            hash: hash.clone(),
            mime: b.mime.clone(),
            byte_len: b.bytes.len() as u64,
            width: b.dims.map(|x| x.0),
            height: b.dims.map(|x| x.1),
        })
    }

    fn put_rendition(&self, hash: &BlobHash, max_dim: u32, mime: &str, bytes: &[u8]) -> StoreResult<()> {
        let mut d = self.d.borrow_mut();
        if !d.blobs.contains_key(hash.as_str()) {
            return Err(StoreError::NotFound("blob"));
        }
        d.renditions.insert((hash.as_str().to_owned(), max_dim), (mime.to_owned(), bytes.to_vec()));
        Ok(())
    }

    fn get_rendition(&self, hash: &BlobHash, max_dim: u32) -> StoreResult<Option<(String, Vec<u8>)>> {
        Ok(self.d.borrow().renditions.get(&(hash.as_str().to_owned(), max_dim)).cloned())
    }

    fn purge_orphan_blobs(&self, older_than: Timestamp) -> StoreResult<usize> {
        let mut d = self.d.borrow_mut();
        let used: Vec<String> =
            d.containers.values().flat_map(|(_, ix)| ix.images.iter().map(|h| h.as_str().to_owned())).collect();
        let doomed: Vec<String> = d
            .blobs
            .iter()
            .filter(|(h, b)| !used.contains(h) && b.created < older_than)
            .map(|(h, _)| h.clone())
            .collect();
        for h in &doomed {
            d.blobs.remove(h);
            d.renditions.retain(|(rh, _), _| rh != h);
        }
        Ok(doomed.len())
    }
}

#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

#[cfg(test)]
mod tests {
    crate::store_contract_tests!(Box::new(crate::memory::InMemoryStore::new()));
}
