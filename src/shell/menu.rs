use super::{Drawer, Profile, art::*};
use egui::*;

#[derive(Default)]
pub(super) struct Menu {
    pub menu: bool,
    pub help: bool,
}

fn row(ui: &mut Ui, r: Rect, id: &str, label: &str, active: bool) -> Response {
    let response = ui
        .interact(r, ui.id().with(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let p = ui.painter();
    let t = transition(
        ui.ctx(),
        response.id.with("row"),
        active || response.hovered(),
        0.13,
    );
    p.rect_filled(r, 10, SURFACE.lerp_to_gamma(HOVER, t));
    let col = LABEL.lerp_to_gamma(TEXT, t);
    glyph(p, r.left_center() + vec2(19., 0.), id, col);
    p.text(
        r.left_center() + vec2(38., 0.),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(15.),
        col,
    );
    response
}

fn title(private: bool) -> &'static str {
    if private {
        "Приватный профиль"
    } else {
        "Личный профиль"
    }
}

impl Menu {
    pub fn close(&mut self) {
        self.menu = false;
        self.help = false;
    }

    pub fn popup(
        &mut self,
        ctx: &Context,
        profile: &mut Profile,
        drawer: &mut Option<Drawer>,
        file: &mut String,
    ) -> bool {
        let open = transition(ctx, Id::new("menu-open"), self.menu, 0.17);
        let help = transition(ctx, Id::new("help-open"), self.menu && self.help, 0.15);
        if open <= 0. && !self.menu {
            return false;
        }
        let mut toggle = false;
        let mut dismiss = false;
        let rect = ctx.content_rect();
        let pos = pos2(rect.right() - 284., rect.top() + 89. - 9. * (1. - open));
        let menu = Area::new(Id::new("profile-menu"))
            .order(Order::Foreground)
            .interactable(self.menu)
            .fixed_pos(pos)
            .default_size(vec2(274., 232.))
            .movable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_opacity(open);
                if !self.menu {
                    ui.disable();
                }
                let (r, _) = ui.allocate_exact_size(vec2(274., 232.), Sense::hover());
                let p = ui.painter().clone();
                p.rect_filled(r, 19, SURFACE);
                let at = |y| Rect::from_min_size(r.min + vec2(8., y), vec2(258., 36.));
                p.text(
                    r.min + vec2(18., 24.),
                    Align2::LEFT_CENTER,
                    title(profile.private),
                    FontId::proportional(16.),
                    TEXT,
                );
                p.text(
                    r.min + vec2(18., 44.),
                    Align2::LEFT_CENTER,
                    if profile.private {
                        "Только в памяти"
                    } else {
                        "На этом устройстве"
                    },
                    FontId::proportional(13.),
                    MUTED,
                );
                for y in [65., 179.] {
                    p.hline(
                        r.left() + 16. ..=r.right() - 16.,
                        r.top() + y,
                        Stroke::new(1.0f32, Color32::from_gray(63)),
                    );
                }
                for (y, id, label, kind) in [
                    (69., "marks", "Закладки", Drawer::Marks),
                    (105., "files", "Загрузки", Drawer::Downloads),
                ] {
                    let item = row(ui, at(y), id, label, false);
                    if item.hovered() {
                        self.help = false;
                    }
                    if item.clicked() {
                        *drawer = Some(kind);
                        file.clone_from(&profile.tab().input);
                        dismiss = true;
                    }
                }
                let private = row(
                    ui,
                    at(141.),
                    "private",
                    if profile.private {
                        "Завершить сеанс"
                    } else {
                        "Приватный режим"
                    },
                    false,
                );
                if private.hovered() {
                    self.help = false;
                }
                toggle = private.clicked();
                let help = row(ui, at(186.), "help", "Справка", self.help);
                glyph(&p, at(186.).right_center() - vec2(16., 0.), "back", LABEL);
                if help.hovered() || help.clicked() {
                    self.help = true;
                }
            });
        let mut bounds = menu.response.rect;
        if help > 0. || self.help {
            let child = Area::new(Id::new("help-menu"))
                .order(Order::Foreground)
                .interactable(self.menu && self.help)
                .fixed_pos(pos + vec2(-304. + 8. * (1. - help), 0.))
                .default_size(vec2(300., 269.))
                .movable(false)
                .fade_in(false)
                .show(ctx, |ui| {
                    ui.set_opacity(help.min(open));
                    let (r, _) = ui.allocate_exact_size(vec2(300., 269.), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(r, 19, SURFACE);
                    p.text(
                        r.min + vec2(18., 23.),
                        Align2::LEFT_CENTER,
                        "Горячие клавиши",
                        FontId::proportional(14.),
                        MUTED,
                    );
                    for (i, (name, key)) in [
                        ("Новая вкладка", "Ctrl+T"),
                        ("Закрыть вкладку", "Ctrl+W"),
                        ("Адресная строка", "Ctrl+L"),
                        ("Добавить закладку", "Ctrl+D"),
                        ("Панель закладок", "Ctrl+B"),
                        ("Приватный режим", "Ctrl+Shift+N"),
                    ]
                    .iter()
                    .enumerate()
                    {
                        let y = r.top() + 54. + i as f32 * 30.;
                        p.text(
                            pos2(r.left() + 18., y),
                            Align2::LEFT_CENTER,
                            *name,
                            FontId::proportional(15.),
                            TEXT,
                        );
                        p.text(
                            pos2(r.right() - 18., y),
                            Align2::RIGHT_CENTER,
                            *key,
                            FontId::proportional(14.),
                            MUTED,
                        );
                    }
                    p.hline(
                        r.left() + 16. ..=r.right() - 16.,
                        r.bottom() - 45.,
                        Stroke::new(1.0f32, Color32::from_gray(63)),
                    );
                    p.text(
                        r.left_bottom() + vec2(18., -23.),
                        Align2::LEFT_CENTER,
                        concat!("Oxide Browser  ", env!("CARGO_PKG_VERSION")),
                        FontId::proportional(14.),
                        LABEL,
                    );
                });
            bounds = bounds.union(child.response.rect);
        }
        if toggle
            || dismiss
            || ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer.interact_pos().is_some_and(|p| {
                        !bounds.contains(p)
                            && !(p.x > rect.right() - 40. && (49.0..81.).contains(&p.y))
                    })
            })
        {
            self.close();
        }
        toggle
    }
}
