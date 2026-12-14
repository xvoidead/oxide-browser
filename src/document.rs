//! HTML documents parsed from decoded text, independently of tab history.

use crate::dom::{Dom, NodeRef};
use crate::{NavigationError, Url, validate};

pub struct Document {
    dom: Dom,
    title: String,
    base_url: Url,
}

pub struct Link<'a> {
    pub element: NodeRef<'a>,
    pub url: Url,
}

fn resolve(base: &Url, href: &str) -> Option<Url> {
    validate(base.join(href).ok()?).ok()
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
        let base_url = dom
            .elements()
            .filter(|e| e.html_name() == Some("base"))
            .find_map(|e| e.attr("href"))
            .and_then(|href| resolve(&final_url, href))
            .unwrap_or(final_url);
        Ok(Self {
            dom,
            title,
            base_url,
        })
    }

    pub fn dom(&self) -> &Dom {
        &self.dom
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn base_url(&self) -> &Url {
        &self.base_url
    }

    /// Navigable links in DOM order. Enumerate to assign per-document IDs.
    pub fn links(&self) -> impl Iterator<Item = Link<'_>> {
        self.dom
            .elements()
            .filter(|e| matches!(e.html_name(), Some("a" | "area")))
            .filter_map(|element| {
                let url = resolve(&self.base_url, element.attr("href")?)?;
                Some(Link { element, url })
            })
    }
}
