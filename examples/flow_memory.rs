//! Run with cargo run --release --example flow_memory.
use oxide_browser::{Url, document::Document, render::Page};

fn main() {
    let html = format!("<p>{}</p>", "word ".repeat(500_000));
    let doc = Document::parse(Url::parse("https://local.test/").unwrap(), &html).unwrap();
    drop(html);
    let page = Page::flow(&doc, 800, |s| s.len() as u32 * 8).unwrap();
    println!("height={}", page.layout.height());
    assert_eq!(
        page.layout
            .viewport(page.layout.height(), 0)
            .visible()
            .count(),
        500_000
    );
}
