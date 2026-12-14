use super::{art::*, model::Profile};
use egui::*;
use oxide_browser::{Action, interaction::Key as LinkKey, render::Page};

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
    sky(&p, r, profile.private);
    let center = r.center().x;
    let y = r.top() + r.height() * 0.36;
    logo(&p, pos2(center - 76., y), 30., profile.private);
    text(&p, pos2(center + 34., y - 2.), "Oxide", 55., TEXT);
    if profile.private {
        text(&p, pos2(center, y - 55.), "ПРИВАТНЫЙ РЕЖИМ", 13., LILAC);
    }
    let search = Rect::from_center_size(
        pos2(center, y + 77.),
        vec2((r.width() - 80.).min(582.), 54.),
    );
    p.rect_filled(
        search.translate(vec2(0., 6.)),
        27,
        Color32::from_black_alpha(30),
    );
    p.rect_filled(search, 27, Color32::from_rgb(246, 246, 255));
    let dark = Color32::from_rgb(35, 38, 61);
    let glass = search.left_center() + vec2(26., -1.);
    p.circle_stroke(glass, 6., Stroke::new(1.8f32, dark));
    p.line_segment(
        [glass + vec2(4., 4.), glass + vec2(9., 9.)],
        Stroke::new(1.8f32, dark),
    );
    let go = Rect::from_center_size(search.right_center() - vec2(28., 0.), Vec2::splat(38.));
    let clicked = ui
        .interact(go, ui.id().with("search"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    p.circle_filled(
        go.center(),
        19.,
        if clicked.hovered() {
            Color32::from_rgb(111, 86, 209)
        } else {
            dark
        },
    );
    let c = go.center();
    let stroke = Stroke::new(1.8f32, TEXT);
    p.line_segment([c - vec2(8., 0.), c + vec2(8., 0.)], stroke);
    p.add(Shape::line(
        vec![c + vec2(1., -7.), c + vec2(8., 0.), c + vec2(1., 7.)],
        stroke,
    ));
    let mut field = search.shrink2(vec2(50., 15.));
    field.max.x -= 7.;
    let res = ui.put(
        field,
        TextEdit::singleline(query)
            .id_salt(("query", profile.active, profile.private))
            .frame(Frame::NONE)
            .char_limit(8192)
            .font(FontId::proportional(17.))
            .text_color(dark)
            .hint_text(
                RichText::new("Поиск или адрес сайта")
                    .size(16.)
                    .color(Color32::from_rgb(94, 99, 124)),
            ),
    );
    if clicked.clicked() || res.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
        profile.current().input = std::mem::take(query);
        profile.submit();
    }
    let shortcuts = [
        ("G", "GitHub", "https://github.com/"),
        ("W", "Википедия", "https://ru.wikipedia.org/"),
        ("R", "Rust", "https://www.rust-lang.org/"),
        ("M", "MDN", "https://developer.mozilla.org/"),
    ];
    let colors = [
        TEXT,
        Color32::from_rgb(159, 216, 255),
        Color32::from_rgb(255, 176, 145),
        LILAC,
    ];
    for (i, (letter, label, url)) in shortcuts.into_iter().enumerate() {
        let c = pos2(
            center + (i as f32 - 1.5) * (r.width() / 4.2).min(94.),
            y + 157.,
        );
        let choice = ui
            .interact(
                Rect::from_center_size(c + vec2(0., 10.), vec2(90., 74.)),
                ui.id().with(i),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let tile = Rect::from_center_size(c, Vec2::splat(46.));
        p.rect_filled(
            tile,
            15,
            Color32::from_black_alpha(if choice.hovered() { 138 } else { 78 }),
        );
        p.rect_stroke(
            tile,
            15,
            Stroke::new(1.0f32, Color32::from_white_alpha(43)),
            StrokeKind::Inside,
        );
        text(&p, c, letter, 22., colors[i]);
        text(&p, c + vec2(0., 39.), label, 13., TEXT);
        if choice.clicked() {
            profile.go(Action::Open(url));
        }
    }
    if profile.private {
        text(
            &p,
            pos2(center, r.bottom() - 28.),
            "Вкладки и закладки исчезнут при выходе. Скачанные файлы останутся.",
            13.,
            TEXT,
        );
    }
}

pub fn page(ui: &mut Ui, profile: &mut Profile, focus: &mut i32) {
    let rect = ui.available_rect_before_wrap();
    let p = ui.painter().with_clip_rect(rect);
    p.rect_filled(rect, 0, Color32::WHITE);
    let tab = profile.current();
    let Some(doc) = tab.doc.as_ref() else { return };
    let font = FontId::proportional(17.);
    let height = rect.height() as u32;
    let Ok(mut page) = Page::flow(doc, rect.width() as u32, |word| {
        ui.fonts_mut(|fonts| {
            word.chars()
                .map(|ch| fonts.glyph_width(&font, ch))
                .sum::<f32>()
                .ceil() as u32
        })
    }) else {
        text(&p, rect.center(), "Ошибка раскладки", 16., INK);
        return;
    };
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
    if esc {
        *focus = 0;
    }
    if let Some(reverse) = key
        && !ui.ctx().egui_wants_keyboard_input()
    {
        *focus += if reverse { -1 } else { 1 };
        if *focus == 0 {
            *focus = if reverse { -1 } else { 1 }
        }
    }
    let link_key = if *focus > 0 {
        LinkKey::Tab
    } else {
        LinkKey::ShiftTab
    };
    for _ in 0..focus.unsigned_abs().min(4096) {
        page.key(link_key);
    }
    if key.is_some() {
        tab.scroll = page.focus_scroll(height, tab.scroll);
    }
    let view = page.layout.viewport(height, tab.scroll);
    tab.scroll = view.scroll_offset();
    let mut open = None;
    if tab.load.is_some() {
        *focus = 0;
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
    for f in view.visible() {
        let pos = rect.min + vec2(f.x as f32, f.y as f32 - tab.scroll as f32);
        if let Some(id) = f.link
            && page
                .focused_link()
                .is_some_and(|l| l.element.id() == page.links[id].element.id())
        {
            p.rect_filled(
                Rect::from_min_size(pos, vec2(f.width as f32, f.height as f32)),
                2,
                Color32::LIGHT_YELLOW,
            );
        }
        let color = if let Some([r, g, b]) = f.color {
            Color32::from_rgb(r, g, b)
        } else if f.link.is_some() {
            Color32::from_rgb(48, 72, 202)
        } else {
            INK
        };
        p.text(pos, Align2::LEFT_TOP, f.text, font.clone(), color);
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
    if let Some(url) = open {
        profile.go(Action::Open(url.as_str()));
        *focus = 0;
    }
}
