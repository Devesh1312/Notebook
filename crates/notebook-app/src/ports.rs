//! Ports: the only way the application talks to the outside world.
//! Small, role-specific traits (Interface Segregation).

use notebook_domain::{
    Container, ContainerId, Name, Page, PageId, Section, SectionGroup, SectionGroupId, SectionId, SortKey, Timestamp,
};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum StoreError {
    #[error("{0} not found")]
    NotFound(&'static str),
    /// Optimistic-concurrency failure: someone saved a newer revision.
    #[error("revision conflict (expected {expected}, found {actual})")]
    Conflict { expected: u64, actual: u64 },
    #[error("invalid data: {0}")]
    Invalid(String),
    #[error("notebook is read-only")]
    ReadOnly,
    #[error("storage is corrupt: {0}")]
    Corrupt(String),
    #[error("storage I/O failed: {0}")]
    Io(String),
}

pub type StoreResult<T> = Result<T, StoreError>;

/// Time source. Injected so tests control time.
pub trait Clock {
    fn now(&self) -> Timestamp;
}

pub trait SectionStore {
    fn insert_section(&self, section: &Section) -> StoreResult<()>;
    /// Non-deleted sections (in any group) in display order.
    fn list_sections(&self) -> StoreResult<Vec<Section>>;
    fn get_section(&self, id: SectionId) -> StoreResult<Section>;
    fn rename_section(&self, id: SectionId, name: &Name) -> StoreResult<()>;
    fn set_section_color(&self, id: SectionId, color: &str) -> StoreResult<()>;
    fn move_section(&self, id: SectionId, group: Option<SectionGroupId>, sort_key: &SortKey) -> StoreResult<()>;
    fn set_section_deleted(&self, id: SectionId, at: Option<Timestamp>) -> StoreResult<()>;
    fn list_deleted_sections(&self) -> StoreResult<Vec<Section>>;
    /// Permanently remove a section with all its pages.
    fn purge_section(&self, id: SectionId) -> StoreResult<()>;
}

pub trait SectionGroupStore {
    fn insert_group(&self, g: &SectionGroup) -> StoreResult<()>;
    /// Non-deleted groups in display order.
    fn list_groups(&self) -> StoreResult<Vec<SectionGroup>>;
    fn get_group(&self, id: SectionGroupId) -> StoreResult<SectionGroup>;
    fn rename_group(&self, id: SectionGroupId, name: &Name) -> StoreResult<()>;
    fn move_group(&self, id: SectionGroupId, parent: Option<SectionGroupId>, sort_key: &SortKey) -> StoreResult<()>;
    /// Cascades to nested groups and their sections.
    fn set_group_deleted(&self, id: SectionGroupId, at: Option<Timestamp>) -> StoreResult<()>;
}

pub trait PageReader {
    /// Non-deleted pages of a section in display order.
    fn list_pages(&self, section: SectionId) -> StoreResult<Vec<Page>>;
    fn get_page(&self, id: PageId) -> StoreResult<Page>;
    fn list_containers(&self, page: PageId) -> StoreResult<Vec<Container>>;
    /// Pages currently in the recycle bin.
    fn list_deleted_pages(&self) -> StoreResult<Vec<Page>>;
}

/// Derived, searchable data extracted from a container's content.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContentIndex {
    pub text: String,
    pub tags: Vec<TagItem>,
    pub images: Vec<BlobHash>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagItem {
    pub tag: String,
    pub text: String,
    pub done: bool,
}

/// Where a page lives. Used to move page trees in one transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub id: PageId,
    pub section_id: SectionId,
    pub parent_page_id: Option<PageId>,
    pub level: u8,
    pub sort_key: SortKey,
}

pub trait PageWriter {
    fn insert_page(&self, page: &Page) -> StoreResult<()>;
    /// Returns the new revision. Fails with `Conflict` if `expected_rev` is stale.
    fn rename_page(&self, id: PageId, title: &str, expected_rev: u64, now: Timestamp) -> StoreResult<u64>;
    /// Insert (`expected_rev == None`) or update a container and refresh the
    /// page's search text, tags and image references atomically.
    /// Returns the container's new revision.
    fn upsert_container(
        &self,
        c: &Container,
        index: &ContentIndex,
        expected_rev: Option<u64>,
        now: Timestamp,
    ) -> StoreResult<u64>;
    fn delete_container(&self, id: ContainerId, now: Timestamp) -> StoreResult<()>;
    /// Apply placements atomically (all or nothing).
    fn place_pages(&self, placements: &[Placement], now: Timestamp) -> StoreResult<()>;
    fn set_page_deleted(&self, id: PageId, at: Option<Timestamp>) -> StoreResult<()>;
    /// Permanently remove a page, its subpages and containers.
    fn purge_page(&self, id: PageId) -> StoreResult<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub page_id: PageId,
    pub section_id: SectionId,
    pub title: String,
    /// Snippet with `[` `]` around matches; rendered as text, never HTML.
    pub snippet: String,
}

pub trait SearchIndex {
    /// `query` is raw user input; implementations must escape it.
    fn search(&self, query: &str, limit: usize) -> StoreResult<Vec<SearchHit>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagHit {
    pub page_id: PageId,
    pub section_id: SectionId,
    pub page_title: String,
    pub tag: String,
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagDef {
    /// `[a-z0-9-]{1,40}`; built-ins use fixed ids (`todo`, `important`, …).
    pub id: String,
    pub name: String,
    /// A short symbol (emoji or 1–2 characters).
    pub icon: String,
    pub color: String,
}

pub trait TagIndex {
    /// Every tagged item on non-deleted pages.
    fn list_tagged(&self) -> StoreResult<Vec<TagHit>>;
    fn list_tag_defs(&self) -> StoreResult<Vec<TagDef>>;
    fn put_tag_def(&self, def: &TagDef) -> StoreResult<()>;
    fn delete_tag_def(&self, id: &str) -> StoreResult<()>;
}

/// SHA-256, hex-encoded (64 lowercase hex chars).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlobHash(String);

impl BlobHash {
    /// Validates format: used to reject hostile `note-asset://` URLs and file contents.
    pub fn parse(s: &str) -> Result<Self, StoreError> {
        if s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            Ok(Self(s.to_owned()))
        } else {
            Err(StoreError::Invalid("blob hash".into()))
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobInfo {
    pub hash: BlobHash,
    pub mime: String,
    pub byte_len: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

pub trait BlobStore {
    /// Content-addressed: storing identical bytes twice is a no-op that returns the same hash.
    fn put_blob(&self, bytes: &[u8], mime: &str, dims: Option<(u32, u32)>, now: Timestamp) -> StoreResult<BlobInfo>;
    fn get_blob(&self, hash: &BlobHash) -> StoreResult<Vec<u8>>;
    fn blob_info(&self, hash: &BlobHash) -> StoreResult<BlobInfo>;
    fn put_rendition(&self, hash: &BlobHash, max_dim: u32, mime: &str, bytes: &[u8]) -> StoreResult<()>;
    /// `(mime, bytes)` of a cached downscaled copy, if one exists.
    fn get_rendition(&self, hash: &BlobHash, max_dim: u32) -> StoreResult<Option<(String, Vec<u8>)>>;
    /// Remove blobs no container references that are older than `older_than`.
    fn purge_orphan_blobs(&self, older_than: Timestamp) -> StoreResult<usize>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sec_blob_hash_rejects_traversal_and_bad_format() {
        assert!(BlobHash::parse("../../etc/passwd").is_err());
        assert!(BlobHash::parse(&"A".repeat(64)).is_err(), "uppercase rejected");
        assert!(BlobHash::parse(&"a".repeat(63)).is_err());
        assert!(BlobHash::parse(&"a".repeat(64)).is_ok());
    }
}
