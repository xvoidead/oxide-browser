//! Run with cargo run --release --example flow_memory.
use oxide_browser::{Url, document::Document, render::Page};

fn main() {
    let mode = std::env::args().nth(1);
    let html = match mode.as_deref() {
        Some(mode @ ("grid" | "flex")) => {
            let cell = format!("<div>{}</div>", "word ".repeat(5000));
            format!(
                "<style>main{{display:{mode};grid-template-columns:repeat(4,1fr);flex-wrap:wrap}}div{{flex:0 0 25%}}</style><main>{}</main>",
                cell.repeat(100)
            )
        }
        _ => format!("<p>{}</p>", "word ".repeat(500_000)),
    };
    let doc = Document::parse(Url::parse("https://local.test/").unwrap(), &html).unwrap();
    drop(html);
    let page = Page::flow(&doc, 800, |s| s.len() as u32 * 8).unwrap();
    if matches!(mode.as_deref(), Some("grid" | "flex")) {
        assert!(!page.layout.boxes.is_empty());
    }
    println!("height={}", page.layout.height());
    assert_eq!(
        page.layout
            .viewport(page.layout.height(), 0)
            .visible()
            .count(),
        500_000
    );
    // Leave time for the external working set sampler before freeing the layout.
    std::thread::sleep(std::time::Duration::from_millis(150));
    std::hint::black_box(&page);
}
