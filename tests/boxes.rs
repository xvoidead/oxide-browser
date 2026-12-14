use oxide_browser::{Url, document::Document, render::Page};
fn doc(s: &str) -> Document {
    Document::parse(Url::parse("https://local.test/").unwrap(), s).unwrap()
}
fn page(d: &Document, w: u32) -> Page<'_> {
    Page::flow(d, w, |s| s.len() as u32 * 8).unwrap()
}
fn coords(p: &Page<'_>) -> Vec<(u32, u32)> {
    p.layout
        .viewport(2000, 0)
        .visible()
        .map(|f| (f.x, f.y))
        .collect()
}

#[test]
fn border_box_and_background_clip() {
    let d = doc(
        "<style>#a{width:100px;height:60px;margin:10px auto;padding:4px 8px;box-sizing:border-box;border:2px solid #123;background-color:#fee}</style><div id=a>hi</div>",
    );
    let p = page(&d, 200);
    assert_eq!(coords(&p), [(60, 16)]);
    let b = p
        .layout
        .boxes
        .iter()
        .find(|b| b.background.is_some())
        .unwrap();
    assert_eq!((b.x, b.y, b.width, b.height), (50, 10, 100, 60));
    let mut fills = vec![];
    p.layout
        .viewport(20, 12)
        .paint_boxes(|x, y, w, h, c| fills.push((x, y, w, h, c)));
    assert!(fills.contains(&(50, 0, 100, 20, [255, 238, 238])));
    assert!(fills.contains(&(50, 0, 2, 20, [17, 34, 51])));
}
#[test]
fn flex_grow_wrap_and_reverse() {
    let d = doc(
        "<div style='display:flex;gap:10px'><div style='flex:1'>a</div><div style='flex:2'>b</div></div>",
    );
    assert_eq!(coords(&page(&d, 310)), [(0, 0), (110, 0)]);
    let d = doc(
        "<style>main{display:flex;flex-flow:row-reverse wrap;gap:8px}mainitem{width:80px}</style><main><mainitem>a</mainitem><mainitem>b</mainitem><mainitem>c</mainitem></main>",
    );
    assert_eq!(coords(&page(&d, 180)), [(100, 0), (12, 0), (100, 32)]);
}
#[test]
fn grid_spans_links_and_scroll() {
    let d = doc(
        "<main style='display:grid;grid-template-columns:repeat(2, minmax(0, 1fr));gap:10px;grid-auto-rows:40px'><div style='grid-column:span 2'>top</div><div>left</div><a href='/right'>right</a></main>",
    );
    let p = page(&d, 210);
    assert_eq!(coords(&p), [(0, 0), (0, 50), (110, 50)]);
    assert_eq!(p.link_at(40, 50, 112, 4).unwrap().url.path(), "/right");
    assert!(p.link_at(40, 50, 102, 4).is_none());
    assert_eq!(coords(&page(&d, 310))[2], (160, 50));
}
#[test]
fn nested_grid_flex_and_cascade() {
    let d = doc(
        "<style>.box{display:grid;grid-template-columns:25% 1fr}#row{display:flex;justify-content:space-between;padding:5px!important}</style><div class=box><span>one</span><div id=row style='padding:2px'><span>a</span><span>b</span></div></div>",
    );
    assert_eq!(coords(&page(&d, 200)), [(0, 0), (55, 5), (187, 5)]);
}
#[test]
fn rejects_unbounded_tracks_and_deep_boxes() {
    let d = doc(
        "<main style='display:grid;grid-template-columns:repeat(999999999,1fr)'><div style='grid-column:span 65535'>ok</div></main>",
    );
    assert_eq!(coords(&page(&d, 200)), [(0, 0)]);
    let d = doc(&format!(
        "<main style='display:flex'>{}ok",
        "<div>".repeat(1000)
    ));
    assert!(page(&d, 200).layout.boxes.is_empty());
}
#[test]
fn parallel_images_keep_separate_identity() {
    let d = doc(
        "<main style='display:grid;grid-template-columns:50px 50px'><img src=a><img src=b></main>",
    );
    let p = Page::flow_with_images(&d, 100, |_| 8, |_| Some([50, 20])).unwrap();
    assert_ne!(p.image_at(0, 0).unwrap(), p.image_at(50, 0).unwrap());
}

#[test]
fn repeated_tracks_and_inter_element_whitespace() {
    let d = doc(
        "<main style='display:grid;grid-template-columns:repeat(2, 20px 30px)'><div>a</div>\n<div>b</div>\n<div>c</div>\n<div>d</div></main>",
    );
    assert_eq!(coords(&page(&d, 100)), [(0, 0), (20, 0), (50, 0), (70, 0)]);
}

#[test]
fn flex_order_and_cross_axis() {
    let d = doc(
        "<main style='display:flex;align-items:center;justify-content:space-between;height:80px'><div style='order:2'>a</div><div style='order:1'>b</div></main>",
    );
    let p = page(&d, 100);
    let view = p.layout.viewport(100, 0);
    assert_eq!(
        view.visible()
            .map(|f| (f.text, f.x, f.y))
            .collect::<Vec<_>>(),
        [("b", 0, 28), ("a", 92, 28)]
    );
}

#[test]
fn nested_grid_at_depth_limit() {
    let d = doc(&format!("{}ok", "<div style='display:grid'>".repeat(12)));
    let p = page(&d, 100);
    assert!(!p.layout.boxes.is_empty());
    assert_eq!(coords(&p), [(0, 0)]);
}

#[test]
fn raster_matches_scroll_at_two_widths() {
    use egui::{FontDefinitions, FontFamily};
    use oxide_browser::render::Renderer;
    let fonts = FontDefinitions::default();
    let font = &fonts.font_data[&fonts.families[&FontFamily::Proportional][0]].font;
    let d = doc(include_str!("../examples/pages/boxes.html"));
    for width in [400, 720] {
        let r = Renderer::new(&d, width, font).unwrap();
        let height = r.page.layout.height();
        let wide = r
            .page
            .layout
            .boxes
            .iter()
            .find(|b| b.background == Some([112, 56, 31]))
            .unwrap();
        let bottom = r
            .page
            .layout
            .viewport(height, 0)
            .visible()
            .find(|f| f.text == "две.")
            .map(|f| f.y + f.height)
            .unwrap();
        assert!(bottom + 19 <= wide.y as u32 + wide.height);
        let whole = r.paint(height, 0).unwrap();
        let crop = r.paint(90, 60).unwrap();
        let offset = (width * 3 * 60) as usize;
        assert!(crop == whole[offset..offset + crop.len()]);
        assert!(whole.as_chunks::<3>().0.contains(&[112, 56, 31]));
        if std::env::var_os("OXIDE_PREVIEW").is_some() {
            let file = std::fs::File::create(format!("target/oxide-boxes-{width}.png")).unwrap();
            let mut png = png::Encoder::new(file, width, height);
            png.set_color(png::ColorType::Rgb);
            png.write_header()
                .unwrap()
                .write_image_data(&whole)
                .unwrap();
        }
    }
}
