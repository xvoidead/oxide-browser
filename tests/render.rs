use oxide_browser::{
    Url,
    document::Document,
    render::{Page, RenderError, Renderer},
};
fn parse(html: &str) -> Document {
    Document::parse(Url::parse("https://local.test/index.html").unwrap(), html).unwrap()
}

#[test]
fn visible_text_and_link_identity() {
    let doc = parse(
        "<title>Skip</title><base href='/dir/'><div hidden><a href='x'>X</a></div><script>skip</script><style>skip</style><p>До <a href='next'><span>текста</span></a>!<br>После</p><a href='javascript:void(0)'>нет</a>",
    );
    let page = Page::flow(&doc, 200, |s| s.chars().count() as u32 * 5).unwrap();
    let view = page.layout.viewport(200, 0);
    let fs: Vec<_> = view.visible().collect();
    assert_eq!(
        fs.iter().map(|f| f.text).collect::<Vec<_>>(),
        ["До", "текста", "!", "После", "нет"]
    );
    assert_eq!(fs[1].link, Some(1));
    assert_eq!(fs[2].x, fs[1].x + fs[1].width);
    assert!(fs[3].y > fs[2].y);
    assert_eq!(fs[4].link, None);
    assert_eq!(
        page.link_at(24, 8, 23, 0).unwrap().url.as_str(),
        "https://local.test/dir/next"
    );
}

#[test]
fn local_page_reflows_and_scrolls() {
    let doc = parse(include_str!("../examples/pages/index.html"));
    let narrow = Page::flow(&doc, 90, |s| s.chars().count() as u32 * 9).unwrap();
    let wide = Page::flow(&doc, 600, |s| s.chars().count() as u32 * 9).unwrap();
    assert!(narrow.layout.height() > wide.layout.height());
    assert_eq!(
        narrow.link_at(24, 999, 9, 1).unwrap().url.path(),
        "/pages/next.html"
    );
    assert!(matches!(
        Renderer::new(&doc, 90, &[]),
        Err(RenderError::InvalidFont)
    ));
}

#[test]
fn cascade_inherits_and_hides_links() {
    use oxide_browser::interaction::Key;
    let d = parse(
        "<style>/* rules */p {color:blue} .x{color:#abc} #id{color:red!important} .hide {display:none} span {display:block}</style><p class=x>one<span>two</span></p><p id=id style='color:green'>three</p><a class=hide href=a>skip</a><a href=b>next</a>",
    );
    let mut page = Page::flow(&d, 500, |_| 8).unwrap();
    {
        let v = page.layout.viewport(500, 0);
        let fs: Vec<_> = v.visible().collect();
        assert_eq!(fs.len(), 4);
        assert_eq!(fs[0].color, Some([170, 187, 204]));
        assert_eq!(fs[1].color, fs[0].color);
        assert!(fs[1].y > fs[0].y);
        assert_eq!(fs[2].color, Some([255, 0, 0]));
    }
    page.key(Key::Tab);
    assert_eq!(page.focused_link().unwrap().url.path(), "/b");
}

#[test]
fn inline_and_order_resolve_independently() {
    let d = parse(
        "<style>.a {color: red} .b,div {color:#010203}</style><p class='b a'>x</p><p class=a style='display:inline;color:#123456;color:#ø'>y</p>",
    );
    let p = Page::flow(&d, 500, |_| 8).unwrap();
    let v = p.layout.viewport(100, 0);
    assert_eq!(
        v.visible().map(|f| f.color).collect::<Vec<_>>(),
        [Some([1, 2, 3]), Some([18, 52, 86])]
    );
}

#[test]
fn scaled_image_after_wrapped_text_keeps_its_link() {
    let doc =
        parse("<p>first second third</p><a href='target'><img src='logo.png' alt='logo'></a>");
    let p = Page::flow(&doc, 96, |s| s.len() as u32 * 10).unwrap();
    assert!(
        p.layout
            .viewport(500, 0)
            .visible()
            .any(|f| f.text == "logo")
    );
    let p =
        Page::flow_with_images(&doc, 96, |s| s.len() as u32 * 10, |_| Some([640, 320])).unwrap();
    let view = p.layout.viewport(500, 0);
    let img = view.visible().last().unwrap();
    assert!(p.images.contains_key(&img.y));
    assert_eq!((img.width, img.height), (80, 40));
    assert_eq!(
        p.link_at(500, 0, 9, img.y + 39).unwrap().url.path(),
        "/target"
    );
}

#[test]
fn streaming_flow_preserves_blank_lines_and_inline_spaces() {
    let doc = parse("<p>a<span>b</span> c<br><br>d</p>");
    let page = Page::flow(&doc, 200, |_| 8).unwrap();
    let view = page.layout.viewport(200, 0);
    assert_eq!(
        view.visible()
            .map(|f| (f.text, f.x, f.y))
            .collect::<Vec<_>>(),
        [("a", 8, 8), ("b", 16, 8), ("c", 32, 8), ("d", 8, 72)]
    );
    assert_eq!(page.layout.height(), 104);
}

#[test]
fn block_metrics_follow_cascade_wrapping_and_hit_testing() {
    let doc = parse(
        "<style>div{text-align:center;line-height:32px}p{text-align:right!important}</style><div><p style='text-align:left;line-height:-3px'><a href='/ok'>aa bb cc</a></p>z</div>q",
    );
    let page = Page::flow(&doc, 64, |s| s.len() as u32 * 8).unwrap();
    let view = page.layout.viewport(300, 0);
    assert_eq!(
        view.visible()
            .map(|f| (f.x, f.y, f.height))
            .collect::<Vec<_>>(),
        [
            (16, 8, 32),
            (40, 8, 32),
            (40, 40, 32),
            (28, 88, 32),
            (8, 136, 24)
        ]
    );
    assert!(page.link_at(300, 0, 39, 41).is_none());
    assert_eq!(page.link_at(300, 0, 40, 41).unwrap().url.path(), "/ok");
}

#[test]
fn compound_selectors_and_per_property_specificity() {
    let d = parse(
        "<style>#root > p.title {text-align:right;line-height:38px} p{line-height:26px;text-align:left} main .title a.x{color:red} main > a.x{display:none} a{color:blue}</style><main id=root><p class='title'><a class='x y' href=go>go</a></p><a class=x href=skip>skip</a></main>",
    );
    let p = Page::flow(&d, 100, |_| 12).unwrap();
    let v = p.layout.viewport(200, 0);
    let fs: Vec<_> = v.visible().collect();
    assert_eq!(fs.len(), 1);
    assert_eq!(
        (fs[0].x, fs[0].height, fs[0].color),
        (80, 38, Some([255, 0, 0]))
    );
}

#[test]
fn nested_box_width_and_type_are_restored_after_exit() {
    let doc = parse(
        "<body style='margin:0'><div style='margin:4px 10px;padding:2px 6px;width:50%;max-width:60px'><span style='background:#acf;font-size:30px'>x</span> aa bb</div><a href='ok'>after</a>",
    );
    let page = Page::flow(&doc, 180, |s| s.len() as u32 * 10).unwrap();
    let v = page.layout.viewport(500, 0);
    let fs: Vec<_> = v.visible().collect();
    assert_eq!(
        (fs[0].x, fs[0].y, fs[0].width, fs[0].height),
        (16, 6, 15, 34)
    );
    assert_eq!(fs[0].background, Some([170, 204, 255]));
    assert_eq!((fs[1].x, fs[1].height), (41, 34));
    assert_eq!((fs[2].x, fs[2].y), (16, 40));
    assert_eq!((fs[3].x, fs[3].y, fs[3].font_size), (0, 70, 20));
    assert!(fs[3].underline);
}
