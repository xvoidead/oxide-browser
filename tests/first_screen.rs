use egui::{FontDefinitions, FontFamily};
use oxide_browser::{Url, document::Document, render::Renderer};

#[test]
fn first_screen_reference_pixels() {
    let fonts = FontDefinitions::default();
    let sources = || {
        fonts.families[&FontFamily::Proportional]
            .iter()
            .chain(fonts.families[&FontFamily::Monospace].first())
            .map(|name| fonts.font_data[name].font.as_ref())
    };
    let doc = Document::parse(
        Url::parse("https://local.test/first-screen.html").unwrap(),
        include_str!("../examples/pages/first-screen.html"),
    )
    .unwrap();
    for width in [360, 760] {
        let r = Renderer::with_fonts(&doc, width, sources(), |_| None).unwrap();
        let h = r.page.layout.height();
        let pixels = r.paint(h, 0).unwrap();
        let path = format!("tests/snapshots/first-screen-{width}.png");
        if std::env::var_os("OXIDE_UPDATE_SNAPSHOTS").is_some() {
            image::save_buffer(&path, &pixels, width, h, image::ColorType::Rgb8).unwrap();
        }
        let reference = image::open(path).unwrap().to_rgb8();
        assert_eq!(reference.dimensions(), (width, h));
        // Ignore one level of rounding at anti-aliased edges.
        let mismatches = reference
            .as_raw()
            .iter()
            .zip(&pixels)
            .filter(|(a, b)| a.abs_diff(**b) > 1)
            .count();
        assert_eq!(mismatches, 0, "width {width}");
        let offset = r.page.layout.viewport(96, u32::MAX).scroll_offset();
        let slice = r.paint(96, offset).unwrap();
        assert!(pixels[(offset * width * 3) as usize..] == slice);
    }
}
