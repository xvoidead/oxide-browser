use super::*;
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use oxide_browser::document::Document;

fn populate(profile: &mut Profile, path: &str) {
    let tab = profile.current();
    let url = Url::parse(&format!("https://local.test/{path}")).unwrap();
    let request = tab.nav.begin(Action::Open(url.as_str())).unwrap().unwrap();
    tab.nav.commit(&request, url.clone()).unwrap();
    tab.input = url.to_string();
    tab.doc = Some(
        Document::parse(url, include_str!("../../examples/pages/index.html"))
            .unwrap()
            .into(),
    );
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

        dir: PathBuf::new(),
        tx: mpsc::channel().0,
        errors: mpsc::channel().1,
        notice: None,
        generation: 0,
        menu: menu::Menu::default(),
        hide_marks: false,
    }
}

#[test]
fn keyboard_switches_tabs_and_discards_private_session() {
    let mut browser = app();
    let ctx = Context::default();
    theme(&ctx);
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
    press(&mut browser, Key::B, false);
    assert!(browser.hide_marks);
    press(&mut browser, Key::B, false);
    assert!(!browser.hide_marks);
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

fn preview(name: &str, pixels: &[[u8; 4]]) {
    if std::env::var_os("OXIDE_PREVIEW").is_none() {
        return;
    }
    let output = std::fs::File::create(format!("target/oxide-{name}.png")).unwrap();
    let mut png = png::Encoder::new(output, 1120, 740);
    png.set_color(png::ColorType::Rgba);
    png.write_header()
        .unwrap()
        .write_image_data(pixels.as_flattened())
        .unwrap();
}

#[test]
fn profile_menu_opens_help_and_closes_outside() {
    let mut browser = app();
    let ctx = Context::default();
    theme(&ctx);
    let frame = |browser: &mut Browser, events: Vec<Event>| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120., 740.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run_ui(input, |ui| browser.draw(ui));
    };
    let click = |browser: &mut Browser, pos| {
        frame(browser, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(
                browser,
                vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
    };
    frame(&mut browser, vec![]);
    click(&mut browser, pos2(1096., 65.));
    assert!(browser.menu.menu);
    frame(&mut browser, vec![]);
    frame(&mut browser, vec![Event::PointerMoved(pos2(950., 291.))]);
    assert!(browser.menu.help);
    click(&mut browser, pos2(330., 150.));
    assert!(!browser.menu.menu && !browser.menu.help);
    click(&mut browser, pos2(243., 24.));
    assert_eq!(browser.normal.tabs.len(), 2);
    click(&mut browser, pos2(207., 23.));
    assert_eq!(browser.normal.tabs.len(), 1);
}

#[test]
fn narrow_window_keeps_navigation_above_drawers() {
    let mut browser = app();
    let ctx = Context::default();
    theme(&ctx);
    let mut raster = EguiSoftwareRender::new(ColorFieldOrder::Rgba).with_caching(false);
    let mut pixels = vec![[0; 4]; 680 * 540];
    for drawer in [Some(Drawer::Downloads), Some(Drawer::Marks), None] {
        browser.drawer = drawer;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(680., 540.))),
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| browser.draw(ui));
        let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
        raster.render(
            &mut BufferMutRef::new(&mut pixels, 680, 540),
            &jobs,
            &output.textures_delta,
            output.pixels_per_point,
        );
        assert_eq!(pixels[680 * 99 + 400], BAR.to_array());
        assert_eq!(
            pixels[680 * 465 + 650],
            if drawer.is_some() { SURFACE } else { BAR }.to_array()
        );
    }
}

#[test]
fn menu_renders_over_home() {
    let mut browser = app();
    let ctx = Context::default();
    theme(&ctx);
    let mut raster = EguiSoftwareRender::new(ColorFieldOrder::Rgba).with_caching(false);
    let mut pixels = vec![[0; 4]; 1120 * 740];
    browser.menu.menu = true;
    browser.menu.help = true;
    for _ in 0..3 {
        paint(&mut browser, &ctx, &mut raster, &mut pixels);
    }
    assert_eq!(pixels[1120 * 135 + 1080], SURFACE.to_array());
    assert_eq!(pixels[1120 * 110 + 788], SURFACE.to_array());
    preview("menu", &pixels);
}

#[test]
fn render_shell_and_bound_inactive_documents() {
    let mut browser = app();
    let ctx = Context::default();
    theme(&ctx);
    let mut raster = EguiSoftwareRender::new(ColorFieldOrder::Rgba).with_caching(false);
    let mut pixels = vec![[0; 4]; 1120 * 740];
    paint(&mut browser, &ctx, &mut raster, &mut pixels);
    assert_ne!(pixels[1120 * 130 + 200], pixels[1120 * 330 + 500]);
    preview("home", &pixels);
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

#[test]
fn window_buttons_and_edges_follow_window_state() {
    use ViewportCommand::*;
    let mut browser = app();
    let ctx = Context::default();
    let mut frame = |max, events| {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120., 740.))),
            events,
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&ViewportId::ROOT)
            .unwrap()
            .maximized = Some(max);
        let output = ctx.run_ui(input, |ui| browser.draw(ui));
        output.viewport_output[&ViewportId::ROOT].commands.clone()
    };
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(false, vec![]);
    for (x, max, expected) in [
        (1005., false, Minimized(true)),
        (1051., false, Maximized(true)),
        (1051., true, Maximized(false)),
        (1097., false, Close),
    ] {
        let p = pos2(x, 26.);
        frame(max, vec![Event::PointerMoved(p), button(p, true)]);
        assert!(frame(max, vec![button(p, false)]).contains(&expected));
    }
    let p = pos2(1119., 739.);
    for max in [true, false] {
        let commands = frame(max, vec![Event::PointerMoved(p), button(p, true)]);
        assert_eq!(
            commands.contains(&BeginResize(egui::viewport::ResizeDirection::SouthEast)),
            !max
        );
        frame(max, vec![button(p, false)]);
    }
    let p = pos2(940., 26.);
    frame(false, vec![Event::PointerMoved(p), button(p, true)]);
    assert!(frame(false, vec![Event::PointerMoved(pos2(960., 26.))]).contains(&StartDrag));
}

#[test]
fn transition_reverses_and_stops_requesting_frames() {
    let ctx = Context::default();
    let frame = |time, active| {
        let mut value = 0.;
        let out = ctx.run_ui(
            RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ui| {
                value = transition(ui.ctx(), Id::new("test"), active, 0.2);
            },
        );
        (value, out.viewport_output[&ViewportId::ROOT].repaint_delay)
    };
    assert_eq!(frame(0., false).0, 0.);
    frame(0.02, true);
    let mid = frame(0.1, true).0;
    assert!(mid > 0. && mid < 1.);
    let back = frame(0.12, false).0;
    assert!(back > 0. && back < mid);
    for i in 7..24 {
        frame(i as f64 * 0.02, false);
    }
    assert_eq!(frame(0.5, false), (0., Duration::MAX));
}

#[test]
fn pointer_activation_after_scroll_commits_a_local_page() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        time::Instant,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let home = Url::parse(&format!(
        "http://{}/first-screen.html",
        listener.local_addr().unwrap()
    ))
    .unwrap();
    let mut profile = Profile::new(false).unwrap();
    profile.current().doc = Some(
        Document::parse(
            home.clone(),
            include_str!("../../examples/pages/first-screen.html"),
        )
        .unwrap()
        .into(),
    );
    profile.current().scroll = u32::MAX;
    let ctx = Context::default();
    theme(&ctx);
    let mut frame = |events| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(360., 120.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run_ui(input, |ui| view::page(ui, &mut profile));
    };
    // The centered link ends 22px (margin) + 24px (padding) + 12px above the edge.
    let pos = pos2(180., 50.);
    frame(vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }]);
    }
    assert!(profile.tab().scroll > 0);
    assert_eq!(
        profile.tab().input,
        home.join("next.html").unwrap().as_str()
    );
    let start = Instant::now();
    while profile.tab().load.is_some() {
        if let Ok((mut stream, _)) = listener.accept() {
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut reader = std::io::BufReader::new(&mut stream);
            let mut bytes = Vec::new();
            for byte in (&mut reader).bytes().take(16384) {
                bytes.push(byte.unwrap());
                if bytes.ends_with(b"\r\n\r\n") {
                    break;
                }
            }
            assert!(bytes.starts_with(b"GET /next.html "));
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n<title>Clicked</title>").unwrap();
        }
        profile.tick();
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(profile.tab().title, "Clicked");
    assert_eq!(profile.tab().scroll, 0);
}
