use oxide_browser::{Action, NavigationError, Tab, document::Document};

const HOME: &str = "https://local.test/index.html";
const NEXT: &str = "https://local.test/pages/next.html";

fn visit(tab: &mut Tab, action: Action<'_>) -> Result<Option<Document>, NavigationError> {
    let Some(request) = tab.begin(action)? else {
        return Ok(None);
    };
    let source = match request.url().as_str() {
        HOME => include_str!("pages/index.html"),
        NEXT => include_str!("pages/next.html"),
        _ => {
            tab.cancel(&request)?;
            return Ok(None);
        }
    };
    let url = request.url();
    let document = Document::parse(url.clone(), source).inspect_err(|_| {
        let _ = tab.cancel(&request);
    })?;
    tab.commit(&request, url.clone())?;
    Ok(Some(document))
}

fn main() -> Result<(), NavigationError> {
    let mut tab = Tab::new(10.try_into().unwrap());
    let home = visit(&mut tab, Action::Open(HOME))?.expect("home fixture");
    println!("{}", home.title());
    let next = home.links().next().expect("link to second fixture");
    let page = visit(&mut tab, Action::Open(next.url.as_str()))?.expect("second fixture");
    println!("{}", page.title());
    assert_eq!(tab.current().unwrap().as_str(), NEXT);
    let back = visit(&mut tab, Action::Back)?.expect("history entry");
    println!("{}", back.title());
    assert_eq!(tab.current().unwrap().as_str(), HOME);
    assert_eq!(back.title(), home.title());
    Ok(())
}

#[test]
fn round_trip() {
    main().unwrap();
}

#[test]
fn missing_page_preserves_history() {
    let mut tab = Tab::new(2.try_into().unwrap());
    visit(&mut tab, Action::Open(HOME)).unwrap();
    assert!(visit(&mut tab, Action::Open("/missing")).unwrap().is_none());
    assert_eq!(tab.current().unwrap().as_str(), HOME);
    assert!(tab.begin(Action::Back).unwrap().is_none());
}
