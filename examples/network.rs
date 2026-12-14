//! Run with an explicit URL. Only fetch an image from the same origin.
use oxide_browser::{
    Action, Tab,
    network::{self, Error, Limits, Network},
};
use std::{thread, time::Duration};

fn main() -> Result<(), Error> {
    let Some(address) = std::env::args().nth(1) else {
        eprintln!("cargo run --example network -- <URL>");
        return Ok(());
    };
    let network = Network::new(Limits::default())?;
    let mut tab = Tab::new(10.try_into().unwrap());
    let Some(request) = tab
        .begin(Action::Open(&address))
        .map_err(Error::Navigation)?
    else {
        return Ok(());
    };
    let mut page = network.page(request);
    let doc = wait(|| page.poll(&mut tab))?;
    println!(
        "Элементов DOM — {}, ссылок — {}",
        doc.dom().elements().count(),
        doc.links().count()
    );
    let origin = doc.url().origin();
    if let Some(url) = network::images(&doc).find(|u| u.origin() == origin) {
        let mut load = network.image(url);
        let image = wait(|| load.poll())?;
        println!(
            "Изображение {} — {} байт",
            image.media_type,
            image.bytes.len()
        );
    }
    Ok(())
}

// Only the CLI sleeps. A window would call poll from its event loop.
fn wait<T>(mut poll: impl FnMut() -> Option<T>) -> T {
    loop {
        if let Some(value) = poll() {
            return value;
        }
        thread::sleep(Duration::from_millis(10));
    }
}
