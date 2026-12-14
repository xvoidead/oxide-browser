use oxide_browser::{
    Url,
    document::Document,
    forms::{Form, Kind, SubmitError},
};
fn forms(html: &str) -> Vec<Form> {
    Form::from_document(
        &Document::parse(Url::parse("https://example.org/home?old=1").unwrap(), html).unwrap(),
    )
}

#[test]
fn encode_get_in_tree_order() {
    let mut list = forms(
        "<base href='/search/'><form action='go?old=1#result'><input name=q type=search required><input type=hidden name=tag value=a><input type=checkbox name=tag checked><input type=checkbox name=skip><input disabled name=x><button name=b value=first>One</button><button name=b value=second>Two</button></form>",
    );
    let f = &mut list[0];
    assert_eq!(f.submit(None), Err(SubmitError::Required(0)));
    f.fields[0].value = "я +&".into();
    assert_eq!(
        f.submit(Some(5)).unwrap().as_str(),
        "https://example.org/search/go?q=%D1%8F+%2B%26&tag=a&tag=on&b=second#result"
    );
    assert_eq!(f.submit(Some(0)), Err(SubmitError::InvalidButton));
    assert!(
        f.submit(None)
            .unwrap()
            .query()
            .unwrap()
            .ends_with("b=first")
    );
}

#[test]
fn checkbox_validation_and_independent_state() {
    let html = "<base href='/other'><form><input type=checkbox required name=ok></form>";
    let mut a = forms(html);
    let b = forms(html);
    a[0].fields[0].kind = Kind::Checkbox(true);
    assert_eq!(
        a[0].submit(None).unwrap().as_str(),
        "https://example.org/home?ok=on"
    );
    assert_eq!(b[0].submit(None), Err(SubmitError::Required(0)));
}

#[test]
fn no_fallback_to_get() {
    for html in [
        "<form method=POST><input>",
        "<form><input type=password>",
        "<form action='javascript:void(0)'><input>",
        "<form><input><button formmethod=post>Post</button>",
        "<div inert><form><input>",
        "<form><select></select><input>",
    ] {
        assert!(forms(html).is_empty());
    }
}

#[test]
fn labels_options_and_multiline_submission() {
    let mut list = forms(
        "<label for=note>Комментарий</label><form><textarea id=note name=n>One\nTwo</textarea><select required name=s><option value=''>Choose<option disabled>x<option value=y selected>Yes</select></form>",
    );
    let f = &mut list[0];
    assert_eq!(f.fields[0].label, "Комментарий");
    assert_eq!(f.submit(None).unwrap().query(), Some("n=One%0D%0ATwo&s=y"));
    f.fields[1].value.clear();
    assert_eq!(f.submit(None), Err(SubmitError::Required(1)));
    assert!(forms("<form style='display:none'><input name=q></form>").is_empty());
}
