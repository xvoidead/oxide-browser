use oxide_browser::{Url, document::Document, render::Renderer};
use std::{fs, io::BufWriter};

fn main() {
    let path = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| r"C:\Windows\Fonts\arial.ttf".into());
    let font = fs::read(path).expect("Pass a path to a TrueType font");
    first_screen(&font);
    for (name, html) in [
        ("index", include_str!("pages/index.html")),
        ("next", include_str!("pages/next.html")),
    ] {
        let doc = Document::parse(
            Url::parse(if name == "index" {
                "https://local.test/index.html"
            } else {
                "https://local.test/pages/next.html"
            })
            .unwrap(),
            html,
        )
        .unwrap();
        let mut heights = Vec::new();
        for width in [152, 480] {
            let mut renderer = Renderer::new(&doc, width, &font).unwrap();
            let rgb = renderer.paint(112, 0).unwrap();
            assert!(rgb.as_chunks::<3>().0.iter().any(|p| p[2] > p[0]));
            heights.push(renderer.page.layout.height());
            let offset = renderer.page.layout.viewport(24, 12).scroll_offset() as usize;
            let start = offset * width as usize * 3;
            let crop = renderer.paint(24, 12).unwrap();
            assert!(crop.as_slice() == &rgb[start..start + crop.len()]);
            renderer.page.key(oxide_browser::interaction::Key::Tab);
            let focused = renderer.paint(112, 0).unwrap();
            assert_ne!(focused, rgb);
            for (suffix, frame) in [("", rgb), ("-focus", focused)] {
                let file = fs::File::create(format!("target/{name}-{width}{suffix}.png")).unwrap();
                let mut png = png::Encoder::new(BufWriter::new(file), width, 112);
                png.set_color(png::ColorType::Rgb);
                png.write_header()
                    .unwrap()
                    .write_image_data(&frame)
                    .unwrap();
            }
        }
        if name == "index" {
            assert!(heights[0] > heights[1]);
        }
    }
}

fn first_screen(font: &[u8]) {
    let doc = Document::parse(
        Url::parse("https://local.test/first-screen.html").unwrap(),
        include_str!("pages/first-screen.html"),
    )
    .unwrap();
    let mut heights = Vec::new();
    for width in [360, 760] {
        let r = Renderer::new(&doc, width, font).unwrap();
        let height = r.page.layout.height();
        heights.push(height);
        let full = r.paint(height, 0).unwrap();
        let top = r.page.layout.viewport(120, u32::MAX).scroll_offset();
        let crop = r.paint(120, top).unwrap();
        assert!(crop == full[(top * width * 3) as usize..]);
        let view = r.page.layout.viewport(120, top);
        let link = view.visible().find(|f| f.link.is_some()).unwrap();
        assert_eq!(
            r.page
                .link_at(120, top, link.x + 1, link.y - top + 1)
                .unwrap()
                .url
                .path(),
            "/next.html"
        );
        let file = fs::File::create(format!("target/first-screen-{width}.png")).unwrap();
        let mut png = png::Encoder::new(BufWriter::new(file), width, height);
        png.set_color(png::ColorType::Rgb);
        png.write_header().unwrap().write_image_data(&full).unwrap();
    }
    assert!(heights[0] > heights[1]);
}
