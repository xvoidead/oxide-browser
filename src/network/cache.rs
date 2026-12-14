//! Conservative private memory cache. Only explicit freshness is reusable.
use super::{Body, Kind};
use reqwest::header::{AGE, CACHE_CONTROL, DATE, HeaderMap, SET_COOKIE, VARY};
use std::{
    collections::VecDeque,
    time::{Duration, Instant, SystemTime},
};

struct Entry {
    key: String,
    kind: Kind,
    body: Body,
    expires: Instant,
}

#[derive(Default)]
pub(super) struct Cache {
    entries: VecDeque<Entry>,
    bytes: usize,
}

pub(super) fn lifetime(headers: &HeaderMap) -> Option<Duration> {
    if headers.contains_key(VARY) || headers.contains_key(SET_COOKIE) {
        return None;
    }
    let mut seconds = None;
    for value in headers.get_all(CACHE_CONTROL) {
        for directive in value.to_str().ok()?.split(',') {
            let (name, value) = directive
                .trim()
                .split_once('=')
                .unwrap_or((directive.trim(), ""));
            match name.trim().to_ascii_lowercase().as_str() {
                "no-store" | "no-cache" => return None,
                "max-age" if seconds.is_none() => {
                    seconds = Some(value.trim().trim_matches('"').parse::<u64>().ok()?)
                }
                "max-age" => return None,
                _ => {}
            }
        }
    }
    let age = match headers.get(AGE) {
        Some(age) => age.to_str().ok()?.parse::<u64>().ok()?,
        None => 0,
    };
    let apparent_age = match headers.get(DATE) {
        Some(date) => SystemTime::now()
            .duration_since(httpdate::parse_http_date(date.to_str().ok()?).ok()?)
            .unwrap_or_default()
            .as_secs(),
        None => 0,
    };
    let remaining = seconds?.checked_sub(age.max(apparent_age))?.min(86400);
    (remaining > 0).then(|| Duration::from_secs(remaining))
}

impl Cache {
    fn remove(&mut self, key: &str, kind: Kind) -> Option<Entry> {
        let i = self
            .entries
            .iter()
            .position(|e| e.key == key && e.kind == kind)?;
        let entry = self.entries.remove(i)?;
        self.bytes -= entry.body.bytes.len() + entry.key.len();
        Some(entry)
    }

    pub fn lookup(&mut self, key: &str, kind: Kind, reload: bool) -> Option<Body> {
        let entry = self.remove(key, kind)?;
        if reload || entry.expires <= Instant::now() {
            return None;
        }
        let body = entry.body.clone();
        self.bytes += entry.body.bytes.len() + entry.key.len();
        self.entries.push_back(entry);
        Some(body)
    }

    pub fn store(&mut self, key: &str, kind: Kind, body: Body, expires: Instant, budget: usize) {
        let size = key.len() + body.bytes.len();
        if size > budget || expires <= Instant::now() {
            return;
        }
        self.remove(key, kind);
        while self.bytes > budget - size || self.entries.len() >= 128 {
            let Some(old) = self.entries.pop_front() else {
                break;
            };
            self.bytes -= old.body.bytes.len() + old.key.len();
        }
        self.bytes += size;
        self.entries.push_back(Entry {
            key: key.to_owned(),
            kind,
            body,
            expires,
        });
    }
}
