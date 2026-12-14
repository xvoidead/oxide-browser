use oxide_browser::{Url, document::Document, render::Renderer};
use std::{fs, io::BufWriter};

fn main() {
    let path = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| r"C:\Windows\Fonts\arial.ttf".into());
    let font = fs::read(path).expect("Pass a path to a TrueType font");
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
        for width in [152, 480] {
            let mut renderer = Renderer::new(&doc, width, &font).unwrap();
            let rgb = renderer.paint(112, 0).unwrap();
            assert!(rgb.as_chunks::<3>().0.iter().any(|p| p[2] > p[0]));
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
    }
}
