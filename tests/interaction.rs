use oxide_browser::{Action, Url, document::Document, interaction::Key::*, render::Page};

fn doc(source: &str) -> Document {
    Document::parse(Url::parse("https://example.org/").unwrap(), source).unwrap()
}

#[test]
fn tab_order_and_activation() {
    let d = doc(
        "<base href='/dir/'><a href='a'>A</a><a tabindex=2 href=b>B</a><a tabindex=1 href=c>C</a><a tabindex=1 href=d>D</a><a tabindex=0 href=e>E</a>",
    );
    let mut p = Page::flow(&d, 500, |_| 10).unwrap();
    assert!(p.key(Enter).is_none());
    for name in ["c", "d", "b", "a", "e", "c"] {
        p.key(Tab);
        let Some(Action::Open(url)) = p.key(Enter) else {
            panic!()
        };
        assert_eq!(url, format!("https://example.org/dir/{name}"));
    }
    p.key(ShiftTab);
    assert_eq!(p.focused_link().unwrap().url.path(), "/dir/e");
    p.key(Escape);
    assert!(p.focused_link().is_none());
    p.key(ShiftTab);
    assert_eq!(p.focused_link().unwrap().url.path(), "/dir/e");
}

#[test]
fn skip_non_interactive_links() {
    let d = doc(
        "<a hidden href=h>H</a><div inert><a href=i>I</a></div><a tabindex=-1 href=t>T</a><a href='file:///x'>X</a><a href=e></a>",
    );
    let mut p = Page::flow(&d, 200, |_| 8).unwrap();
    for key in [Tab, ShiftTab, Enter, Escape] {
        assert!(p.key(key).is_none());
        assert!(p.focused_link().is_none());
    }
}

#[test]
fn wrapped_link_has_one_stop_and_scroll_reveals_target() {
    let d = doc("<p><a href=a>One two three</a></p><p><a href=b>Four</a></p>");
    let mut p = Page::flow(&d, 60, |s| s.len() as u32 * 8).unwrap();
    p.key(Tab);
    assert_eq!(p.focus_scroll(32, 0), 0);
    p.key(Tab);
    let top = p.focus_scroll(32, 0);
    assert!(top > 0);
    assert_eq!(p.link_at(32, top, 9, 10).unwrap().url.path(), "/b");
    p.key(ShiftTab);
    assert_eq!(p.focus_scroll(32, top), 8);
}

#[test]
fn reverse_after_reflow_preserves_node() {
    let d = doc("<a href=a>First link</a> <a href=b>Last</a>");
    let mut wide = Page::flow(&d, 500, |_| 30).unwrap();
    wide.key(Tab);
    let id = wide.focused_link().unwrap().element.id();
    let mut narrow = Page::flow(&d, 50, |_| 30).unwrap();
    narrow.restore_focus(id);
    narrow.key(ShiftTab);
    assert_eq!(narrow.focused_link().unwrap().url.path(), "/b");
    narrow.key(Tab);
    assert_eq!(narrow.focused_link().unwrap().element.id(), id);
}
