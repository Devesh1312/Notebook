//! Core entities. Plain data + invariant-enforcing constructors. Composition:
//! a `Page` *has* containers (by id), a `Section` *has* pages — no inheritance.

use crate::{ContainerId, Name, PageId, SectionGroupId, SectionId, SortKey, Timestamp};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// OneNote allows page → subpage → sub-subpage: levels 0, 1, 2.
pub const MAX_PAGE_LEVEL: u8 = 2;

/// Recycle-bin retention (OneNote uses 60 days).
pub const RECYCLE_RETENTION_DAYS: i64 = 60;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EntityError {
    #[error("pages can be nested at most {MAX_PAGE_LEVEL} levels deep")]
    TooDeep,
    #[error("a subpage must be in the same section as its parent")]
    CrossSectionParent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Section {
    pub id: SectionId,
    pub name: Name,
    /// `None` = top level of the notebook.
    pub group_id: Option<SectionGroupId>,
    /// `#RRGGBB`; validated by the adapter that renders it.
    pub color: String,
    pub sort_key: SortKey,
    pub deleted_at: Option<Timestamp>,
}

/// A folder of sections (and nested groups), as in OneNote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionGroup {
    pub id: SectionGroupId,
    pub parent_id: Option<SectionGroupId>,
    pub name: Name,
    pub sort_key: SortKey,
    pub deleted_at: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    pub id: PageId,
    pub section_id: SectionId,
    pub parent_page_id: Option<PageId>,
    pub level: u8,
    /// Titles may be empty ("Untitled page"), so this is a plain string.
    pub title: String,
    pub sort_key: SortKey,
    pub created_at: Timestamp,
    pub modified_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
    /// Monotonic revision for optimistic concurrency.
    pub rev: u64,
}

impl Page {
    /// Creates a top-level page.
    #[must_use]
    pub fn new_top_level(section_id: SectionId, title: String, sort_key: SortKey, now: Timestamp) -> Self {
        Self {
            id: PageId::new(),
            section_id,
            parent_page_id: None,
            level: 0,
            title,
            sort_key,
            created_at: now,
            modified_at: now,
            deleted_at: None,
            rev: 0,
        }
    }

    /// Creates a subpage of `parent`, enforcing the depth and same-section rules.
    pub fn new_child_of(parent: &Self, title: String, sort_key: SortKey, now: Timestamp) -> Result<Self, EntityError> {
        let level = parent.level.checked_add(1).ok_or(EntityError::TooDeep)?;
        if level > MAX_PAGE_LEVEL {
            return Err(EntityError::TooDeep);
        }
        Ok(Self {
            parent_page_id: Some(parent.id),
            level,
            ..Self::new_top_level(parent.section_id, title, sort_key, now)
        })
    }

    #[must_use]
    pub fn is_deleted(&self) -> bool {
        self.deleted_at.is_some()
    }

    /// Recycle-bin rule: purge once retention has elapsed.
    #[must_use]
    pub fn should_purge(&self, now: Timestamp) -> bool {
        self.deleted_at.is_some_and(|t| now.millis_since(t) >= RECYCLE_RETENTION_DAYS * Timestamp::MS_PER_DAY)
    }

    /// Display title for empty titles (OneNote shows "Untitled page").
    #[must_use]
    pub fn display_title(&self) -> &str {
        let t = self.title.trim();
        if t.is_empty() {
            "Untitled page"
        } else {
            t
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContainerKind {
    Text,
    Image,
}

impl ContainerKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Image => "image",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "text" => Some(Self::Text),
            "image" => Some(Self::Image),
            _ => None,
        }
    }
}

/// A free-positioned block on the page canvas (OneNote "outline").
/// `content_json` is ProseMirror JSON — never HTML — so it cannot carry script.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Container {
    pub id: ContainerId,
    pub page_id: PageId,
    pub kind: ContainerKind,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub z: i32,
    pub content_json: String,
    pub rev: u64,
}

/// Canvas bounds; clamps protect against hostile/corrupt coordinates.
pub const CANVAS_MAX: f64 = 100_000.0;
pub const MIN_CONTAINER_WIDTH: f64 = 40.0;

impl Container {
    #[must_use]
    pub fn new(page_id: PageId, kind: ContainerKind, x: f64, y: f64, width: f64, content_json: String) -> Self {
        let mut c = Self { id: ContainerId::new(), page_id, kind, x, y, width, z: 0, content_json, rev: 0 };
        c.clamp_geometry();
        c
    }

    /// Normalise geometry: NaN/∞ → 0, negatives → 0, cap at canvas size.
    pub fn clamp_geometry(&mut self) {
        let clamp = |v: f64, min: f64| if v.is_finite() { v.clamp(min, CANVAS_MAX) } else { min };
        self.x = clamp(self.x, 0.0);
        self.y = clamp(self.y, 0.0);
        self.width = clamp(self.width, MIN_CONTAINER_WIDTH);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn top() -> Page {
        Page::new_top_level(SectionId::new(), "Top".into(), SortKey::first(), Timestamp(0))
    }

    #[test]
    fn dom_page_nesting_limited_to_two_levels() {
        let p0 = top();
        let p1 = Page::new_child_of(&p0, "Sub".into(), SortKey::first(), Timestamp(0)).unwrap();
        let p2 = Page::new_child_of(&p1, "SubSub".into(), SortKey::first(), Timestamp(0)).unwrap();
        assert_eq!((p1.level, p2.level), (1, 2));
        assert_eq!(p2.section_id, p0.section_id);
        assert_eq!(
            Page::new_child_of(&p2, "Too deep".into(), SortKey::first(), Timestamp(0)),
            Err(EntityError::TooDeep)
        );
    }

    #[test]
    fn dom_hostile_level_does_not_overflow() {
        let mut p = top();
        p.level = u8::MAX;
        assert_eq!(Page::new_child_of(&p, String::new(), SortKey::first(), Timestamp(0)), Err(EntityError::TooDeep));
    }

    #[test]
    fn dom_recycle_bin_retention() {
        let mut p = top();
        assert!(!p.should_purge(Timestamp(i64::MAX)));
        p.deleted_at = Some(Timestamp(0));
        let day = Timestamp::MS_PER_DAY;
        assert!(!p.should_purge(Timestamp(59 * day)));
        assert!(p.should_purge(Timestamp(60 * day)));
    }

    #[test]
    fn dom_untitled_page_display() {
        let mut p = top();
        p.title = "   ".into();
        assert_eq!(p.display_title(), "Untitled page");
    }

    #[test]
    fn dom_container_geometry_is_clamped() {
        let c = Container::new(PageId::new(), ContainerKind::Text, f64::NAN, -5.0, f64::INFINITY, "{}".into());
        assert_eq!((c.x, c.y, c.width), (0.0, 0.0, MIN_CONTAINER_WIDTH));
        let c = Container::new(PageId::new(), ContainerKind::Text, 1e12, 10.0, 1.0, "{}".into());
        assert_eq!((c.x, c.y, c.width), (CANVAS_MAX, 10.0, MIN_CONTAINER_WIDTH));
    }

    #[test]
    fn dom_container_kind_roundtrip() {
        for k in [ContainerKind::Text, ContainerKind::Image] {
            assert_eq!(ContainerKind::parse(k.as_str()), Some(k));
        }
        assert_eq!(ContainerKind::parse("script"), None);
    }
}
