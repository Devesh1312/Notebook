//! Data shapes exchanged with the UI. Mirrors `ui/src/api/types.ts` — keep in sync.

use crate::actor::NotebookInfo;
use crate::error::ApiError;
use notebook_app::services::{ImportedImage, PageContent};
use notebook_app::{SearchHit, TagDef, TagHit};
use notebook_domain::machines::theme::{Appearance, ThemeMode, ThemeState};
use notebook_domain::{Container, Page, Section, SectionGroup};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeDto {
    pub mode: ThemeMode,
    pub effective: Appearance,
}

impl From<&ThemeState> for ThemeDto {
    fn from(s: &ThemeState) -> Self {
        Self { mode: s.mode, effective: s.effective() }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStateDto {
    pub notebooks: Vec<NotebookInfo>,
    /// Notebook the UI should show first.
    pub active: Option<String>,
    pub theme: ThemeDto,
    pub notices: Vec<ApiError>,
    pub recent: Vec<String>,
    pub notebooks_dir: String,
    pub backups_dir: String,
    pub logs_dir: String,
    pub version: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionDto {
    pub id: String,
    pub name: String,
    pub color: String,
    pub group_id: Option<String>,
    pub deleted_at: Option<i64>,
}

impl From<Section> for SectionDto {
    fn from(s: Section) -> Self {
        Self {
            id: s.id.to_string(),
            name: s.name.as_str().to_owned(),
            color: s.color,
            group_id: s.group_id.map(|g| g.to_string()),
            deleted_at: s.deleted_at.map(|t| t.0),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupDto {
    pub id: String,
    pub name: String,
    pub parent_id: Option<String>,
}

impl From<SectionGroup> for GroupDto {
    fn from(g: SectionGroup) -> Self {
        Self { id: g.id.to_string(), name: g.name.as_str().to_owned(), parent_id: g.parent_id.map(|p| p.to_string()) }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeDto {
    pub groups: Vec<GroupDto>,
    pub sections: Vec<SectionDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageDto {
    pub id: String,
    pub section_id: String,
    pub parent_page_id: Option<String>,
    pub level: u8,
    pub title: String,
    pub display_title: String,
    pub created_at: i64,
    pub modified_at: i64,
    pub deleted_at: Option<i64>,
    pub rev: u64,
}

impl From<Page> for PageDto {
    fn from(p: Page) -> Self {
        Self {
            display_title: p.display_title().to_owned(),
            id: p.id.to_string(),
            section_id: p.section_id.to_string(),
            parent_page_id: p.parent_page_id.map(|i| i.to_string()),
            level: p.level,
            title: p.title,
            created_at: p.created_at.0,
            modified_at: p.modified_at.0,
            deleted_at: p.deleted_at.map(|t| t.0),
            rev: p.rev,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerDto {
    pub id: String,
    pub page_id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub z: i32,
    pub content: String,
    pub rev: u64,
    /// Unsaved content recovered from the crash journal, if any.
    pub recovered: Option<String>,
}

impl From<Container> for ContainerDto {
    fn from(c: Container) -> Self {
        Self {
            id: c.id.to_string(),
            page_id: c.page_id.to_string(),
            x: c.x,
            y: c.y,
            width: c.width,
            z: c.z,
            content: c.content_json,
            rev: c.rev,
            recovered: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageContentDto {
    pub page: PageDto,
    pub containers: Vec<ContainerDto>,
}

impl From<PageContent> for PageContentDto {
    fn from(p: PageContent) -> Self {
        Self { page: p.page.into(), containers: p.containers.into_iter().map(Into::into).collect() }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveContainerIn {
    pub id: String,
    pub page_id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub z: i32,
    pub content: String,
    pub expected_rev: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveResultDto {
    pub rev: u64,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHitDto {
    pub notebook_id: String,
    pub notebook_name: String,
    pub page_id: String,
    pub section_id: String,
    pub title: String,
    pub snippet: String,
}

impl SearchHitDto {
    pub fn new(nb: &NotebookInfo, h: SearchHit) -> Self {
        Self {
            notebook_id: nb.id.clone(),
            notebook_name: nb.name.clone(),
            page_id: h.page_id.to_string(),
            section_id: h.section_id.to_string(),
            title: if h.title.trim().is_empty() { "Untitled page".into() } else { h.title },
            snippet: h.snippet,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagDefDto {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color: String,
}

impl From<TagDef> for TagDefDto {
    fn from(d: TagDef) -> Self {
        Self { id: d.id, name: d.name, icon: d.icon, color: d.color }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagHitDto {
    pub notebook_id: String,
    pub notebook_name: String,
    pub page_id: String,
    pub section_id: String,
    pub page_title: String,
    pub tag: String,
    pub text: String,
    pub done: bool,
}

impl TagHitDto {
    pub fn new(nb: &NotebookInfo, t: TagHit) -> Self {
        Self {
            notebook_id: nb.id.clone(),
            notebook_name: nb.name.clone(),
            page_id: t.page_id.to_string(),
            section_id: t.section_id.to_string(),
            page_title: if t.page_title.trim().is_empty() { "Untitled page".into() } else { t.page_title },
            tag: t.tag,
            text: t.text,
            done: t.done,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecycleBinDto {
    pub pages: Vec<PageDto>,
    pub sections: Vec<SectionDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageDto {
    pub hash: String,
    pub mime: String,
    pub width: u32,
    pub height: u32,
    pub byte_len: u64,
}

impl From<ImportedImage> for ImageDto {
    fn from(i: ImportedImage) -> Self {
        Self { hash: i.hash.as_str().to_owned(), mime: i.mime, width: i.width, height: i.height, byte_len: i.byte_len }
    }
}
