//! A separate Windows host for pages that need a full web engine.
use crate::shell::model::allowed;
use oxide_browser::Url;
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    sync::Arc,
};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder};

pub fn launch(url: Url) {
    std::thread::spawn(move || -> std::io::Result<()> {
        let mut child = Command::new(std::env::current_exe()?)
            .arg("--web")
            .stdin(Stdio::piped())
            .spawn()?;
        if let Some(mut pipe) = child.stdin.take() {
            pipe.write_all(url.as_str().as_bytes())?;
        }
        child.wait()?;
        Ok(())
    });
}

fn address(raw: &str) -> Option<Url> {
    Url::parse(raw).ok().filter(allowed)
}

struct Host {
    url: Url,
    view: Option<WebView>,
    window: Option<Arc<Window>>,
    context: WebContext,
    error: Option<String>,
}

impl Host {
    fn start(&mut self, events: &ActiveEventLoop) -> Result<(), String> {
        let window = Arc::new(
            events
                .create_window(
                    Window::default_attributes()
                        .with_title("Oxide · Web")
                        .with_inner_size(winit::dpi::LogicalSize::new(1080., 720.)),
                )
                .map_err(|e| e.to_string())?,
        );
        let title = window.clone();
        let view = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_incognito(true)
            .with_devtools(false)
            .with_navigation_handler(move |raw| {
                let Some(url) = address(&raw) else {
                    return false;
                };
                title.set_title(&format!(
                    "Oxide · Web · {}",
                    url.origin().ascii_serialization()
                ));
                true
            })
            .with_download_started_handler(|_, _| false)
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_url(self.url.as_str())
            .build(window.as_ref())
            .map_err(|e| e.to_string())?;
        self.view = Some(view);
        self.window = Some(window);
        Ok(())
    }
}
impl ApplicationHandler for Host {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_none()
            && let Err(e) = self.start(events)
        {
            self.error = Some(e);
            events.exit();
        }
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            events.exit();
        }
    }
}

pub fn run() -> Result<(), String> {
    let mut raw = String::new();
    std::io::stdin()
        .take(8193)
        .read_to_string(&mut raw)
        .map_err(|e| e.to_string())?;
    if raw.len() > 8192 {
        return Err("Address too long".into());
    }
    let url = address(&raw).ok_or("Unsupported address")?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut host = Host {
        url,
        view: None,
        window: None,
        context: WebContext::new(Some(dir.path().to_owned())),
        error: None,
    };
    let events = EventLoop::new().map_err(|e| e.to_string())?;
    events.run_app(&mut host).map_err(|e| e.to_string())?;
    host.error.map_or(Ok(()), Err)
}
