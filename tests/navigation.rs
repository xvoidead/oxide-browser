use oxide_browser::{
    Action::{self, *},
    NavigationError::*,
    Tab, Url,
};

fn tab() -> Tab {
    Tab::new(2.try_into().unwrap())
}
fn visit(t: &mut Tab, a: Action) {
    let r = t.begin(a).unwrap().unwrap();
    t.commit(&r, r.url().clone()).unwrap();
}

#[test]
fn redirect_sets_base() {
    let mut t = tab();
    let r = t.begin(Open("http://example.org")).unwrap().unwrap();
    assert!(t.current().is_none());
    t.commit(&r, Url::parse("https://example.com/a/b/").unwrap())
        .unwrap();
    visit(&mut t, Open("../c?q=1#x"));
    assert_eq!(
        t.current().unwrap().as_str(),
        "https://example.com/a/c?q=1#x"
    );
}

#[test]
fn stale_and_foreign_responses() {
    let mut t = tab();
    let a = t.begin(Open("https://example.org")).unwrap().unwrap();
    let b = t.begin(Open("https://example.org")).unwrap().unwrap();
    assert_eq!(t.commit(&a, a.url().clone()), Err(StaleRequest));
    assert_eq!(tab().cancel(&b), Err(StaleRequest));
    t.commit(&b.clone(), b.url().clone()).unwrap();
    assert_eq!(t.cancel(&b), Err(StaleRequest));
}

#[test]
fn bounded_history_and_reload() {
    let mut t = tab();
    assert!(t.begin(Reload).unwrap().is_none());
    for u in ["https://example.org", "/b", "/c"] {
        visit(&mut t, Open(u));
    }
    visit(&mut t, Reload);
    visit(&mut t, Back);
    assert_eq!(t.current().unwrap().path(), "/b");
    assert!(t.begin(Back).unwrap().is_none());
    visit(&mut t, Forward);
    assert_eq!(t.current().unwrap().path(), "/c");
}

#[test]
fn only_successful_open_discards_forward_history() {
    let mut t = tab();
    visit(&mut t, Open("https://example.org"));
    visit(&mut t, Open("/b"));
    visit(&mut t, Back);
    let r = t.begin(Open("/c")).unwrap().unwrap();
    t.cancel(&r).unwrap();
    assert_eq!(t.current().unwrap().path(), "/");
    visit(&mut t, Forward);
    visit(&mut t, Back);
    visit(&mut t, Open("/d"));
    assert!(t.begin(Forward).unwrap().is_none());
}

#[test]
fn invalid_urls_do_not_change_page() {
    let mut t = tab();
    assert!(matches!(t.begin(Open("/x")), Err(InvalidUrl(_))));
    visit(&mut t, Open("https://example.org"));
    let r = t.begin(Back).unwrap();
    assert!(r.is_none());
    let r = t.begin(Open("/a")).unwrap().unwrap();
    assert!(matches!(t.begin(Open("file:///x")), Err(UnsupportedScheme)));
    assert_eq!(
        t.commit(&r, Url::parse("data:,text").unwrap()),
        Err(UnsupportedScheme)
    );
    assert_eq!(t.current().unwrap().path(), "/");
}
