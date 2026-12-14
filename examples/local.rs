use oxide_browser::{
    Action, Tab,
    interaction::Key,
    local::{LocalError, LocalPages},
};

const HOME: &str = "https://local.test/index.html";
const NEXT: &str = "https://local.test/pages/next.html";

fn main() -> Result<(), LocalError> {
    let mut pages = LocalPages::default();
    pages.insert(HOME, include_str!("pages/index.html"))?;
    pages.insert(NEXT, include_str!("pages/next.html"))?;
    let mut tab = Tab::new(10.try_into().unwrap());
    let home = pages
        .visit(&mut tab, Action::Open(HOME))?
        .expect("home fixture");
    println!("{}", home.title());
    let mut layout =
        oxide_browser::render::Page::flow(&home, 480, |s| s.chars().count() as u32 * 8).unwrap();
    layout.key(Key::Tab);
    assert_eq!(
        layout.focused_link().unwrap().element.id(),
        layout.link_at(112, 0, 12, 14).unwrap().element.id()
    );
    let next = layout.key(Key::Enter).expect("activate home link");
    let page = pages.visit(&mut tab, next)?.expect("second fixture");
    println!("{}", page.title());
    assert_eq!(tab.current().unwrap().as_str(), NEXT);
    let back = pages.visit(&mut tab, Action::Back)?.expect("history entry");
    println!("{}", back.title());
    assert_eq!(tab.current().unwrap().as_str(), HOME);
    assert_eq!(back.title(), home.title());
    Ok(())
}

#[test]
fn round_trip() {
    main().unwrap();
}
