use oxide_browser::{
    Action, Tab, Url,
    document::Document,
    network::{Error, Limits, Load, Network, PageLoad},
};
use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

pub const MAX_TABS: usize = 64;
pub const HISTORY: usize = 64;
pub const MAX_MARKS: usize = 500;

pub fn address(input: &str) -> Option<Url> {
    let s = input.trim();
    if s.is_empty() || s.len() > 8192 || s.chars().any(char::is_control) {
        return None;
    }
    let url = if s.contains("://") {
        Url::parse(s).ok()?
    } else if s.contains(' ')
        || (!s.contains('.')
            && !s.starts_with("localhost")
            && !s.starts_with('[')
            && !s.contains(':'))
    {
        let mut u = Url::parse("https://duckduckgo.com/").ok()?;
        u.query_pairs_mut().append_pair("q", s);
        u
    } else {
        Url::parse(&format!("https://{s}")).ok()?
    };
    allowed(&url).then_some(url)
}

pub fn allowed(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none()
}

pub struct WindowTab {
    pub nav: Tab,
    pub input: String,
    pub title: String,
    pub doc: Option<std::sync::Arc<Document>>,
    pub canvas: super::canvas::Canvas,
    pub focus: Option<oxide_browser::dom::NodeId>,
    pub pictures: super::pictures::Pictures,
    pub forms: super::forms::Panel,
    pub load: Option<PageLoad>,
    pub error: Option<String>,
    pub scroll: u32,
    pub sleeping: bool,
    pub last_used: u64,
}

impl WindowTab {
    pub fn new() -> Self {
        Self {
            nav: Tab::new(HISTORY.try_into().unwrap()),
            input: String::new(),
            title: String::new(),
            doc: None,
            canvas: Default::default(),
            forms: Default::default(),
            focus: None,
            pictures: Default::default(),
            load: None,
            error: None,
            scroll: 0,
            sleeping: false,
            last_used: 0,
        }
    }
    pub fn label(&self) -> &str {
        if !self.title.is_empty() {
            return &self.title;
        }
        self.nav
            .current()
            .and_then(Url::host_str)
            .unwrap_or("Новая вкладка")
    }
    pub fn go(&mut self, net: &Network, action: Action<'_>) {
        let reload = matches!(action, Action::Reload);
        match self.nav.begin(action) {
            Ok(Some(req)) => {
                self.input = req.url().to_string();
                self.error = None;
                self.sleeping = false;
                self.load = Some(if reload {
                    net.reload(req)
                } else {
                    net.page(req)
                });
            }
            Ok(None) => {}
            Err(_) => self.error = Some("Проверьте адрес".into()),
        }
    }
    pub fn stop(&mut self) {
        if let Some(load) = self.load.take() {
            let _ = load.cancel(&mut self.nav);
        }
        self.input = self
            .nav
            .current()
            .map(ToString::to_string)
            .unwrap_or_default();
        self.error = None;
    }
    fn poll(&mut self) -> bool {
        let Some(result) = self.load.as_mut().and_then(|load| load.poll(&mut self.nav)) else {
            return false;
        };
        self.load = None;
        match result {
            Ok(doc) => {
                if self.doc.is_some() {
                    self.scroll = 0
                }
                self.input = doc.url().to_string();
                self.title = doc.title().chars().take(100).collect();
                self.focus = None;
                self.forms = super::forms::Panel::new(&doc);
                self.pictures = super::pictures::Pictures::new(&doc);
                self.canvas = Default::default();
                self.doc = Some(doc.into());
                self.error = None;
                true
            }
            Err(err) => {
                if let Some(doc) = &self.doc {
                    self.input = doc.url().to_string();
                }
                self.error = Some(message(err));
                false
            }
        }
    }
}

fn message(err: Error) -> String {
    match err {
        Error::Status(n) => format!("Ошибка HTTP {n}"),
        Error::Timeout => "Время ожидания истекло".into(),
        Error::Busy => "Все соединения заняты. Повторите попытку".into(),
        Error::TooLarge => "Превышен размер файла".into(),
        Error::Storage => "Не удалось сохранить файл".into(),
        Error::BlockedUrl | Error::BadRedirect | Error::RedirectLimit => {
            "Переход заблокирован".into()
        }
        Error::MediaType => "Этот формат можно скачать через меню загрузок".into(),
        _ => "Не удалось загрузить. Проверьте соединение и адрес".into(),
    }
}

pub struct Transfer {
    pub path: PathBuf,
    pub load: Option<Load<u64>>,
    pub status: String,
}

pub struct Profile {
    pub tabs: Vec<WindowTab>,
    pub active: usize,
    pub marks: Vec<Url>,
    pub downloads: Vec<Transfer>,
    pub private: bool,
    pub dirty: bool,
    pub net: Network,
    clock: u64,
}

impl Profile {
    pub fn new(private: bool) -> Result<Self, Error> {
        let limits = Limits {
            cache_bytes: 2 * 1024 * 1024,
            concurrent: 3,
            ..Limits::default()
        };
        Ok(Self {
            tabs: vec![WindowTab::new()],
            active: 0,
            marks: vec![],
            downloads: vec![],
            private,
            dirty: false,
            net: Network::new(limits)?,
            clock: 0,
        })
    }
    pub fn tab(&self) -> &WindowTab {
        &self.tabs[self.active]
    }
    pub fn current(&mut self) -> &mut WindowTab {
        &mut self.tabs[self.active]
    }
    pub fn go(&mut self, a: Action<'_>) {
        self.tabs[self.active].go(&self.net, a);
    }
    pub fn submit(&mut self) {
        if let Some(url) = address(&self.tab().input) {
            self.go(Action::Open(url.as_str()));
        } else {
            self.current().error = Some("Проверьте адрес".into())
        }
    }
    pub fn select(&mut self, i: usize) {
        self.active = i;
        self.clock += 1;
        self.current().last_used = self.clock;
        self.dirty = true;
        if self.tab().sleeping {
            self.go(Action::Reload);
        }
    }
    pub fn add(&mut self) {
        if self.tabs.len() < MAX_TABS {
            self.tabs.push(WindowTab::new());
            self.select(self.tabs.len() - 1);
        } else {
            self.current().error = Some("Достигнут лимит вкладок".into())
        }
    }
    pub fn close(&mut self, i: usize) {
        self.tabs.remove(i);
        if self.tabs.is_empty() {
            self.tabs.push(WindowTab::new())
        }
        let active = if i < self.active {
            self.active - 1
        } else {
            self.active.min(self.tabs.len() - 1)
        };
        self.select(active);
    }
    pub fn bookmark(&mut self) {
        if let Some(url) = self.tab().nav.current().cloned() {
            if let Some(index) = self.marks.iter().position(|u| *u == url) {
                self.marks.remove(index);
            } else if self.marks.len() < MAX_MARKS {
                self.marks.push(url);
            } else {
                self.current().error = Some("Список закладок заполнен".into())
            }
            self.dirty = true;
        }
    }
    pub fn download(&mut self, url: Url, dir: PathBuf) {
        let ext = url
            .path()
            .rsplit_once('.')
            .map(|(_, x)| x.to_ascii_lowercase())
            .unwrap_or_default();
        let ext = match ext.as_str() {
            "jpg" | "png" | "jpeg" | "gif" | "webp" | "txt" | "pdf" | "zip" | "mp3" | "mp4" => {
                ext.as_str()
            }
            _ => "download",
        };
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let path = dir.join(format!("oxide-{stamp}.{ext}"));
        let load = self.net.download(url, path.clone(), 256 * 1024 * 1024);
        if self.downloads.len() >= 32
            && let Some(i) = self.downloads.iter().rposition(|d| d.load.is_none())
        {
            self.downloads.remove(i);
        }
        self.downloads.insert(
            0,
            Transfer {
                path,
                load: Some(load),
                status: "Загрузка…".into(),
            },
        );
    }
    pub fn tick(&mut self) -> bool {
        let mut pending = false;
        for t in &mut self.tabs {
            self.dirty |= t.poll();
            pending |= t.load.is_some();
        }
        for item in &mut self.downloads {
            if let Some(result) = item.load.as_mut().and_then(Load::poll) {
                item.load = None;
                item.status = match result {
                    Ok(n) => format!("Готово · {n} байт"),
                    Err(e) => message(e),
                };
            }
            pending |= item.load.is_some();
        }
        self.trim();
        pending
    }
    // Keep at most one background DOM. Restore other tabs only on demand.
    fn trim(&mut self) {
        let warm = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(i, t)| *i != self.active && t.doc.is_some())
            .max_by_key(|(_, t)| t.last_used)
            .map(|(i, _)| i);
        for (i, t) in self.tabs.iter_mut().enumerate() {
            if i != self.active && Some(i) != warm && t.load.is_none() && t.doc.take().is_some() {
                t.forms = Default::default();
                t.pictures = Default::default();
                t.canvas = Default::default();
                t.sleeping = true;
            }
        }
    }
}
