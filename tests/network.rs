use oxide_browser::{
    Action, NavigationError, Tab, Url,
    document::Document,
    network::{self, Error, Limits, Network, PageLoad},
};
use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const GIF: &[u8] =
    b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff,\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0;";

struct Server {
    address: String,
    hits: Arc<AtomicUsize>,
}

impl Server {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let hits = Arc::new(AtomicUsize::new(0));
        let count = Arc::downgrade(&hits);
        thread::spawn(move || {
            for incoming in listener.incoming() {
                let Some(hits) = count.upgrade() else { break };
                let mut stream = incoming.unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut reader = BufReader::new(&stream);
                let mut first = String::new();
                if reader.read_line(&mut first).unwrap_or_default() == 0 {
                    continue;
                }
                let path = first.split_whitespace().nth(1).unwrap();
                for line in reader.lines() {
                    if line.unwrap_or_default().is_empty() {
                        break;
                    }
                }
                hits.fetch_add(1, Ordering::SeqCst);
                let (status, headers, body): (_, _, &[u8]) = match path {
                    "/styled"=>("200 OK","Content-Type: text/html",br#"<style>p{color:red}</style><link rel=stylesheet href=/a.css><style>i{color:green}</style><link rel=stylesheet media=print href=/print.css><link rel=stylesheet href=https://example.invalid/x><link rel=stylesheet href=/bad.css><link rel=stylesheet href=/away.css><p>one<i>two</i></p>"#),
                    "/a.css"=>("200 OK","Content-Type: text/css",b"p,i {color:blue}"),
                    "/bad.css"=>("200 OK","Content-Type: text/plain",b"p{display:none}"),
                    "/away.css"=>("302 Found","Location: https://example.invalid/x",b""),
                    "/gzip" => ("200 OK", "Content-Type: text/html\r\nContent-Encoding: gzip",
                        b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x00\x0a\x4b\x4c\x1c\x05\x89\x23\x18\x00\x00\x51\x70\x51\xf9\x00\x02\x00\x00"),
                    "/go" => ("302 Found", "Location: dir/page", b""),
                    "/loop" => ("307 Temporary Redirect", "Location: /loop", b""),
                    "/blocked" => ("301 Moved", "Location: file:///bad", b""),
                    "/credentials" => ("302 Found", "Location: https://user:pass@local.test/", b""),
                    "/missing" => ("302 Found", "X-Test: none", b""),
                    "/dir/page" => ("200 OK", "Content-Type: text/html; charset=windows-1251", b"<title>\xcf\xf0\xe8\xe2\xe5\xf2</title><base href='../assets/'><img src='p.gif'><img src='data:,x'><img src=''>"),
                    "/meta" => ("200 OK", "Content-Type: text/html", b"<meta charset=windows-1251><title>\xdf</title>"),
                    "/bom" => ("200 OK", "Content-Type: text/html; charset=windows-1251", b"\xef\xbb\xbf<title>\xc3\xa9</title>"),
                    "/assets/p.gif" => ("200 OK", "Content-Type: image/gif\r\nCache-Control: max-age=60", GIF),
                    "/fake" => ("200 OK", "Content-Type: image/png", b"wrong"),
                    "/cache" | "/other" => ("200 OK", "Content-Type: text/html\r\nCache-Control: public, max-age=300", b"ok"),
                    "/old" => ("200 OK", "Content-Type: text/html\r\nCache-Control: max-age=60\r\nDate: Sun, 06 Nov 1994 08:49:37 GMT", b"ok"),
                    "/expired" => ("200 OK", "Content-Type: text/html\r\nCache-Control: max-age=42\r\nAge: 42", b"ok"),
                    "/private" => ("200 OK", "Content-Type: text/html\r\nCache-Control: max-age=300\r\nCache-Control: no-store", b"ok"),
                    "/large" => ("200 OK", "Content-Type: text/html\r\nContent-Length: 10000", b""),
                    "/short" => ("200 OK", "Content-Type: text/html\r\nContent-Length: 12", b"abc"),
                    "/chunk" => ("200 OK", "Content-Type: text/html\r\nTransfer-Encoding: chunked", b"3\r\nabc\r\n3\r\ndef\r\n0\r\n\r\n"),
                    "/slow" => {
                        thread::spawn(move || {
                            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 4\r\n\r\nx");
                            thread::sleep(Duration::from_secs(3));
                        });
                        continue;
                    }
                    _ => ("404 Not Found", "Content-Type: text/html", b"not found"),
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nConnection: close\r\n{headers}\r\n\r\n"
                );
                let _ = stream.write_all(body);
            }
        });
        Self { address, hits }
    }

    fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.address)
    }
    fn count(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // Wake accept; closing the stream also unblocks read_line.
        self.hits = Arc::default();
        let _ = TcpStream::connect(&self.address);
    }
}

fn wait<T>(mut poll: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(8);
    loop {
        if let Some(result) = poll() {
            return result;
        }
        assert!(Instant::now() < end, "worker did not finish");
        thread::sleep(Duration::from_millis(2));
    }
}

fn setup() -> (Server, Network, Tab) {
    (
        Server::new(),
        Network::new(Limits::default()).unwrap(),
        Tab::new(10.try_into().unwrap()),
    )
}

fn start(net: &Network, tab: &mut Tab, url: &str) -> PageLoad {
    net.page(tab.begin(Action::Open(url)).unwrap().unwrap())
}

fn visit(net: &Network, tab: &mut Tab, url: &str) -> Result<Document, Error> {
    let mut load = start(net, tab, url);
    wait(|| load.poll(tab))
}

#[test]
fn redirect_charset_base_and_image_cache() {
    let (server, net, mut tab) = setup();
    let doc = visit(&net, &mut tab, &server.url("/go#title")).unwrap();
    assert_eq!(doc.title(), "Привет");
    assert_eq!(doc.url().path(), "/dir/page");
    assert_eq!(doc.url().fragment(), Some("title"));
    assert_eq!(tab.current(), Some(doc.url()));
    let images: Vec<_> = network::images(&doc).collect();
    assert_eq!(images.len(), 1);
    for _ in 0..2 {
        let mut load = net.image(images[0].clone());
        let img = wait(|| load.poll()).unwrap();
        assert_eq!(img.url.path(), "/assets/p.gif");
        assert_eq!(img.bytes.as_ref(), GIF);
    }
    assert_eq!(server.count(), 3);
    assert_eq!(
        visit(&net, &mut tab, &server.url("/meta")).unwrap().title(),
        "Я"
    );
    assert_eq!(
        visit(&net, &mut tab, &server.url("/bom")).unwrap().title(),
        "é"
    );
}

#[test]
fn errors_preserve_history() {
    let (server, net, mut tab) = setup();
    let doc = visit(&net, &mut tab, &server.url("/cache")).unwrap();
    for (path, error) in [
        ("/404", Error::Status(404)),
        ("/blocked", Error::BlockedUrl),
        ("/credentials", Error::BlockedUrl),
        ("/missing", Error::BadRedirect),
        ("/short", Error::Body),
        ("/fake", Error::MediaType),
        ("/loop", Error::RedirectLimit),
    ] {
        assert_eq!(
            visit(&net, &mut tab, &server.url(path)).err(),
            Some(error),
            "{path}"
        );
        assert_eq!(tab.current(), Some(doc.url()));
    }
    assert!(tab.begin(Action::Back).unwrap().is_none());
    let mut fake = net.image(Url::parse(&server.url("/fake")).unwrap());
    assert_eq!(wait(|| fake.poll()).err(), Some(Error::InvalidImage));
}

#[test]
fn fresh_cache_reload_and_uncacheable_responses() {
    let (server, net, mut tab) = setup();
    for path in ["/cache#a", "/cache#b"] {
        let doc = visit(&net, &mut tab, &server.url(path)).unwrap();
        assert_eq!(doc.url().as_str(), server.url(path));
    }
    assert_eq!(server.count(), 1);
    let mut reload = net.reload(tab.begin(Action::Reload).unwrap().unwrap());
    wait(|| reload.poll(&mut tab)).unwrap();
    assert_eq!(server.count(), 2);
    for path in ["/private", "/expired", "/old"] {
        for _ in 0..2 {
            visit(&net, &mut tab, &server.url(path)).unwrap();
        }
    }
    assert_eq!(server.count(), 8);
}

#[test]
fn limits_and_cancellation() {
    let server = Server::new();
    let mut tab = Tab::new(4.try_into().unwrap());
    let net = Network::new(Limits {
        html_bytes: 5,
        image_bytes: 8,
        timeout: Duration::from_millis(800),
        ..Limits::default()
    })
    .unwrap();
    for path in ["/large", "/chunk"] {
        assert_eq!(
            visit(&net, &mut tab, &server.url(path)).err(),
            Some(Error::TooLarge)
        );
    }
    let mut image = net.image(Url::parse(&server.url("/assets/p.gif")).unwrap());
    assert_eq!(wait(|| image.poll()).err(), Some(Error::TooLarge));
    let slow = start(&net, &mut tab, &server.url("/slow"));
    wait(|| (server.count() == 4).then_some(()));
    slow.cancel(&mut tab).unwrap();
    assert!(tab.current().is_none());
    assert_eq!(
        visit(&net, &mut tab, &server.url("/slow")).err(),
        Some(Error::Timeout)
    );
    assert!(tab.current().is_none());
}

#[test]
fn stale_success_and_failure_do_not_replace_new_navigation() {
    let (server, net, mut tab) = setup();
    let mut stale = start(&net, &mut tab, &server.url("/cache"));
    let mut failure = start(&net, &mut tab, &server.url("/404"));
    let mut active = start(&net, &mut tab, &server.url("/meta"));
    for load in [&mut stale, &mut failure] {
        assert_eq!(
            wait(|| load.poll(&mut tab)).err(),
            Some(Error::Navigation(NavigationError::StaleRequest))
        );
    }
    assert_eq!(wait(|| active.poll(&mut tab)).unwrap().title(), "Я");
    assert!(active.poll(&mut tab).is_none());
}

#[test]
fn gzip_limit_applies_after_decompression() {
    let (server, net, mut tab) = setup();
    let url = server.url("/gzip");
    let page = visit(&net, &mut tab, &url).unwrap();
    assert_eq!(
        page.dom().body().unwrap().text().collect::<String>(),
        "a".repeat(512)
    );
    let small = Network::new(Limits {
        html_bytes: 64,
        ..Limits::default()
    })
    .unwrap();
    assert_eq!(visit(&small, &mut tab, &url).err(), Some(Error::TooLarge));
}

#[test]
fn cache_evicts_old_entries_and_isolates_profiles() {
    let (server, other_profile, mut tab) = setup();
    let net = Network::new(Limits {
        cache_bytes: server.url("/cache").len() + 2,
        ..Limits::default()
    })
    .unwrap();
    for path in ["/cache", "/cache", "/other", "/cache"] {
        visit(&net, &mut tab, &server.url(path)).unwrap();
    }
    assert_eq!(server.count(), 3);
    visit(&other_profile, &mut tab, &server.url("/cache")).unwrap();
    assert_eq!(server.count(), 4);
}

#[test]
fn busy_and_cancelled_jobs_do_not_affect_other_tabs() {
    let server = Server::new();
    let net = Network::new(Limits {
        concurrent: 1,
        ..Limits::default()
    })
    .unwrap();
    let mut first = Tab::new(1.try_into().unwrap());
    let mut second = Tab::new(1.try_into().unwrap());
    let slow = start(&net, &mut first, &server.url("/slow"));
    wait(|| (server.count() == 1).then_some(()));
    assert_eq!(
        visit(&net, &mut second, &server.url("/cache")).err(),
        Some(Error::Busy)
    );
    slow.cancel(&mut first).unwrap();
    assert!(first.current().is_none());
    assert!(second.current().is_none());
    assert_eq!(server.count(), 1);
}

#[test]
fn download_is_bounded_and_never_overwrites_files() {
    let (server, net, _) = setup();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("result.gif");
    let url = Url::parse(&server.url("/assets/p.gif")).unwrap();
    let mut short = net.download(url.clone(), path.clone(), 4);
    assert_eq!(wait(|| short.poll()), Err(Error::TooLarge));
    assert!(!path.exists());
    let mut file = net.download(url.clone(), path.clone(), 1024);
    assert_eq!(wait(|| file.poll()), Ok(GIF.len() as u64));
    assert_eq!(std::fs::read(&path).unwrap(), GIF);
    let mut duplicate = net.download(url, path, 1024);
    assert_eq!(wait(|| duplicate.poll()), Err(Error::Storage));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn preview_decodes_gif_off_thread() {
    let server = Server::new();
    let net = Network::new(Limits::default()).unwrap();
    let mut load = net.preview(Url::parse(&server.url("/assets/p.gif")).unwrap());
    assert_eq!(wait(|| load.poll()).unwrap().dimensions(), (1, 1));
}

#[test]
fn sheets_respect_source_order_mime_media_and_origin() {
    let (server, net, mut tab) = setup();
    let doc = visit(&net, &mut tab, &server.url("/styled")).unwrap();
    let page = oxide_browser::render::Page::flow(&doc, 320, |_| 8).unwrap();
    let view = page.layout.viewport(200, 0);
    assert_eq!(
        view.visible().map(|f| f.color).collect::<Vec<_>>(),
        [Some([0, 0, 255]), Some([0, 128, 0])]
    );
    assert_eq!(server.hits.load(Ordering::SeqCst), 4);
}
