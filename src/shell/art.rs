//! Procedural dusk landscape. No wallpaper textures or animation loop.
use egui::*;

pub const INK: Color32 = Color32::from_rgb(16, 19, 30);
pub const BAR: Color32 = Color32::from_rgb(29, 33, 48);
pub const LILAC: Color32 = Color32::from_rgb(191, 176, 255);
pub const TEXT: Color32 = Color32::from_rgb(239, 241, 255);
pub const MUTED: Color32 = Color32::from_rgb(162, 171, 200);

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
fn gradient(p: &Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut m = Mesh::default();
    for v in [r.left_top(), r.right_top()] {
        m.colored_vertex(v, top)
    }
    for v in [r.left_bottom(), r.right_bottom()] {
        m.colored_vertex(v, bottom)
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    p.add(m);
}

pub fn sky(p: &Painter, r: Rect, private: bool) {
    let rgb = Color32::from_rgb;
    let pos = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    let violet = if private {
        rgb(65, 49, 102)
    } else {
        rgb(59, 63, 118)
    };
    let horizon = if private {
        rgb(175, 109, 193)
    } else {
        rgb(255, 154, 129)
    };
    gradient(
        p,
        Rect::from_min_max(r.min, pos(1., 0.55)),
        rgb(15, 19, 41),
        violet,
    );
    gradient(
        p,
        Rect::from_min_max(pos(0., 0.55), pos(1., 0.83)),
        violet,
        horizon,
    );
    gradient(p, Rect::from_min_max(pos(0., 0.83), r.max), horizon, INK);
    let mut seed = 142u32;
    let mut rand = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.
    };
    for _ in 0..230 {
        let (x, y) = (rand(), rand() * 0.67);
        let a = rand();
        let c = pos(x, y);
        p.circle_filled(
            c,
            0.3 + a * a * 0.9,
            Color32::from_white_alpha((a * 152.) as u8),
        );
        if a > 0.97 {
            for d in [vec2(0., 3.8), vec2(2.6, 0.)] {
                p.line_segment(
                    [c - d, c + d],
                    Stroke::new(0.7f32, Color32::from_white_alpha(120)),
                );
            }
        }
    }
    let sun = pos(0.73, 0.78);
    let radius = r.height() * 0.064;
    for i in (0..20).rev() {
        p.circle_filled(
            sun,
            radius * (1. + i as f32 * 0.13),
            Color32::from_rgba_unmultiplied(255, 170, 130, 6),
        );
    }
    p.circle_filled(sun, radius, rgb(255, 218, 176));
    for (layer, color) in [
        rgb(118, 89, 145),
        rgb(79, 67, 123),
        rgb(48, 48, 92),
        rgb(28, 32, 63),
        rgb(16, 21, 40),
    ]
    .into_iter()
    .enumerate()
    {
        let mut m = Mesh::default();
        let k = layer as f32;
        let mut noise = 0.;
        for i in 0..=420 {
            let x = i as f32 / 420.;
            noise = noise * 0.84 + (rand() - 0.5) * 0.009;
            let peak = (x - 0.62).abs() * 0.32;
            let y = 0.845 + k * 0.045 - peak
                + (x * 12. + k * 1.6).sin() * 0.043
                + (x * 36. + k * 5.).cos() * 0.017
                + (x * 71. + k).sin() * 0.007
                + noise;
            m.colored_vertex(pos(x, y), color);
            m.colored_vertex(pos(x, 1.1), INK);
            if i > 0 {
                let n = i * 2;
                m.add_triangle(n - 2, n - 1, n);
                m.add_triangle(n, n - 1, n + 1);
            }
        }
        p.add(m);
    }
}

pub fn icon(ui: &mut Ui, rect: Rect, id: &str, label: &str, on: bool) -> bool {
    let res = ui
        .interact(rect, ui.id().with(id), Sense::click())
        .on_hover_text(label)
        .on_hover_cursor(CursorIcon::PointingHand);
    let p = ui.painter();
    if res.hovered() || on {
        p.rect_filled(rect, 8, Color32::from_white_alpha(if on { 30 } else { 17 }));
    }
    let c = rect.center();
    let col = if on { LILAC } else { TEXT };
    let stroke = Stroke::new(1.7f32, col);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(
            pts.iter().map(|&(x, y)| c + vec2(x, y)).collect(),
            stroke,
        ));
    };
    match id {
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
    res.clicked()
}
