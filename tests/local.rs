use oxide_browser::{
    Action::*,
    NavigationError::*,
    Tab,
    local::{LocalError, LocalPages},
};

const HOME: &str = "https://local.test/home";

fn setup() -> (LocalPages<'static>, Tab) {
    let mut pages = LocalPages::default();
    pages
        .insert(HOME, "<base href='/pages/'><a href='next?q=1#part'>Go</a>")
        .unwrap();
    pages
        .insert(
            "https://local.test/pages/next?q=1",
            "<title>Next</title><p id=part>Here",
        )
        .unwrap();
    (pages, Tab::new(4.try_into().unwrap()))
}

#[test]
fn history_uses_document_address_and_preserves_fragment() {
    let (pages, mut tab) = setup();
    assert!(pages.visit(&mut tab, Back).unwrap().is_none());
    let home = pages.visit(&mut tab, Open(HOME)).unwrap().unwrap();
    assert_eq!(home.url().as_str(), HOME);
    assert_eq!(home.base_url().path(), "/pages/");
    let next = home.links().next().unwrap();
    let page = pages
        .visit(&mut tab, Open(next.url.as_str()))
        .unwrap()
        .unwrap();
    assert_eq!(page.url().fragment(), Some("part"));
    assert_eq!(
        page.dom().get_element_by_id("part").unwrap().text().next(),
        Some("Here")
    );
    assert_eq!(tab.current(), Some(page.url()));
    assert_eq!(
        pages.visit(&mut tab, Reload).unwrap().unwrap().title(),
        "Next"
    );
    let back = pages.visit(&mut tab, Back).unwrap().unwrap();
    assert_eq!(back.url(), home.url());
    assert!(matches!(
        pages.visit(&mut tab, Open("/pages/next?q=2")),
        Err(LocalError::NotFound)
    ));
    assert_eq!(tab.current(), Some(home.url()));
    assert_eq!(
        pages.visit(&mut tab, Forward).unwrap().unwrap().url(),
        page.url()
    );
}

#[test]
fn late_success_and_failure_leave_the_new_request_active() {
    let (pages, mut tab) = setup();
    let old = pages.load(tab.begin(Open(HOME)).unwrap().unwrap());
    let missing = pages.load(
        tab.begin(Open("https://local.test/missing"))
            .unwrap()
            .unwrap(),
    );
    let latest = tab.begin(Open(HOME)).unwrap().unwrap();
    for response in [old, missing] {
        assert!(matches!(
            response.apply(&mut tab),
            Err(LocalError::Navigation(StaleRequest))
        ));
        assert!(tab.current().is_none());
    }
    let response = std::thread::spawn(move || pages.load(latest))
        .join()
        .unwrap();
    assert_eq!(response.apply(&mut tab).unwrap().url().as_str(), HOME);
}

#[test]
fn only_registered_http_resources_are_available() {
    let (mut pages, mut tab) = setup();
    assert_eq!(pages.insert("file:///page", ""), Err(UnsupportedScheme));
    assert!(matches!(pages.insert("/relative", ""), Err(InvalidUrl(_))));
    assert!(matches!(
        pages.visit(&mut tab, Open("https://other.test/home")),
        Err(LocalError::NotFound)
    ));
    assert!(tab.current().is_none());
}
