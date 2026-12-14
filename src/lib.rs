#![forbid(unsafe_code)]
//! Browser navigation, documents, rendering and background networking.

mod box_style;
mod boxes;
mod css;
pub mod document;
pub mod dom;
pub mod forms;
pub mod interaction;
pub mod layout;
pub mod local;
pub mod network;
pub mod render;

use std::{collections::VecDeque, num::NonZeroUsize, sync::Arc};
pub use url::Url;

#[derive(Debug, PartialEq, Eq)]
pub enum NavigationError {
    InvalidUrl(url::ParseError),
    UnsupportedScheme,
    StaleRequest,
}

fn validate(url: Url) -> Result<Url, NavigationError> {
    match url.scheme() {
        "http" | "https" => Ok(url),
        _ => Err(NavigationError::UnsupportedScheme),
    }
}

/// Clones identify the same request, even across threads.
#[derive(Clone)]
pub struct Request(Arc<Url>);

impl Request {
    pub fn url(&self) -> &Url {
        &self.0
    }
}

pub enum Action<'a> {
    Open(&'a str),
    Back,
    Forward,
    Reload,
}

pub struct Tab {
    history: VecDeque<Url>,
    limit: NonZeroUsize,
    cursor: usize,
    pending: Option<(Request, Option<usize>)>,
}

impl Tab {
    pub fn new(limit: NonZeroUsize) -> Self {
        Self {
            history: VecDeque::new(),
            limit,
            cursor: 0,
            pending: None,
        }
    }

    pub fn current(&self) -> Option<&Url> {
        self.history.get(self.cursor)
    }

    /// Only confirmed addresses are part of the session snapshot.
    pub fn history(&self) -> (impl ExactSizeIterator<Item = &Url>, usize) {
        (self.history.iter(), self.cursor)
    }

    /// Returns None for unavailable history actions. Only a valid new
    /// request supersedes a pending one.
    pub fn begin(&mut self, action: Action<'_>) -> Result<Option<Request>, NavigationError> {
        let (url, target) = match action {
            Action::Open(input) => {
                let url = Url::options()
                    .base_url(self.current())
                    .parse(input)
                    .map_err(NavigationError::InvalidUrl)?;
                (validate(url)?, None)
            }
            other => {
                let index = match other {
                    Action::Back => self.cursor.checked_sub(1),
                    Action::Forward => self.cursor.checked_add(1),
                    _ => Some(self.cursor),
                };
                let Some(url) = index.and_then(|i| self.history.get(i)) else {
                    return Ok(None);
                };
                (url.clone(), index)
            }
        };
        let request = Request(Arc::new(url));
        self.pending = Some((request.clone(), target));
        Ok(Some(request))
    }

    fn take_pending(&mut self, request: &Request) -> Result<Option<usize>, NavigationError> {
        match self
            .pending
            .take_if(|(active, _)| Arc::ptr_eq(&active.0, &request.0))
        {
            Some((_, target)) => Ok(target),
            None => Err(NavigationError::StaleRequest),
        }
    }

    /// Call on cancellation or load failure.
    pub fn cancel(&mut self, request: &Request) -> Result<(), NavigationError> {
        self.take_pending(request).map(|_| ())
    }

    /// Complete a load with its absolute final URL, including any redirects.
    /// An unsupported final URL ends the request without changing history.
    pub fn commit(&mut self, request: &Request, final_url: Url) -> Result<(), NavigationError> {
        let target = self.take_pending(request)?;
        let url = validate(final_url)?;
        if let Some(i) = target {
            self.history[i] = url;
            self.cursor = i;
        } else {
            self.history.truncate(self.cursor + 1);
            if self.history.len() == self.limit.get() {
                self.history.pop_front();
            }
            self.history.push_back(url);
            self.cursor = self.history.len() - 1;
        }
        Ok(())
    }
}
