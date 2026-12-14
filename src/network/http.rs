use super::{Body, Error, Kind, State, cache, content};
use crate::Url;
use reqwest::{
    Client, StatusCode,
    header::{CONTENT_ENCODING, CONTENT_TYPE, LOCATION},
};
use std::{sync::Arc, time::Instant};

fn check(url: &Url) -> Result<(), Error> {
    if !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(Error::BlockedUrl);
    }
    Ok(())
}

fn transport(e: reqwest::Error) -> Error {
    if e.is_timeout() {
        Error::Timeout
    } else if e.is_connect() {
        Error::Connect
    } else if e.is_body() || e.is_decode() {
        Error::Body
    } else {
        Error::Transport
    }
}

impl State {
    async fn client(&self) -> Result<&Client, Error> {
        self.client
            .get_or_try_init(|| async {
                let timeout = self.limits.connect_timeout;
                let root = self.extra_root.clone();
                tokio::task::spawn_blocking(move || {
                    let mut builder = Client::builder()
                        .redirect(reqwest::redirect::Policy::none())
                        .no_proxy()
                        .referer(false)
                        .connect_timeout(timeout)
                        .user_agent(concat!("Oxide/", env!("CARGO_PKG_VERSION")));
                    if let Some(cert) = root {
                        builder = builder.tls_certs_only([cert]);
                    }
                    builder.build().map_err(|_| Error::Setup)
                })
                .await
                .map_err(|_| Error::Worker)?
            })
            .await
    }

    pub(super) async fn fetch(
        &self,
        mut url: Url,
        kind: Kind,
        reload: bool,
    ) -> Result<(Url, Body), Error> {
        let limit = match kind {
            Kind::Page => self.limits.html_bytes,
            Kind::Image => self.limits.image_bytes,
        };
        let mut redirects = 0;
        loop {
            check(&url)?;
            let key = &url[..url::Position::AfterQuery];
            if let Some(body) = self.cache.lock().await.lookup(key, kind, reload) {
                return Ok((url, body));
            }
            let mut request = self.client().await?.get(url.clone());
            if reload {
                request = request.header("Cache-Control", "no-cache");
            }
            let mut response = request.send().await.map_err(transport)?;
            let status = response.status();
            if matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308) {
                if redirects >= self.limits.redirects {
                    return Err(Error::RedirectLimit);
                }
                let location = response
                    .headers()
                    .get(LOCATION)
                    .and_then(|h| h.to_str().ok())
                    .filter(|s| !s.trim().is_empty())
                    .ok_or(Error::BadRedirect)?;
                let mut next = url.join(location).map_err(|_| Error::BadRedirect)?;
                check(&next)?;
                if url.scheme() == "https" && next.scheme() == "http" {
                    return Err(Error::BlockedUrl);
                }
                if next.fragment().is_none() {
                    next.set_fragment(url.fragment());
                }
                url = next;
                redirects += 1;
                continue;
            }
            if !status.is_success() || matches!(status.as_u16(), 204..=206) {
                return Err(Error::Status(status.as_u16()));
            }
            let headers = response.headers();
            if headers
                .get(CONTENT_ENCODING)
                .is_some_and(|v| !v.as_bytes().eq_ignore_ascii_case(b"identity"))
            {
                return Err(Error::ContentEncoding);
            }
            let mime = headers
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse().ok())
                .ok_or(Error::MediaType)?;
            content::check_type(kind, &mime)?;
            if response.content_length().is_some_and(|n| n > limit as u64) {
                return Err(Error::TooLarge);
            }
            let expires = cache::lifetime(headers).map(|ttl| Instant::now() + ttl);
            let mut data = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(transport)? {
                if chunk.len() > limit - data.len() {
                    return Err(Error::TooLarge);
                }
                data.extend_from_slice(&chunk);
            }
            if kind == Kind::Image {
                content::check_image(&mime, &data)?;
            }
            let body = Body {
                mime,
                bytes: Arc::from(data),
            };
            if status == StatusCode::OK
                && let Some(expires) = expires
            {
                self.cache.lock().await.store(
                    key,
                    kind,
                    body.clone(),
                    expires,
                    self.limits.cache_bytes,
                );
            }
            return Ok((url, body));
        }
    }
}
