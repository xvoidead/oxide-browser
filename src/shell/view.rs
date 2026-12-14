use super::{art::*, model::Profile};
use egui::*;
use oxide_browser::{Action, interaction::Key as LinkKey};

fn text(p: &Painter, c: Pos2, s: &str, size: f32, color: Color32) {
    p.text(
        c,
        Align2::CENTER_CENTER,
        s,
        FontId::proportional(size),
        color,
    );
}

pub fn home(ui: &mut Ui, profile: &mut Profile, query: &mut String) {
    let r = ui.max_rect();
    let p = ui.painter().clone();
    let center = r.center().x;
    let y = r.top() + (r.height() * 0.19).min(202.);
    let width = (r.width() - 52.).min(852.);
    logo(&p, pos2(center - 57., y), 21., profile.private);
    text(&p, pos2(center + 25., y - 2.), "Oxide", 38., TEXT);
    let search = Rect::from_center_size(
        pos2(center, y + (r.height() * 0.15).clamp(82., 132.)),
        vec2(width, 52.),
    );
    p.rect_filled(search, 22, Color32::from_rgb(50, 51, 52));
    let field = Rect::from_min_size(search.min + vec2(48., 15.), vec2(width - 108., 24.));
    let response = ui.put(
        field,
        TextEdit::singleline(query)
            .id_salt(("query", profile.active, profile.private))
            .frame(Frame::NONE)
            .char_limit(8192)
            .font(FontId::proportional(17.))
            .text_color(TEXT)
            .hint_text(
                RichText::new("Поиск в DuckDuckGo или адрес сайта")
                    .size(16.)
                    .color(Color32::from_rgb(169, 171, 174)),
            ),
    );
    p.rect_stroke(
        search,
        22,
        Stroke::new(
            1.0f32,
            Color32::from_gray(61).lerp_to_gamma(
                ACCENT,
                transition(
                    ui.ctx(),
                    response.id.with("focus"),
                    response.has_focus(),
                    0.18,
                ),
            ),
        ),
        StrokeKind::Inside,
    );
    let go = Rect::from_center_size(search.right_center() - vec2(27., 0.), Vec2::splat(35.));
    let submit = ui
        .interact(go, ui.id().with("search"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let over = hover(&submit);
    p.circle_filled(
        go.center(),
        17. + 1.5 * over,
        ACCENT.lerp_to_gamma(Color32::from_rgb(238, 107, 39), over),
    );
    glyph(&p, go.center(), "up", TEXT);
    glyph(&p, search.left_center() + vec2(25., 0.), "search", LABEL);
    if (submit.clicked() || response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
        && !query.trim().is_empty()
    {
        profile.current().input = std::mem::take(query);
        profile.submit();
    }
    let links = [
        ("GitHub", "GH", "https://github.com/", TEXT),
        ("Википедия", "W", "https://ru.wikipedia.org/", LABEL),
        (
            "Rust",
            "R",
            "https://www.rust-lang.org/",
            Color32::from_rgb(245, 148, 91),
        ),
        (
            "MDN",
            "M",
            "https://developer.mozilla.org/",
            Color32::from_rgb(111, 182, 255),
        ),
        (
            "YouTube",
            "▶",
            "https://www.youtube.com/",
            Color32::from_rgb(255, 87, 87),
        ),
        (
            "Reddit",
            "r/",
            "https://www.reddit.com/",
            Color32::from_rgb(255, 119, 72),
        ),
        (
            "Telegram",
            "TG",
            "https://web.telegram.org/",
            Color32::from_rgb(89, 190, 249),
        ),
        (
            "Habr",
            "H",
            "https://habr.com/",
            Color32::from_rgb(138, 208, 223),
        ),
    ];
    let columns = if width < 550. { 4 } else { 8 };
    let size = (width / columns as f32).min(88.);
    let side = (size - 14.).min(64.);
    let top = search.bottom() + (r.height() * 0.06).clamp(24., 75.);
    for (i, (name, monogram, url, tint)) in links.into_iter().enumerate() {
        let c = pos2(
            center + ((i % columns) as f32 + 0.5 - columns as f32 / 2.) * size,
            top + side / 2. + (i / columns) as f32 * (side + 34.),
        );
        let tile = Rect::from_center_size(c, Vec2::splat(side));
        let area = Rect::from_min_max(tile.min, tile.max + vec2(0., 24.));
        let res = ui
            .interact(area, ui.id().with(i), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let over = hover(&res);
        let lift = vec2(0., -4. * over);
        let c = c + lift;
        let tile = tile.translate(lift);
        p.rect_filled(tile, 14, SURFACE.lerp_to_gamma(HOVER, over));
        p.rect_stroke(
            tile,
            14,
            Stroke::new(1.0f32, Color32::from_white_alpha(15)),
            StrokeKind::Inside,
        );
        match name {
            "Telegram" => {
                p.circle_filled(c, 17., tint);
                for offsets in [
                    [(-11., 0.), (10., -9.), (-5., 3.)],
                    [(-4., 4.), (10., -9.), (6., 10.)],
                ] {
                    p.add(Shape::convex_polygon(
                        offsets.map(|(x, y)| c + vec2(x, y)).to_vec(),
                        Color32::WHITE,
                        Stroke::NONE,
                    ));
                }
            }
            "YouTube" => {
                p.rect_filled(
                    Rect::from_center_size(c, vec2(38., 26.)),
                    7,
                    Color32::from_rgb(240, 26, 54),
                );
                text(&p, c, monogram, 16., TEXT);
            }
            _ => text(&p, c, monogram, 23., tint),
        }
        text(&p, tile.center_bottom() + vec2(0., 16.), name, 12., LABEL);
        if res.clicked() {
            profile.go(Action::Open(url));
        }
    }
    if profile.private {
        text(
            &p,
            pos2(center, r.bottom() - 24.),
            "Приватный режим",
            14.,
            MUTED,
        );
    }
}

pub fn page(ui: &mut Ui, profile: &mut Profile) {
    let rect = ui.available_rect_before_wrap();
    let p = ui.painter().with_clip_rect(rect);
    p.rect_filled(rect, 0, Color32::WHITE);
    profile.tabs[profile.active]
        .pictures
        .update(&profile.net, ui.ctx());
    let tab = profile.current();
    let Some(doc) = tab.doc.as_ref() else { return };
    let width = rect.width() as u32;
    let height = rect.height() as u32;
    if width == 0 || height == 0 {
        return;
    }
    let result = tab
        .canvas
        .show(doc, width, &tab.pictures, |renderer, frame| {
            let page = &mut renderer.page;
            page.key(LinkKey::Escape);
            let (wheel, key, enter, esc) = ui.input(|i| {
                (
                    if i.pointer.hover_pos().is_some_and(|p| rect.contains(p)) {
                        i.smooth_scroll_delta.y
                    } else {
                        0.
                    },
                    (i.key_pressed(Key::Tab) && !i.modifiers.command).then_some(i.modifiers.shift),
                    i.key_pressed(Key::Enter),
                    i.key_pressed(Key::Escape),
                )
            });
            tab.scroll = (tab.scroll as f32 - wheel).max(0.) as u32;
            if esc || tab.load.is_some() {
                tab.focus = None;
            }
            if let Some(node) = tab.focus {
                page.restore_focus(node);
            }
            if !ui.ctx().egui_wants_keyboard_input() && tab.load.is_none() {
                if let Some(reverse) = key {
                    page.key(if reverse {
                        LinkKey::ShiftTab
                    } else {
                        LinkKey::Tab
                    });
                    tab.scroll = page.focus_scroll(height, tab.scroll);
                }
                let step = height.saturating_sub(24).max(1);
                ui.input(|input| {
                    if input.key_pressed(Key::PageDown) {
                        tab.scroll = tab.scroll.saturating_add(step);
                    }
                    if input.key_pressed(Key::PageUp) {
                        tab.scroll = tab.scroll.saturating_sub(step);
                    }
                    if input.key_pressed(Key::Home) {
                        tab.scroll = 0;
                    }
                    if input.key_pressed(Key::End) {
                        tab.scroll = page.layout.height();
                    }
                });
            }
            tab.focus = page.focused_link().map(|l| l.element.id());
            let view = page.layout.viewport(height, tab.scroll);
            tab.scroll = view.scroll_offset();
            let mut open = None;
            if tab.load.is_some() {
                tab.focus = None;
            }
            if enter
                && tab.load.is_none()
                && key.is_none()
                && !ui.ctx().egui_wants_keyboard_input()
                && let Some(link) = page.focused_link()
            {
                open = Some(link.url.clone());
            }
            let hit = ui.interact(rect, ui.id().with("viewport"), Sense::click());
            if let Some(pos) = hit.hover_pos() {
                let v = pos - rect.min;
                if let Some(link) = page.link_at(height, tab.scroll, v.x as u32, v.y as u32) {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    if hit.clicked() {
                        open = Some(link.url.clone());
                    }
                }
            }
            let texture = frame.texture(ui.ctx(), renderer, width, height, tab.scroll)?;
            let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
            p.image(
                texture,
                Rect::from_min_size(rect.min, vec2(width as f32, height as f32)),
                uv,
                Color32::WHITE,
            );
            let page = &renderer.page;
            let view = page.layout.viewport(height, tab.scroll);
            for f in view.visible() {
                let pos = rect.min + vec2(f.x as f32, f.y as f32 - tab.scroll as f32);
                if let Some(texture) = page
                    .images
                    .get(&f.y)
                    .and_then(|id| tab.pictures.textures.get(id))
                {
                    p.image(
                        texture.id(),
                        Rect::from_min_size(pos, vec2(f.width as f32, f.height as f32)),
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        Color32::WHITE,
                    );
                }
            }
            let total = page.layout.height() as f32;
            if total > rect.height() {
                let scale = rect.height() / total;
                p.rect_filled(
                    Rect::from_min_size(
                        pos2(rect.right() - 6., rect.top() + tab.scroll as f32 * scale),
                        vec2(4., rect.height() * scale),
                    ),
                    2,
                    MUTED,
                );
            }
            Ok::<_, oxide_browser::render::RenderError>(open)
        });
    let Ok(Ok(open)) = result else {
        text(&p, rect.center(), "Ошибка отрисовки", 16., INK);
        return;
    };
    if let Some(url) = open {
        tab.focus = None;
        profile.go(Action::Open(url.as_str()));
    }
}
