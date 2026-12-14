use super::*;
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use oxide_browser::document::Document;

fn populate(profile: &mut Profile, path: &str) {
    let tab = profile.current();
    let url = Url::parse(&format!("https://local.test/{path}")).unwrap();
    let request = tab.nav.begin(Action::Open(url.as_str())).unwrap().unwrap();
    tab.nav.commit(&request, url.clone()).unwrap();
    tab.input = url.to_string();
    tab.doc = Some(Document::parse(url, include_str!("../../examples/pages/index.html")).unwrap());
}

#[test]
fn independent_tabs_and_history_round_trip() {
    let mut profile = Profile::new(false).unwrap();
    populate(&mut profile, "one");
    profile.bookmark();
    populate(&mut profile, "two");
    let tab = profile.current();
    let req = tab.nav.begin(Action::Back).unwrap().unwrap();
    tab.nav.commit(&req, req.url().clone()).unwrap();
    profile.add();
    populate(&mut profile, "other");
    let saved = session::snapshot(&profile).unwrap();
    let mut restored = Profile::new(false).unwrap();
    session::restore(&mut restored, &saved).unwrap();
    assert_eq!(restored.active, 1);
    assert_eq!(restored.tab().nav.current().unwrap().path(), "/other");
    assert_eq!(restored.marks[0].path(), "/one");
    let first = &mut restored.tabs[0];
    assert!(first.sleeping && first.load.is_none());
    assert_eq!(first.nav.current().unwrap().path(), "/one");
    let forward = first.nav.begin(Action::Forward).unwrap().unwrap();
    assert_eq!(forward.url().path(), "/two");
    restored.close(0);
    assert_eq!(restored.tab().nav.current().unwrap().path(), "/other");
    restored.close(0);
    assert!(restored.tab().nav.current().is_none());
}

#[test]
fn private_history_and_marks_never_reach_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("session");
    let mut normal = Profile::new(false).unwrap();
    let mut private = Profile::new(true).unwrap();
    populate(&mut normal, "normal");
    populate(&mut private, "secret");
    private.bookmark();
    assert!(session::snapshot(&private).is_none());
    let (tx, rx) = mpsc::channel();
    let (errors, _) = mpsc::channel();
    for p in [&normal, &private] {
        if let Some(data) = session::snapshot(p) {
            tx.send(data).unwrap();
        }
    }
    drop(tx);
    session::writer(&path, rx, errors);
    let data = session::read(&path).unwrap();
    assert!(data.contains("normal") && !data.contains("secret"));
    assert!(session::restore(&mut private, &data).is_none());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn rejects_broken_session_and_bad_addresses() {
    let mut p = Profile::new(false).unwrap();
    populate(&mut p, "keep");
    for data in [
        "",
        "oxide1\t0\nt\t3",
        "oxide1\t0\nt\t0\tfile:///tmp/x",
        "oxide1\t1\nt\t0",
    ] {
        assert!(session::restore(&mut p, data).is_none());
        assert_eq!(p.tab().nav.current().unwrap().path(), "/keep");
    }
    assert!(model::address("file:///bad").is_none());
    assert!(model::address("https://a:b@host.test").is_none());
    assert_eq!(model::address("oxide.test").unwrap().scheme(), "https");
    assert_eq!(
        model::address("привет мир")
            .unwrap()
            .query_pairs()
            .next()
            .unwrap()
            .1,
        "привет мир"
    );
}

fn app() -> Browser {
    Browser {
        normal: Profile::new(false).unwrap(),
        private: None,
        drawer: None,
        query: String::new(),
        download_url: String::new(),
        focus: 0,
        dir: PathBuf::new(),
        tx: mpsc::channel().0,
        errors: mpsc::channel().1,
        notice: None,
        generation: 0,
    }
}

#[test]
fn keyboard_switches_tabs_and_discards_private_session() {
    let mut browser = app();
    let ctx = Context::default();
    let press = |browser: &mut Browser, key, shift| {
        let modifiers = Modifiers {
            command: true,
            ctrl: true,
            shift,
            ..Default::default()
        };
        let mut input = RawInput {
            modifiers,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(880., 600.))),
            ..Default::default()
        };
        for pressed in [true, false] {
            input.events.push(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            });
        }
        let _ = ctx.run_ui(input, |ui| browser.draw(ui));
    };
    press(&mut browser, Key::T, false);
    assert_eq!(browser.normal.active, 1);
    press(&mut browser, Key::Tab, true);
    assert_eq!(browser.normal.active, 0);
    press(&mut browser, Key::N, true);
    assert!(browser.private.as_ref().unwrap().private);
    populate(browser.private.as_mut().unwrap(), "hidden");
    press(&mut browser, Key::D, false);
    assert_eq!(browser.private.as_ref().unwrap().marks.len(), 1);
    press(&mut browser, Key::N, true);
    assert!(browser.private.is_none());
    assert!(browser.normal.marks.is_empty());
    assert_eq!(browser.normal.tabs.len(), 2);
}

fn paint(
    browser: &mut Browser,
    ctx: &Context,
    renderer: &mut EguiSoftwareRender,
    pixels: &mut [[u8; 4]],
) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120., 740.))),
        ..Default::default()
    };
    let output = ctx.run_ui(input, |ui| browser.draw(ui));
    let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
    renderer.render(
        &mut BufferMutRef::new(pixels, 1120, 740),
        &jobs,
        &output.textures_delta,
        output.pixels_per_point,
    );
}

#[test]
fn render_shell_and_bound_inactive_documents() {
    let mut browser = app();
    let ctx = Context::default();
    let mut raster = EguiSoftwareRender::new(ColorFieldOrder::Rgba).with_caching(false);
    let mut pixels = vec![[0; 4]; 1120 * 740];
    paint(&mut browser, &ctx, &mut raster, &mut pixels);
    assert_ne!(pixels[1120 * 130 + 200], pixels[1120 * 530 + 200]);
    if std::env::var_os("OXIDE_PREVIEW").is_some() {
        let output = std::fs::File::create("target/oxide-home.png").unwrap();
        let mut png = png::Encoder::new(output, 1120, 740);
        png.set_color(png::ColorType::Rgba);
        png.write_header()
            .unwrap()
            .write_image_data(pixels.as_flattened())
            .unwrap();
    }
    for i in 1..=10 {
        if i > 1 {
            browser.normal.add();
        }
        populate(&mut browser.normal, &i.to_string());
        paint(&mut browser, &ctx, &mut raster, &mut pixels);
        assert!(
            browser
                .normal
                .tabs
                .iter()
                .filter(|t| t.doc.is_some())
                .count()
                <= 2
        );
        if matches!(i, 1 | 10) && std::env::var_os("OXIDE_BENCH").is_some() {
            println!("tabs={i}");
            std::thread::sleep(Duration::from_secs(2));
        }
    }
    assert_eq!(browser.normal.tabs.iter().filter(|t| t.sleeping).count(), 8);
    assert_eq!(browser.normal.tabs[0].nav.current().unwrap().path(), "/1");
}
