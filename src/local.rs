//! In-memory HTML sources. No filesystem access or network fallback.
use crate::{Action, NavigationError, Request, Tab, Url, document::Document, validate};
use std::collections::HashMap;

#[derive(Debug, PartialEq, Eq)]
pub enum LocalError {
    Navigation(NavigationError),
    NotFound,
}

impl From<NavigationError> for LocalError {
    fn from(error: NavigationError) -> Self {
        Self::Navigation(error)
    }
}

#[derive(Default)]
pub struct LocalPages<'a> {
    sources: HashMap<Url, &'a str>,
}

fn resource_key(mut url: Url) -> Url {
    url.set_fragment(None);
    url
}

impl<'a> LocalPages<'a> {
    /// Register or replace one resource. Query strings distinguish resources.
    pub fn insert(&mut self, address: &str, html: &'a str) -> Result<(), NavigationError> {
        let url = validate(Url::parse(address).map_err(NavigationError::InvalidUrl)?)?;
        self.sources.insert(resource_key(url), html);
        Ok(())
    }

    /// Parse without borrowing the tab. The response can be sent from a worker.
    pub fn load(&self, request: Request) -> LocalResponse {
        let url = request.url();
        let result = self
            .sources
            .get(&resource_key(url.clone()))
            .ok_or(LocalError::NotFound)
            .and_then(|source| Document::parse(url.clone(), source).map_err(LocalError::from));
        LocalResponse { request, result }
    }

    /// Synchronous helper for offline examples. None means unavailable history.
    pub fn visit(&self, tab: &mut Tab, action: Action<'_>) -> Result<Option<Document>, LocalError> {
        tab.begin(action)?
            .map(|request| self.load(request).apply(tab))
            .transpose()
    }
}

/// Keep the request and its result together until the tab accepts the response.
pub struct LocalResponse {
    request: Request,
    result: Result<Document, LocalError>,
}

impl LocalResponse {
    pub fn apply(self, tab: &mut Tab) -> Result<Document, LocalError> {
        match self.result {
            Ok(document) => {
                tab.commit(&self.request, document.url().clone())?;
                Ok(document)
            }
            Err(error) => {
                tab.cancel(&self.request)?;
                Err(error)
            }
        }
    }
}
