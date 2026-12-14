use egui::*;

pub const INK: Color32 = Color32::from_rgb(21, 22, 23);
pub const BAR: Color32 = Color32::from_rgb(24, 25, 26);
pub const SURFACE: Color32 = Color32::from_rgb(44, 45, 46);
pub const HOVER: Color32 = Color32::from_rgb(59, 60, 61);
pub const LINE: Color32 = Color32::from_rgb(52, 53, 54);
pub const ACCENT: Color32 = Color32::from_rgb(209, 91, 36);
pub const TEXT: Color32 = Color32::from_rgb(242, 243, 244);
pub const MUTED: Color32 = Color32::from_rgb(157, 161, 166);
pub const LABEL: Color32 = Color32::from_rgb(203, 206, 210);

pub const BRAND: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/icon1.rgba"));
const PRIVATE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/icon2.rgba"));

pub fn logo(p: &Painter, c: Pos2, r: f32, private: bool) {
    let ctx = p.ctx();
    let key = Id::new(("oxide-icon", private));
    let handle = ctx
        .data(|data| data.get_temp::<TextureHandle>(key))
        .unwrap_or_else(|| {
            let bytes = if private { PRIVATE } else { BRAND };
            let icon = ctx.load_texture(
                "oxide",
                ColorImage::from_rgba_unmultiplied([128, 128], bytes),
                TextureOptions::LINEAR,
            );
            ctx.data_mut(|data| data.insert_temp(key, icon.clone()));
            icon
        });
    p.image(
        handle.id(),
        Rect::from_center_size(c, Vec2::splat(r * 2.)),
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        Color32::WHITE,
    );
}

pub fn transition(ctx: &Context, id: Id, active: bool, seconds: f32) -> f32 {
    let t = ctx.animate_bool_with_time(id, active, seconds);
    t * t * (3. - 2. * t)
}

pub fn hover(res: &Response) -> f32 {
    transition(&res.ctx, res.id.with("hover"), res.hovered(), 0.14)
}

pub fn icon(ui: &mut Ui, rect: Rect, id: &str, label: &str, on: bool) -> bool {
    let res = ui
        .interact(rect, ui.id().with(id), Sense::click())
        .on_hover_text(label)
        .on_hover_cursor(CursorIcon::PointingHand);
    let p = ui.painter();
    let over = hover(&res);
    let active = transition(ui.ctx(), res.id.with("active"), on, 0.16);
    let alpha = lerp(17. * over..=30., active);
    p.rect_filled(
        rect.shrink(2. * (1. - over)),
        8,
        Color32::from_white_alpha(alpha as u8),
    );
    let color = LABEL
        .lerp_to_gamma(TEXT, over)
        .lerp_to_gamma(Color32::from_rgb(255, 154, 100), active);
    glyph(p, rect.center(), id, color);
    res.clicked()
}

pub fn glyph(p: &Painter, c: Pos2, id: &str, col: Color32) {
    let stroke = Stroke::new(1.35f32, col);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(
            pts.iter().map(|&(x, y)| c + vec2(x, y)).collect(),
            stroke,
        ));
    };
    match id {
        "menu" => {
            for y in [-5., 0., 5.] {
                line(&[(-6., y), (6., y)]);
            }
        }
        "search" => {
            p.circle_stroke(c - vec2(1., 1.), 5.7, stroke);
            line(&[(3., 3.), (7., 7.)]);
        }
        "up" => {
            line(&[(0., 7.), (0., -7.)]);
            line(&[(-6., -1.), (0., -7.), (6., -1.)]);
        }
        "help" => {
            p.circle_stroke(c, 7.5, stroke);
            p.text(
                c,
                Align2::CENTER_CENTER,
                "?",
                FontId::proportional(13.),
                col,
            );
        }
        "globe" => {
            p.circle_stroke(c, 7.3, stroke);
            line(&[(-7., 0.), (7., 0.)]);
            line(
                &(0..=24)
                    .map(|i| {
                        let a = i as f32 * std::f32::consts::TAU / 24.;
                        (3.2 * a.cos(), 7. * a.sin())
                    })
                    .collect::<Vec<_>>(),
            );
        }
        "back" | "forward" => {
            let d = if id == "back" { 1. } else { -1. };
            line(&[(0., -6.), (-6. * d, 0.), (0., 6.)]);
            line(&[(-6. * d, 0.), (7. * d, 0.)]);
        }
        "plus" => {
            line(&[(-6., 0.), (6., 0.)]);
            line(&[(0., -6.), (0., 6.)]);
        }
        "reload" => {
            line(
                &(0..=24)
                    .map(|i| {
                        let a = i as f32 * 0.224 + 0.35;
                        (7. * a.cos(), 7. * a.sin())
                    })
                    .collect::<Vec<_>>(),
            );
            line(&[(1., -3.5), (6.5, -3.5), (6.5, -9.)]);
        }
        "mark" => {
            let points = (0..=10)
                .map(|i| {
                    let a = i as f32 * std::f32::consts::PI / 5.;
                    let r = if i % 2 == 0 { 9. } else { 4.4 };
                    (r * a.sin(), -r * a.cos())
                })
                .collect::<Vec<_>>();
            line(&points);
        }
        "marks" => line(&[
            (-6., -7.),
            (6., -7.),
            (6., 8.),
            (0., 4.),
            (-6., 8.),
            (-6., -7.),
        ]),
        "files" => {
            line(&[(0., -8.), (0., 3.)]);
            line(&[(-5., -2.), (0., 3.), (5., -2.)]);
            line(&[(-7., 4.), (-7., 7.), (7., 7.), (7., 4.)]);
        }
        "private" => {
            line(&[
                (0., -8.),
                (7., -5.),
                (6., 3.),
                (0., 8.),
                (-6., 3.),
                (-7., -5.),
                (0., -8.),
            ]);
            line(&[(-3., 0.), (-1., 2.), (3., -2.)]);
        }
        _ => {
            line(&[(-4., -4.), (4., 4.)]);
            line(&[(4., -4.), (-4., 4.)]);
        }
    }
}
