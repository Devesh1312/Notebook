//! Tauri commands: thin controllers. Parse → delegate to one service on the
//! right notebook's storage actor → map. No business logic lives here.

use crate::actor::{lock, NotebookInfo};
use crate::dto::*;
use crate::error::ApiError;
use crate::journal::{self, JournalEntry};
use crate::notebooks;
use crate::state::AppState;
use crate::theme;
use notebook_app::content::is_safe_href;
use notebook_app::BlobHash;
use notebook_domain::machines::theme::ThemeMode;
use notebook_domain::{Container, ContainerId, ContainerKind, PageId, SectionGroupId, SectionId};
use notebook_storage_sqlite::NOTE_EXTENSION;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use tracing::{debug, error, info, instrument, warn};

type Res<T> = Result<T, ApiError>;

/// Largest single image accepted over IPC (2 GiB) — far beyond any real image.
const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024 * 1024 - 1;

fn parse_id<T: std::str::FromStr>(s: &str, what: &str) -> Res<T> {
    s.parse().map_err(|_| ApiError::invalid_id(what))
}
fn sid(s: &str) -> Res<SectionId> {
    parse_id(s, "section")
}
fn pid(s: &str) -> Res<PageId> {
    parse_id(s, "page")
}
fn gid(s: &str) -> Res<SectionGroupId> {
    parse_id(s, "section group")
}
fn opt<T>(v: Option<String>, f: fn(&str) -> Res<T>) -> Res<Option<T>> {
    v.as_deref().map(f).transpose()
}

fn actor(state: &State<'_, AppState>, notebook: &str) -> Res<Arc<crate::actor::NotebookActor>> {
    state.notebook(notebook)
}

/// Run `$body` with `ctx` on the notebook's storage thread; flatten errors.
macro_rules! on {
    ($state:expr, $nb:expr, |$ctx:ident| $body:expr) => {{
        let a = actor(&$state, &$nb)?;
        a.call(move |$ctx| $body).await?.map_err(ApiError::from)
    }};
}

// ── App ────────────────────────────────────────────────────

#[tauri::command]
pub fn get_app_state(state: State<'_, AppState>) -> AppStateDto {
    let notebooks = state.infos();
    let active = lock(&state.focus_request).take().or_else(|| {
        let last = lock(&state.settings).last_notebook.clone();
        last.and_then(|p| state.find_by_path(&p)).map(|a| a.id())
    });
    AppStateDto {
        active: active.or_else(|| notebooks.first().map(|n| n.id.clone())),
        notebooks,
        theme: ThemeDto::from(lock(&state.theme).state()),
        notices: std::mem::take(&mut *lock(&state.notices)),
        recent: lock(&state.settings).recent.iter().map(|p| p.display().to_string()).collect(),
        notebooks_dir: state.paths.notebooks.display().to_string(),
        backups_dir: state.paths.backups.display().to_string(),
        logs_dir: state.paths.logs.display().to_string(),
        version: env!("CARGO_PKG_VERSION"),
    }
}

/// The UI has painted with the correct theme: show the window (no white flash).
#[tauri::command]
pub fn ui_ready(window: WebviewWindow) {
    info!("UI ready");
    if let Err(e) = window.show().and_then(|()| window.set_focus()) {
        warn!(error = %e, "could not show main window");
    }
}

#[tauri::command]
pub fn set_theme_mode(app: AppHandle, mode: ThemeMode) -> ThemeDto {
    theme::set_mode(&app, mode)
}

/// UI → backend log forwarding. Bounded so a runaway loop can't fill the disk.
#[tauri::command]
pub fn log_frontend(level: String, message: String) {
    const MAX: usize = 2_000;
    let msg: String = message.chars().take(MAX).collect();
    match level.as_str() {
        "error" => error!(target: "ui", "{msg}"),
        "warn" => warn!(target: "ui", "{msg}"),
        "info" => info!(target: "ui", "{msg}"),
        _ => debug!(target: "ui", "{msg}"),
    }
}

/// Ctrl+click on a link. Only web and e-mail links leave the app.
#[tauri::command]
pub fn open_url(app: AppHandle, url: String) -> Res<()> {
    let lower = url.trim().to_ascii_lowercase();
    if !is_safe_href(&url) || lower.starts_with("note://") {
        warn!("blocked link with disallowed scheme");
        return Err(ApiError::new("invalid", "Only web (http/https) and e-mail links can be opened."));
    }
    app.opener().open_url(url.trim(), None::<&str>).map_err(|e| {
        warn!(error = %e, "could not open link");
        ApiError::new("io", "Windows could not open the link.")
    })
}

/// Open one of the app's own folders in Explorer (never an arbitrary path).
#[tauri::command]
pub fn open_folder(app: AppHandle, state: State<'_, AppState>, which: String) -> Res<()> {
    let dir = match which.as_str() {
        "notebooks" => &state.paths.notebooks,
        "backups" => &state.paths.backups,
        "logs" => &state.paths.logs,
        _ => return Err(ApiError::new("invalid", "Unknown folder.")),
    };
    app.opener()
        .open_path(dir.display().to_string(), None::<&str>)
        .map_err(|_| ApiError::new("io", "Could not open the folder."))
}

// ── Notebooks ──────────────────────────────────────────────

#[tauri::command]
#[instrument(skip(app, name))]
pub fn create_notebook(app: AppHandle, name: String) -> Res<NotebookInfo> {
    notebooks::create(&app, &name)
}

#[tauri::command]
pub async fn open_notebook_dialog(app: AppHandle, state: State<'_, AppState>) -> Res<Option<NotebookInfo>> {
    let picked = app
        .dialog()
        .file()
        .set_title("Open notebook")
        .add_filter("Notebook", &[NOTE_EXTENSION])
        .set_directory(&state.paths.notebooks)
        .blocking_pick_file();
    let Some(file) = picked else { return Ok(None) };
    let path = file.into_path().map_err(|_| ApiError::new("invalid", "Unsupported location."))?;
    notebooks::open_path(&app, &path).map(Some)
}

/// Re-open a notebook from the recent list.
#[tauri::command]
pub fn open_notebook_path(app: AppHandle, path: String) -> Res<NotebookInfo> {
    let path = PathBuf::from(path);
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case(NOTE_EXTENSION)) {
        return Err(ApiError::new("open_not_note", "Only .note files can be opened."));
    }
    notebooks::open_path(&app, &path)
}

#[tauri::command]
pub fn close_notebook(app: AppHandle, notebook: String) -> Res<()> {
    notebooks::close(&app, &notebook)
}

#[tauri::command]
pub async fn rename_notebook(state: State<'_, AppState>, notebook: String, name: String) -> Res<()> {
    let n = notebook_domain::Name::parse(&name).map_err(|e| ApiError::new("invalid", e.to_string()))?;
    let a = actor(&state, &notebook)?;
    let n2 = n.clone();
    a.call(move |ctx| ctx.store.rename_notebook(&n2)).await??;
    a.set_name(n.as_str().to_owned());
    Ok(())
}

// ── Sections & groups ──────────────────────────────────────

#[tauri::command]
pub async fn get_tree(state: State<'_, AppState>, notebook: String) -> Res<TreeDto> {
    on!(state, notebook, |ctx| {
        Ok::<_, notebook_app::StoreError>(TreeDto {
            groups: ctx.sections.list_groups()?.into_iter().map(Into::into).collect(),
            sections: ctx.sections.list()?.into_iter().map(Into::into).collect(),
        })
    })
}

#[tauri::command]
pub async fn create_section(
    state: State<'_, AppState>,
    notebook: String,
    name: String,
    group_id: Option<String>,
) -> Res<SectionDto> {
    let g = opt(group_id, gid)?;
    on!(state, notebook, |ctx| ctx.sections.create(&name, g).map(Into::into))
}

#[tauri::command]
pub async fn rename_section(state: State<'_, AppState>, notebook: String, id: String, name: String) -> Res<()> {
    let id = sid(&id)?;
    on!(state, notebook, |ctx| ctx.sections.rename(id, &name))
}

#[tauri::command]
pub async fn set_section_color(state: State<'_, AppState>, notebook: String, id: String, color: String) -> Res<()> {
    let id = sid(&id)?;
    on!(state, notebook, |ctx| ctx.sections.set_color(id, &color))
}

#[tauri::command]
pub async fn move_section(
    state: State<'_, AppState>,
    notebook: String,
    id: String,
    group_id: Option<String>,
    before_id: Option<String>,
    after_id: Option<String>,
) -> Res<()> {
    let (id, g, b, a) = (sid(&id)?, opt(group_id, gid)?, opt(before_id, sid)?, opt(after_id, sid)?);
    on!(state, notebook, |ctx| ctx.sections.move_to(id, g, b, a))
}

#[tauri::command]
pub async fn delete_section(state: State<'_, AppState>, notebook: String, id: String) -> Res<()> {
    let id = sid(&id)?;
    on!(state, notebook, |ctx| ctx.sections.delete(id))
}

#[tauri::command]
pub async fn create_group(
    state: State<'_, AppState>,
    notebook: String,
    name: String,
    parent_id: Option<String>,
) -> Res<GroupDto> {
    let p = opt(parent_id, gid)?;
    on!(state, notebook, |ctx| ctx.sections.create_group(&name, p).map(Into::into))
}

#[tauri::command]
pub async fn rename_group(state: State<'_, AppState>, notebook: String, id: String, name: String) -> Res<()> {
    let id = gid(&id)?;
    on!(state, notebook, |ctx| ctx.sections.rename_group(id, &name))
}

#[tauri::command]
pub async fn move_group(
    state: State<'_, AppState>,
    notebook: String,
    id: String,
    parent_id: Option<String>,
    before_id: Option<String>,
    after_id: Option<String>,
) -> Res<()> {
    let (id, p, b, a) = (gid(&id)?, opt(parent_id, gid)?, opt(before_id, gid)?, opt(after_id, gid)?);
    on!(state, notebook, |ctx| ctx.sections.move_group(id, p, b, a))
}

#[tauri::command]
pub async fn delete_group(state: State<'_, AppState>, notebook: String, id: String) -> Res<()> {
    let id = gid(&id)?;
    on!(state, notebook, |ctx| ctx.sections.delete_group(id))
}

// ── Pages ──────────────────────────────────────────────────

#[tauri::command]
pub async fn list_pages(state: State<'_, AppState>, notebook: String, section_id: String) -> Res<Vec<PageDto>> {
    let s = sid(&section_id)?;
    on!(state, notebook, |ctx| ctx.pages.list(s).map(|v| v.into_iter().map(Into::into).collect()))
}

#[tauri::command]
pub async fn get_page(state: State<'_, AppState>, notebook: String, id: String) -> Res<PageDto> {
    let id = pid(&id)?;
    on!(state, notebook, |ctx| ctx.pages.get(id).map(Into::into))
}

/// Find a page in any open notebook (for `note://page/<id>` links).
#[tauri::command]
pub async fn locate_page(state: State<'_, AppState>, id: String) -> Res<(String, PageDto)> {
    let id = pid(&id)?;
    for nb in state.all_notebooks() {
        if let Ok(Ok(p)) = nb.call(move |ctx| ctx.pages.get(id)).await {
            if p.deleted_at.is_none() {
                return Ok((nb.id(), p.into()));
            }
        }
    }
    Err(ApiError::new("not_found", "The linked page no longer exists or its notebook is not open."))
}

#[tauri::command]
pub async fn create_page(
    state: State<'_, AppState>,
    notebook: String,
    section_id: String,
    title: String,
) -> Res<PageDto> {
    let s = sid(&section_id)?;
    on!(state, notebook, |ctx| ctx.pages.create_page(s, &title).map(Into::into))
}

#[tauri::command]
pub async fn create_subpage(
    state: State<'_, AppState>,
    notebook: String,
    parent_id: String,
    title: String,
) -> Res<PageDto> {
    let p = pid(&parent_id)?;
    on!(state, notebook, |ctx| ctx.pages.create_subpage(p, &title).map(Into::into))
}

/// Returns the new revision.
#[tauri::command]
pub async fn rename_page(
    state: State<'_, AppState>,
    notebook: String,
    id: String,
    title: String,
    rev: u64,
) -> Res<u64> {
    let id = pid(&id)?;
    on!(state, notebook, |ctx| ctx.pages.rename_page(id, &title, rev))
}

#[tauri::command]
pub async fn delete_page(state: State<'_, AppState>, notebook: String, id: String) -> Res<()> {
    let id = pid(&id)?;
    on!(state, notebook, |ctx| ctx.pages.delete_page(id))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn move_page(
    state: State<'_, AppState>,
    notebook: String,
    id: String,
    section_id: String,
    parent_id: Option<String>,
    before_id: Option<String>,
    after_id: Option<String>,
) -> Res<()> {
    let (id, s, p, b, a) =
        (pid(&id)?, sid(&section_id)?, opt(parent_id, pid)?, opt(before_id, pid)?, opt(after_id, pid)?);
    on!(state, notebook, |ctx| ctx.pages.move_page(id, s, p, b, a))
}

#[tauri::command]
pub async fn copy_page(state: State<'_, AppState>, notebook: String, id: String, section_id: String) -> Res<PageDto> {
    let (id, s) = (pid(&id)?, sid(&section_id)?);
    on!(state, notebook, |ctx| ctx.pages.copy_page(id, s).map(Into::into))
}

// ── Page content ───────────────────────────────────────────

#[tauri::command]
pub async fn load_page(state: State<'_, AppState>, notebook: String, id: String) -> Res<PageContentDto> {
    let page_id = pid(&id)?;
    let mut dto: PageContentDto = on!(state, notebook, |ctx| ctx.pages.load(page_id).map(Into::into))?;
    // Attach unsaved work recovered from the crash journal.
    for entry in journal::for_page(&state.paths.recovery, &id) {
        match dto.containers.iter_mut().find(|c| c.id == entry.id) {
            Some(c) => c.recovered = Some(entry.content),
            None => dto.containers.push(ContainerDto {
                id: entry.id,
                page_id: entry.page_id,
                x: entry.x,
                y: entry.y,
                width: entry.width,
                z: entry.z,
                content: String::new(),
                rev: 0,
                recovered: Some(entry.content),
            }),
        }
    }
    Ok(dto)
}

#[tauri::command]
pub async fn save_container(
    state: State<'_, AppState>,
    notebook: String,
    input: SaveContainerIn,
) -> Res<SaveResultDto> {
    let c = Container {
        id: parse_id::<ContainerId>(&input.id, "container")?,
        page_id: pid(&input.page_id)?,
        kind: ContainerKind::Text,
        x: input.x,
        y: input.y,
        width: input.width,
        z: input.z,
        content_json: input.content.clone(),
        rev: 0,
    };
    let expected = input.expected_rev;
    let (rev, content) = on!(state, notebook, |ctx| ctx.pages.save_container(c, expected))?;
    journal::clear(&state.paths.recovery, &input.id)?;
    Ok(SaveResultDto { rev, content })
}

#[tauri::command]
pub async fn delete_container(state: State<'_, AppState>, notebook: String, id: String) -> Res<()> {
    let cid: ContainerId = parse_id(&id, "container")?;
    journal::clear(&state.paths.recovery, &id)?;
    match on!(state, notebook, |ctx| ctx.pages.delete_container(cid)) {
        // Never saved (only journaled): nothing to delete.
        Err(e) if e.code == "not_found" => Ok(()),
        other => other,
    }
}

#[tauri::command]
pub fn journal_write(state: State<'_, AppState>, input: SaveContainerIn) -> Res<()> {
    journal::write(&state.paths.recovery, &JournalEntry::from(&input))
}

#[tauri::command]
pub fn journal_clear(state: State<'_, AppState>, id: String) -> Res<()> {
    journal::clear(&state.paths.recovery, &id)
}

// ── Recycle bin ────────────────────────────────────────────

#[tauri::command]
pub async fn recycle_bin(state: State<'_, AppState>, notebook: String) -> Res<RecycleBinDto> {
    on!(state, notebook, |ctx| {
        Ok::<_, notebook_app::StoreError>(RecycleBinDto {
            pages: ctx.pages.list_deleted()?.into_iter().map(Into::into).collect(),
            sections: ctx.sections.list_deleted()?.into_iter().map(Into::into).collect(),
        })
    })
}

#[tauri::command]
pub async fn restore_page(state: State<'_, AppState>, notebook: String, id: String) -> Res<()> {
    let id = pid(&id)?;
    on!(state, notebook, |ctx| ctx.pages.restore_page(id))
}

#[tauri::command]
pub async fn purge_page(state: State<'_, AppState>, notebook: String, id: String) -> Res<()> {
    let id = pid(&id)?;
    on!(state, notebook, |ctx| ctx.pages.purge_page(id))
}

#[tauri::command]
pub async fn restore_section(state: State<'_, AppState>, notebook: String, id: String) -> Res<()> {
    let id = sid(&id)?;
    on!(state, notebook, |ctx| ctx.sections.restore(id))
}

#[tauri::command]
pub async fn purge_section(state: State<'_, AppState>, notebook: String, id: String) -> Res<()> {
    let id = sid(&id)?;
    on!(state, notebook, |ctx| ctx.sections.purge(id))
}

#[tauri::command]
pub async fn empty_recycle_bin(state: State<'_, AppState>, notebook: String) -> Res<()> {
    on!(state, notebook, |ctx| {
        for p in ctx.pages.list_deleted()? {
            ctx.pages.purge_page(p.id)?;
        }
        for s in ctx.sections.list_deleted()? {
            ctx.sections.purge(s.id)?;
        }
        ctx.images.collect_garbage().map(|_| ())
    })
}

// ── Tags ───────────────────────────────────────────────────

#[tauri::command]
pub async fn tag_defs(state: State<'_, AppState>, notebook: String) -> Res<Vec<TagDefDto>> {
    on!(state, notebook, |ctx| ctx.tags.defs().map(|v| v.into_iter().map(Into::into).collect()))
}

#[tauri::command]
pub async fn create_tag(
    state: State<'_, AppState>,
    notebook: String,
    name: String,
    icon: String,
    color: String,
) -> Res<TagDefDto> {
    on!(state, notebook, |ctx| ctx.tags.create_custom(&name, &icon, &color).map(Into::into))
}

#[tauri::command]
pub async fn delete_tag(state: State<'_, AppState>, notebook: String, id: String) -> Res<()> {
    on!(state, notebook, |ctx| ctx.tags.delete_custom(&id))
}

/// Tagged items across all open notebooks (Tags pane).
#[tauri::command]
pub async fn tag_summary(state: State<'_, AppState>) -> Res<Vec<TagHitDto>> {
    let mut out = vec![];
    for nb in state.all_notebooks() {
        let info = nb.info();
        match nb.call(|ctx| ctx.tags.summary()).await? {
            Ok(hits) => out.extend(hits.into_iter().map(|h| TagHitDto::new(&info, h))),
            Err(e) => warn!(error = %e, "tag summary failed for one notebook"),
        }
    }
    Ok(out)
}

// ── Search ─────────────────────────────────────────────────

/// Search every open notebook (Ctrl+E).
#[tauri::command]
pub async fn search(state: State<'_, AppState>, query: String) -> Res<Vec<SearchHitDto>> {
    if query.chars().count() > 500 {
        return Err(ApiError::new("invalid", "Search text is too long."));
    }
    let mut out = vec![];
    for nb in state.all_notebooks() {
        let info = nb.info();
        let q = query.clone();
        match nb.call(move |ctx| notebook_app::SearchIndex::search(&*ctx.store, &q, 50)).await? {
            Ok(hits) => out.extend(hits.into_iter().map(|h| SearchHitDto::new(&info, h))),
            Err(e) => warn!(error = %e, "search failed for one notebook"),
        }
    }
    Ok(out)
}

// ── Images ─────────────────────────────────────────────────

/// Raw-bytes upload (no base64). Header `x-notebook` names the target notebook.
#[tauri::command]
pub async fn import_image(state: State<'_, AppState>, request: tauri::ipc::Request<'_>) -> Res<ImageDto> {
    let notebook = request
        .headers()
        .get("x-notebook")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| ApiError::new("invalid", "Missing notebook."))?
        .to_owned();
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(ApiError::new("invalid", "Image data must be sent as raw bytes."));
    };
    if bytes.is_empty() || bytes.len() > MAX_IMAGE_BYTES {
        return Err(ApiError::new("invalid", "The image is empty or larger than 2 GB."));
    }
    let bytes = bytes.clone();
    on!(state, notebook, |ctx| ctx.images.import(&bytes).map(Into::into))
}

#[tauri::command]
pub async fn save_image_as(app: AppHandle, state: State<'_, AppState>, notebook: String, hash: String) -> Res<bool> {
    let h = BlobHash::parse(&hash).map_err(ApiError::from)?;
    let (mime, bytes) = on!(state, notebook, |ctx| ctx.images.original(&h))?;
    let ext = match mime.as_str() {
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/bmp" => "bmp",
        _ => "png",
    };
    let picked = app
        .dialog()
        .file()
        .set_title("Save image as")
        .set_file_name(format!("image.{ext}"))
        .add_filter("Image", &[ext])
        .blocking_save_file();
    let Some(file) = picked else { return Ok(false) };
    let path = file.into_path().map_err(|_| ApiError::new("invalid", "Unsupported location."))?;
    std::fs::write(&path, bytes).map_err(|e| {
        warn!(error = %e, "save image failed");
        ApiError::new("io", "The image could not be saved there.")
    })?;
    Ok(true)
}

/// Shutdown handshake: the UI has saved everything pending.
#[tauri::command]
pub fn ui_flushed(state: State<'_, AppState>) {
    if let Some(tx) = lock(&state.flush_ack).take() {
        let _ = tx.send(());
    }
}
