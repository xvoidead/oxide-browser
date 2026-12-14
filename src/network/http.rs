use super::{Body, Error, Kind, Load, Network, State, cache, content};
use crate::Url;
use reqwest::{
    Client, StatusCode,
    header::{CONTENT_ENCODING, CONTENT_TYPE, LOCATION},
};
use std::{path::PathBuf, sync::Arc, time::Instant};
use tokio::io::AsyncWriteExt;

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

impl Network {
    /// Fetch arbitrary bytes on explicit user action. The caller chooses a safe
    /// destination. File transfers neither consult nor populate the page cache.
    pub fn download(&self, mut url: Url, destination: PathBuf, limit: usize) -> Load<u64> {
        let state = self.state.clone();
        self.submit(async move {
            let mut redirects = 0;
            let mut response = loop {
                if let Some(response) = state.hop(&mut url, false, limit, &mut redirects).await? {
                    break response;
                }
            };
            let (mut output, temporary, destination) = tokio::task::spawn_blocking(move || {
                let dir = destination.parent().ok_or(Error::Storage)?;
                std::fs::create_dir_all(dir).map_err(|_| Error::Storage)?;
                let file = tempfile::NamedTempFile::new_in(dir).map_err(|_| Error::Storage)?;
                let (handle, temporary) = file.into_parts();
                Ok((tokio::fs::File::from_std(handle), temporary, destination))
            })
            .await
            .map_err(|_| Error::Worker)??;
            let mut size = 0;
            while let Some(chunk) = response.chunk().await.map_err(transport)? {
                if chunk.len() > limit - size {
                    return Err(Error::TooLarge);
                }
                output.write_all(&chunk).await.map_err(|_| Error::Storage)?;
                size += chunk.len();
            }
            output.flush().await.map_err(|_| Error::Storage)?;
            drop(output);
            tokio::task::spawn_blocking(move || {
                temporary
                    .persist_noclobber(destination)
                    .map_err(|_| Error::Storage)
            })
            .await
            .map_err(|_| Error::Worker)??;
            Ok(size as u64)
        })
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
        let origin = url.origin();
        let limit = match kind {
            Kind::Page => self.limits.html_bytes,
            Kind::Stylesheet => self.limits.html_bytes.min(256 * 1024),
            Kind::Image => self.limits.image_bytes,
        };
        let mut redirects = 0;
        loop {
            check(&url)?;
            if kind != Kind::Page && url.origin() != origin {
                return Err(Error::BlockedUrl);
            }
            let key = &url[..url::Position::AfterQuery];
            if let Some(body) = self.cache.lock().await.lookup(key, kind, reload) {
                return Ok((url, body));
            }
            let Some(mut response) = self.hop(&mut url, reload, limit, &mut redirects).await?
            else {
                continue;
            };
            let headers = response.headers();
            let status = response.status();
            let key = &url[..url::Position::AfterQuery];
            let mime = headers
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse().ok())
                .ok_or(Error::MediaType)?;
            content::check_type(kind, &mime)?;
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

    async fn hop(
        &self,
        url: &mut Url,
        reload: bool,
        limit: usize,
        redirects: &mut usize,
    ) -> Result<Option<reqwest::Response>, Error> {
        check(url)?;
        let mut request = self.client().await?.get(url.clone());
        if reload {
            request = request.header("Cache-Control", "no-cache");
        }
        let response = request.send().await.map_err(transport)?;
        let status = response.status();
        if matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308) {
            if *redirects >= self.limits.redirects {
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
            *url = next;
            *redirects += 1;
            return Ok(None);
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
        if response.content_length().is_some_and(|n| n > limit as u64) {
            return Err(Error::TooLarge);
        }
        Ok(Some(response))
    }
}
