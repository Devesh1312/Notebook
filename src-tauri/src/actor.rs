//! Storage actor: one dedicated thread owns each open `.note` connection and
//! its services. Commands send it closures and await the reply.
//!
//! Why: SQLite connections are single-writer and not `Sync`; an actor gives
//! serialized access without locks leaking into every layer, keeps the UI
//! thread free, and gives shutdown a single place to flush and close.

use crate::error::ApiError;
use notebook_app::services::{ImageService, PageService, SectionService, TagService};
use notebook_app::Clock;
use notebook_domain::Timestamp;
use notebook_media::RasterImages;
use notebook_storage_sqlite::{OpenedNotebook, SqliteNotebook};
use serde::Serialize;
use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{mpsc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;
use tokio::sync::oneshot;
use tracing::{error, info, warn};

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
            .unwrap_or(0);
        Timestamp(ms)
    }
}

/// Everything the worker thread owns: one store, composed into services.
pub struct NotebookCtx {
    pub store: Rc<SqliteNotebook>,
    pub sections: SectionService,
    pub pages: PageService,
    pub tags: TagService,
    pub images: ImageService,
}

impl NotebookCtx {
    pub fn new(store: SqliteNotebook) -> Self {
        let store = Rc::new(store);
        let clock: Rc<dyn Clock> = Rc::new(SystemClock);
        Self {
            sections: SectionService::new(store.clone(), store.clone(), clock.clone()),
            pages: PageService::new(store.clone(), store.clone(), store.clone(), clock.clone()),
            tags: TagService::new(store.clone()),
            images: ImageService::new(store.clone(), Rc::new(RasterImages), clock),
            store,
        }
    }

    /// Housekeeping on open: recycle-bin retention and unused images.
    fn maintain(&self) {
        if self.store.is_read_only() {
            return;
        }
        let r = (self.pages.sweep_recycle_bin(), self.sections.sweep(), self.images.collect_garbage());
        match r {
            (Ok(p), Ok(s), Ok(i)) => info!(pages = p, sections = s, images = i, "maintenance done"),
            other => warn!(?other, "maintenance partially failed"),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NotebookInfo {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub read_only: bool,
}

type Job = Box<dyn FnOnce(&mut NotebookCtx) + Send>;

pub struct NotebookActor {
    tx: Mutex<Option<mpsc::Sender<Job>>>,
    join: Mutex<Option<JoinHandle<()>>>,
    info: Mutex<NotebookInfo>,
}

pub fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // A panic elsewhere must not take the whole app down: recover the data.
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl NotebookActor {
    pub fn spawn(opened: OpenedNotebook) -> Result<Self, ApiError> {
        let store = opened.store;
        let info = NotebookInfo {
            id: store.notebook_id().map_err(ApiError::from)?.to_string(),
            name: store.notebook_name().map_err(ApiError::from)?,
            path: store.path().to_path_buf(),
            read_only: store.is_read_only(),
        };
        let (tx, rx) = mpsc::channel::<Job>();
        let join = std::thread::Builder::new()
            .name(format!("store-{}", &info.id[..8.min(info.id.len())]))
            .spawn(move || worker(store, rx))
            .map_err(|e| {
                error!(error = %e, "could not start storage thread");
                ApiError::internal("storage thread")
            })?;
        info!(id = %info.id, path = %info.path.display(), read_only = info.read_only, "notebook actor started");
        Ok(Self { tx: Mutex::new(Some(tx)), join: Mutex::new(Some(join)), info: Mutex::new(info) })
    }

    pub fn info(&self) -> NotebookInfo {
        lock(&self.info).clone()
    }

    pub fn id(&self) -> String {
        lock(&self.info).id.clone()
    }

    pub fn set_name(&self, name: String) {
        lock(&self.info).name = name;
    }

    /// Run `f` on the storage thread and await its result.
    pub async fn call<R, F>(&self, f: F) -> Result<R, ApiError>
    where
        R: Send + 'static,
        F: FnOnce(&mut NotebookCtx) -> R + Send + 'static,
    {
        let (reply, response) = oneshot::channel();
        let job: Job = Box::new(move |ctx| {
            let _ = reply.send(f(ctx));
        });
        let sent = lock(&self.tx).as_ref().is_some_and(|tx| tx.send(job).is_ok());
        if !sent {
            return Err(ApiError::no_notebook());
        }
        response.await.map_err(|_| ApiError::internal("storage job"))
    }

    /// Stop accepting work, let queued jobs finish, close the file.
    /// Returns `false` if the worker didn't finish within `timeout`.
    pub fn shutdown(&self, timeout: Duration) -> bool {
        drop(lock(&self.tx).take());
        let Some(handle) = lock(&self.join).take() else { return true };
        let (done_tx, done_rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = handle.join();
            let _ = done_tx.send(());
        });
        let finished = done_rx.recv_timeout(timeout).is_ok();
        if !finished {
            warn!(?timeout, "storage thread did not finish in time");
        }
        finished
    }
}

impl Drop for NotebookActor {
    fn drop(&mut self) {
        self.shutdown(Duration::from_secs(5));
    }
}

fn worker(store: SqliteNotebook, rx: mpsc::Receiver<Job>) {
    let mut ctx = NotebookCtx::new(store);
    ctx.maintain();
    while let Ok(job) = rx.recv() {
        // A bug in one command must not kill the storage thread.
        if std::panic::catch_unwind(AssertUnwindSafe(|| job(&mut ctx))).is_err() {
            error!("storage job panicked; continuing");
        }
    }
    let NotebookCtx { store, sections, pages, tags, images } = ctx;
    drop((sections, pages, tags, images));
    match Rc::try_unwrap(store) {
        Ok(s) => match s.close() {
            Ok(()) => info!("notebook closed"),
            Err(e) => error!(error = %e, "error while closing notebook"),
        },
        Err(_) => error!("notebook store still referenced at shutdown"),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use notebook_domain::Name;
    use notebook_storage_sqlite::{create_notebook, open_notebook};

    fn block_on<F: std::future::Future>(f: F) -> F::Output {
        tauri::async_runtime::block_on(f)
    }

    #[test]
    fn actor_runs_jobs_and_closes_file_on_shutdown() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("A.note");
        create_notebook(&path, &Name::parse("A").unwrap()).unwrap().close().unwrap();
        let actor = NotebookActor::spawn(open_notebook(&path).unwrap()).unwrap();
        assert_eq!(actor.info().name, "A");
        assert_eq!(actor.id().len(), 36);

        let s = block_on(actor.call(|ctx| ctx.sections.create("Work", None))).unwrap().unwrap();
        let list = block_on(actor.call(|ctx| ctx.sections.list())).unwrap().unwrap();
        assert_eq!(list, vec![s]);

        assert!(actor.shutdown(Duration::from_secs(5)));
        assert_eq!(block_on(actor.call(|_| ())).unwrap_err().code, "no_notebook");
        assert!(open_notebook(&path).is_ok(), "exclusive lock released");
    }

    #[test]
    fn actor_survives_a_panicking_job() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("P.note");
        let actor = NotebookActor::spawn(OpenedNotebook {
            store: create_notebook(&path, &Name::parse("P").unwrap()).unwrap(),
            mode: notebook_domain::machines::session::OpenMode::ReadWrite,
        })
        .unwrap();
        #[allow(clippy::panic)]
        let r = block_on(actor.call(|_| -> () { panic!("boom") }));
        assert_eq!(r.unwrap_err().code, "internal");
        assert!(block_on(actor.call(|ctx| ctx.sections.list())).unwrap().is_ok(), "still alive");
    }
}
