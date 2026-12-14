use super::{Error, Limits, Network};
use crate::{Action, Tab, document::Document};
use rustls::{ServerConfig, ServerConnection, StreamOwned, pki_types::PrivatePkcs8KeyDer};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

fn request(trusted: bool, response: &'static [u8]) -> Result<Document, Error> {
    let identity = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let cert = identity.cert.der().clone();
    let key = PrivatePkcs8KeyDer::from(identity.signing_key.serialize_der());
    let root = trusted.then(|| reqwest::Certificate::from_der(&cert).unwrap());
    let config = ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(vec![cert], key.into())
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("https://{}/", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        let (socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let connection = ServerConnection::new(Arc::new(config)).unwrap();
        let mut stream = StreamOwned::new(connection, socket);
        for line in BufReader::new(&mut stream).lines() {
            match line {
                Ok(s) if s.is_empty() => break,
                Ok(_) => continue,
                Err(_) if !trusted => return,
                Err(e) => panic!("{e}"),
            }
        }
        if trusted {
            stream.write_all(response).unwrap();
            stream.flush().unwrap();
        }
    });
    let net = Network::build(Limits::default(), root).unwrap();
    let mut tab = Tab::new(2.try_into().unwrap());
    let mut load = net.page(tab.begin(Action::Open(&url)).unwrap().unwrap());
    let start = Instant::now();
    loop {
        if let Some(result) = load.poll(&mut tab) {
            assert_eq!(tab.current().is_some(), result.is_ok());
            server.join().unwrap();
            return result;
        }
        assert!(start.elapsed() < Duration::from_secs(8));
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn tls_verifies_certificates_and_rejects_downgrades() {
    let ok=b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 17\r\n\r\n<title>OK</title>";
    assert_eq!(request(true, ok).unwrap().title(), "OK");
    assert_eq!(request(false, ok).err(), Some(Error::Connect));
    let redirect =
        b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1/\r\nContent-Length: 0\r\n\r\n";
    assert_eq!(request(true, redirect).err(), Some(Error::BlockedUrl));
}
