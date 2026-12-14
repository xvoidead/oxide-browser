use oxide_browser::{NavigationError, Url, document::Document};

fn parse(html: &str) -> Document {
    Document::parse(Url::parse("https://example.org/a/page").unwrap(), html).unwrap()
}

#[test]
fn html_recovery_and_text() {
    let doc = parse("<TITLE>  Раз &amp;\n два </TITLE><p><a href=x>One <b>two");
    assert_eq!(
        doc.dom().elements().next().unwrap().html_name(),
        Some("html")
    );
    assert_eq!(doc.title(), "Раз & два");
    let link = doc.links().next().unwrap();
    assert_eq!(link.element.text().collect::<String>(), "One two");
    assert_eq!(link.url.as_str(), "https://example.org/a/x");
}

#[test]
fn first_base_with_href_applies_even_to_earlier_links() {
    let doc = parse(
        "<a href='x?q=1&amp;y=2'>X</a><base target=_blank><base href='../b/'>
         <base href='/ignored/'><area href='#top'><a href='//other.test/'>Y</a>",
    );
    assert_eq!(doc.title(), "");
    assert_eq!(doc.base_url().as_str(), "https://example.org/b/");
    let urls: Vec<_> = doc.links().map(|link| link.url.to_string()).collect();
    assert_eq!(
        urls,
        [
            "https://example.org/b/x?q=1&y=2",
            "https://example.org/b/#top",
            "https://other.test/",
        ]
    );
}

#[test]
fn invalid_base_falls_back_and_bad_links_are_skipped() {
    for base in ["file:///tmp/", "https://[", "javascript:void(0)"] {
        let doc = parse(&format!(
            "<base href='{base}'><base href='/ignored/'>
             <a>none</a><a href='data:,x'>data</a><a href='http://['>bad</a>
             <a href='javascript:void(0)'>script</a><a href=''>here</a>"
        ));
        let mut links = doc.links();
        assert_eq!(
            links.next().unwrap().url.as_str(),
            "https://example.org/a/page"
        );
        assert!(links.next().is_none());
    }
}

#[test]
fn templates_and_svg_do_not_supply_html_metadata() {
    let doc = parse(
        "<template><title>Hidden</title><base href='/hidden/'><a href='bad'>X</a></template>
         <svg><title>Icon</title><a href='bad'>X</a></svg><a href='ok'>OK</a>",
    );
    assert_eq!(doc.title(), "");
    assert_eq!(doc.links().count(), 1);
    assert_eq!(doc.links().next().unwrap().url.path(), "/a/ok");
}

#[test]
fn rejects_unsupported_document_scheme() {
    assert!(matches!(
        Document::parse(Url::parse("file:///index.html").unwrap(), ""),
        Err(NavigationError::UnsupportedScheme)
    ));
}

#[test]
fn repaired_tree_preserves_parent_links_and_text_order() {
    let doc =
        parse("<body id=first><body id=second lang=ru><b>1<p>2</b>3</p><table>4<tr><td>5</table>");
    let body = doc
        .dom()
        .elements()
        .find(|e| e.html_name() == Some("body"))
        .unwrap();
    assert_eq!(body.attr("id"), Some("first"));
    assert_eq!(body.attr("lang"), Some("ru"));
    assert_eq!(body.text().collect::<String>(), "12345");
    let table = body
        .children()
        .find(|e| e.html_name() == Some("table"))
        .unwrap();
    assert_eq!(table.text().collect::<String>(), "5");
    for parent in doc.dom().root().subtree() {
        for child in parent.children() {
            assert_eq!(child.parent().unwrap().id(), parent.id());
        }
    }
}

#[test]
fn template_content_has_a_separate_root() {
    let doc = parse("<template><p>Hidden</p></template><p>Visible</p>");
    let template = doc
        .dom()
        .elements()
        .find(|e| e.html_name() == Some("template"))
        .unwrap();
    let fragment = template.template_contents().unwrap();
    assert!(fragment.parent().is_none());
    assert_eq!(fragment.text().collect::<String>(), "Hidden");
    assert_eq!(doc.dom().root().text().collect::<String>(), "Visible");
}

#[test]
fn noscript_links_and_duplicate_ids_follow_document_order() {
    let doc = parse(
        "<template><p id=x>Hidden</template><body><noscript><a id=x href='ok'>Go</a></noscript><p id=x>Last",
    );
    let first = doc.dom().get_element_by_id("x").unwrap();
    assert_eq!(first.id(), doc.links().next().unwrap().element.id());
    assert_eq!(first.text().next(), Some("Go"));
    assert!(doc.dom().get_element_by_id("").is_none());
    assert_eq!(
        doc.dom().body().unwrap().text().collect::<String>(),
        "GoLast"
    );
}

#[test]
fn explicit_resolution_reports_invalid_references() {
    let doc = parse("<base href='https://cdn.test/assets/'>");
    assert_eq!(
        doc.resolve_url("icon.png").unwrap().as_str(),
        "https://cdn.test/assets/icon.png"
    );
    assert_eq!(
        doc.resolve_url("data:,x"),
        Err(NavigationError::UnsupportedScheme)
    );
    assert!(matches!(
        doc.resolve_url("http://["),
        Err(NavigationError::InvalidUrl(_))
    ));
}

#[test]
fn empty_document_still_has_an_html_body() {
    let doc = parse("");
    assert_eq!(doc.title(), "");
    assert_eq!(doc.base_url(), doc.url());
    assert_eq!(doc.links().count(), 0);
    assert_eq!(doc.dom().body().unwrap().children().count(), 0);
}
