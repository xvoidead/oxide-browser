//! Background HTTP loads. Only the owner of a tab can apply a page response.
mod cache;
mod content;
mod http;
#[cfg(test)]
mod tls_tests;

use crate::{NavigationError, Request, Tab, Url, document::Document};
pub use content::Image;
use std::{
    sync::{Arc, mpsc},
    time::Duration,
};
use tokio::{
    runtime::{Builder, Runtime},
    sync::{Mutex, OnceCell, Semaphore},
    task::JoinHandle,
};

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Setup,
    Worker,
    Storage,
    Busy,
    Timeout,
    Connect,
    Transport,
    Body,
    BlockedUrl,
    BadRedirect,
    RedirectLimit,
    Status(u16),
    TooLarge,
    MediaType,
    ContentEncoding,
    InvalidImage,
    Navigation(NavigationError),
}

#[derive(Clone, Copy)]
pub struct Limits {
    pub connect_timeout: Duration,
    pub timeout: Duration,
    pub redirects: usize,
    pub html_bytes: usize,
    pub image_bytes: usize,
    pub cache_bytes: usize,
    pub concurrent: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(5),
            timeout: Duration::from_secs(20),
            redirects: 8,
            html_bytes: 4 * 1024 * 1024,
            image_bytes: 12 * 1024 * 1024,
            cache_bytes: 32 * 1024 * 1024,
            concurrent: 8,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Page,
    Stylesheet,
    Image,
}

#[derive(Clone)]
struct Body {
    mime: mime::Mime,
    bytes: Arc<[u8]>,
}

struct State {
    limits: Limits,
    client: OnceCell<reqwest::Client>,
    extra_root: Option<reqwest::Certificate>,
    cache: Mutex<cache::Cache>,
    slots: Arc<Semaphore>,
}

/// Share within one profile. Each instance has its own cache and connection pool.
pub struct Network {
    runtime: Option<Runtime>,
    state: Arc<State>,
}

impl Network {
    pub fn new(limits: Limits) -> Result<Self, Error> {
        Self::build(limits, None)
    }

    fn build(limits: Limits, extra_root: Option<reqwest::Certificate>) -> Result<Self, Error> {
        if limits.concurrent == 0 || limits.concurrent > Semaphore::MAX_PERMITS {
            return Err(Error::Setup);
        }
        let runtime = Builder::new_multi_thread()
            .worker_threads(2)
            .max_blocking_threads(8)
            .enable_all()
            .thread_name("oxide-net")
            .build()
            .map_err(|_| Error::Setup)?;
        Ok(Self {
            runtime: Some(runtime),
            state: Arc::new(State {
                limits,
                extra_root,
                client: OnceCell::new(),
                cache: Mutex::default(),
                slots: Arc::new(Semaphore::new(limits.concurrent)),
            }),
        })
    }

    fn submit<T: Send + 'static>(
        &self,
        work: impl Future<Output = Result<T, Error>> + Send + 'static,
    ) -> Load<T> {
        let (tx, rx) = mpsc::channel();
        let permit = self.state.slots.clone().try_acquire_owned();
        let timeout = self.state.limits.timeout;
        let task = self
            .runtime
            .as_ref()
            .expect("live network")
            .spawn(async move {
                let result = match permit {
                    Ok(_slot) => tokio::time::timeout(timeout, work)
                        .await
                        .unwrap_or(Err(Error::Timeout)),
                    Err(_) => Err(Error::Busy),
                };
                let _ = tx.send(result);
            });
        Load {
            rx,
            task,
            done: false,
        }
    }

    pub fn page(&self, request: Request) -> PageLoad {
        self.start(request, false)
    }

    /// Bypass the memory cache, including on each redirect hop.
    pub fn reload(&self, request: Request) -> PageLoad {
        self.start(request, true)
    }

    fn start(&self, request: Request, reload: bool) -> PageLoad {
        let state = self.state.clone();
        let url = request.url().clone();
        let load = self.submit(async move {
            let (url, body) = state.fetch(url, Kind::Page, reload).await?;
            let limit = state.limits.html_bytes;
            let mut doc = tokio::task::spawn_blocking(move || content::document(url, body, limit))
                .await
                .map_err(|_| Error::Worker)??;
            let candidates = doc.stylesheet_links();
            if candidates.is_empty() {
                return Ok(doc);
            }
            // Missing styles never invalidate a successfully fetched HTML document.
            let mut sheets = std::collections::HashMap::new();
            let budget = Duration::from_secs(3).min(state.limits.timeout / 3);
            let _ = tokio::time::timeout(budget, async {
                for (id, url) in candidates {
                    if let Ok((_, sheet)) = state.fetch(url, Kind::Stylesheet, reload).await {
                        let text = String::from_utf8_lossy(&sheet.bytes);
                        sheets.insert(id, text.trim_start_matches('\u{feff}').to_owned());
                    }
                }
            })
            .await;
            if sheets.is_empty() {
                return Ok(doc);
            }
            tokio::task::spawn_blocking(move || {
                doc.styles = crate::css::Styles::with_sheets(doc.dom(), &sheets);
                Ok(doc)
            })
            .await
            .map_err(|_| Error::Worker)?
        });
        PageLoad { request, load }
    }

    /// Decode off the UI and async worker threads. Keep only a bounded preview.
    pub fn preview(&self, url: Url) -> Load<image::RgbaImage> {
        let state = self.state.clone();
        self.submit(async move {
            let (_, body) = state.fetch(url, Kind::Image, false).await?;
            tokio::task::spawn_blocking(move || {
                let mut reader = image::ImageReader::new(std::io::Cursor::new(body.bytes))
                    .with_guessed_format()
                    .map_err(|_| Error::InvalidImage)?;
                let mut limits = image::Limits::default();
                limits.max_image_width = Some(4096);
                limits.max_image_height = Some(4096);
                limits.max_alloc = Some(32 * 1024 * 1024);
                reader.limits(limits);
                let img = reader.decode().map_err(|_| Error::InvalidImage)?;
                if img.width() > 640 || img.height() > 360 {
                    Ok(img.thumbnail(640, 360).into_rgba8())
                } else {
                    Ok(img.into_rgba8())
                }
            })
            .await
            .map_err(|_| Error::Worker)?
        })
    }

    pub fn image(&self, url: Url) -> Load<Image> {
        let state = self.state.clone();
        self.submit(async move {
            let (url, body) = state.fetch(url, Kind::Image, false).await?;
            Ok(Image::new(url, body))
        })
    }
}

impl Drop for Network {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

#[must_use = "dropping a load aborts the transfer"]
pub struct Load<T> {
    rx: mpsc::Receiver<Result<T, Error>>,
    task: JoinHandle<()>,
    done: bool,
}

impl<T> Load<T> {
    /// Nonblocking. A completed result is delivered only once.
    pub fn poll(&mut self) -> Option<Result<T, Error>> {
        if self.done {
            return None;
        }
        let result = match self.rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Err(Error::Worker),
        };
        self.done = true;
        Some(result)
    }

    pub fn cancel(self) {
        drop(self);
    }
}

impl<T> Drop for Load<T> {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[must_use = "poll or cancel the page load to finish navigation"]
pub struct PageLoad {
    request: Request,
    load: Load<Document>,
}

impl PageLoad {
    /// Return the new document only after a successful history commit.
    pub fn poll(&mut self, tab: &mut Tab) -> Option<Result<Document, Error>> {
        let result = self.load.poll()?;
        Some(match result {
            Ok(doc) => tab
                .commit(&self.request, doc.url().clone())
                .map(|()| doc)
                .map_err(Error::Navigation),
            Err(err) => tab
                .cancel(&self.request)
                .map_err(Error::Navigation)
                .and(Err(err)),
        })
    }

    pub fn cancel(self, tab: &mut Tab) -> Result<(), Error> {
        self.load.cancel();
        tab.cancel(&self.request).map_err(Error::Navigation)
    }
}

/// Candidate image sources. The caller decides which ones to request.
pub fn images(document: &Document) -> impl Iterator<Item = Url> {
    document
        .dom()
        .elements()
        .filter(|e| e.html_name() == Some("img"))
        .filter_map(|e| e.attr("src"))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter_map(|s| document.resolve_url(s).ok())
}
