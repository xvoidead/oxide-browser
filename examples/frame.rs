//! One local HTML file to one RGB frame, for comparisons with headless engines.
use oxide_browser::{Url, document::Document, render::Renderer};
use std::{fs, io::BufWriter};

fn main() {
    let html = fs::read_to_string("examples/pages/index.html").unwrap();
    let font = fs::read(
        std::env::args_os()
            .nth(1)
            .unwrap_or_else(|| r"C:\Windows\Fonts\arial.ttf".into()),
    )
    .unwrap();
    let doc = Document::parse(Url::parse("https://local.test/index.html").unwrap(), &html).unwrap();
    let renderer = Renderer::new(&doc, 480, &font).unwrap();
    let pixels = renderer.paint(112, 0).unwrap();
    let out = BufWriter::new(fs::File::create("target/oxide-frame.png").unwrap());
    let mut enc = png::Encoder::new(out, 480, 112);
    enc.set_color(png::ColorType::Rgb);
    enc.write_header()
        .unwrap()
        .write_image_data(&pixels)
        .unwrap();
}
