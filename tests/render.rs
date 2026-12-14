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
