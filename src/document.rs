//! HTML documents parsed from decoded text, independently of tab history.

use crate::dom::{Dom, NodeRef};
use crate::{NavigationError, Url, validate};

pub struct Document {
    pub(crate) styles: crate::css::Styles,
    dom: Dom,
    title: String,
    url: Url,
    base_override: Option<Url>,
}

pub struct Link<'a> {
    pub element: NodeRef<'a>,
    pub url: Url,
}

fn resolve(base: &Url, href: &str) -> Result<Url, NavigationError> {
    validate(base.join(href).map_err(NavigationError::InvalidUrl)?)
}

impl Document {
    /// Use the final HTTP(S) URL after redirects. HTML errors are recovered
    /// by the parser. A rejected first base falls back to the document URL.
    pub fn parse(final_url: Url, source: &str) -> Result<Self, NavigationError> {
        let final_url = validate(final_url)?;
        let dom = Dom::parse(source);
        let title = dom
            .elements()
            .find(|e| e.html_name() == Some("title"))
            .map(|e| {
                e.text()
                    .collect::<String>()
                    .split_ascii_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let base_override = dom
            .elements()
            .filter(|e| e.html_name() == Some("base"))
            .find_map(|e| e.attr("href"))
            .and_then(|href| resolve(&final_url, href).ok());
        Ok(Self {
            styles: crate::css::Styles::new(&dom),
            dom,
            title,
            url: final_url,
            base_override,
        })
    }

    pub(crate) fn stylesheet_links(&self) -> Vec<(crate::dom::NodeId, Url)> {
        self.dom
            .elements()
            .filter(|n| {
                n.html_name() == Some("link")
                    && n.attr("disabled").is_none()
                    && crate::css::screen(*n)
            })
            .filter_map(|n| {
                let rel = n.attr("rel")?.split_ascii_whitespace();
                if !rel.clone().any(|r| r.eq_ignore_ascii_case("stylesheet"))
                    || rel.clone().any(|r| r.eq_ignore_ascii_case("alternate"))
                {
                    return None;
                }
                let href = n.attr("href")?.trim();
                if href.is_empty() {
                    return None;
                }
                let url = self.resolve_url(href).ok()?;
                (url.origin() == self.url.origin()).then_some((n.id(), url))
            })
            .take(8)
            .collect()
    }
    pub fn dom(&self) -> &Dom {
        &self.dom
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    /// Address stored in history, unaffected by HTML base elements.
    pub fn url(&self) -> &Url {
        &self.url
    }

    pub fn base_url(&self) -> &Url {
        self.base_override.as_ref().unwrap_or(&self.url)
    }

    pub fn resolve_url(&self, reference: &str) -> Result<Url, NavigationError> {
        resolve(self.base_url(), reference)
    }

    /// Navigable links in DOM order. Enumerate to assign per-document IDs.
    pub fn links(&self) -> impl Iterator<Item = Link<'_>> {
        self.dom
            .elements()
            .filter(|e| matches!(e.html_name(), Some("a" | "area")))
            .filter_map(|element| {
                let url = self.resolve_url(element.attr("href")?).ok()?;
                Some(Link { element, url })
            })
    }
}
