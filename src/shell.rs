mod art;
mod canvas;
mod forms;
mod menu;
pub(crate) mod model;
mod pictures;
mod session;
#[cfg(test)]
mod tests;
mod view;
mod window;

use art::*;
use egui_winit::egui::*;
use model::Profile;
use oxide_browser::{Action, Url};
use std::{path::PathBuf, sync::mpsc, time::Duration};

#[derive(PartialEq, Clone, Copy)]
enum Drawer {
    Marks,
    Downloads,
}

struct Browser {
    normal: Profile,
    private: Option<Profile>,
    drawer: Option<Drawer>,
    query: String,
    download_url: String,

    dir: PathBuf,
    tx: mpsc::Sender<String>,
    errors: mpsc::Receiver<()>,
    notice: Option<&'static str>,
    generation: u64,
    menu: menu::Menu,
    hide_marks: bool,
}

pub fn run() -> Result<(), String> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let path = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"))
        .join("Oxide/session.txt");
    let mut normal = Profile::new(false).map_err(|_| "Network startup failed".to_owned())?;
    let mut notice = None;
    match session::read(&path) {
        Ok(data) => {
            if session::restore(&mut normal, &data).is_none() {
                notice = Some("Не удалось восстановить сессию");
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => notice = Some("Не удалось прочитать профиль"),
    }
    if normal.tab().sleeping {
        normal.go(Action::Reload);
    }
    let (tx, rx) = mpsc::channel();
    let (fail, errors) = mpsc::channel();
    let writer = std::thread::spawn(move || session::writer(&path, rx, fail));
    let app = Browser {
        normal,
        private: None,
        drawer: None,
        query: String::new(),
        download_url: String::new(),

        dir: home.join("Downloads/Oxide"),
        tx,
        errors,
        notice,
        generation: 0,
        menu: menu::Menu::default(),
        hide_marks: false,
    };
    let result = window::run(app);
    let _ = writer.join();
    result
}

#[cfg(windows)]
fn system_font() -> Option<&'static [u8]> {
    static FONT: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();
    FONT.get_or_init(|| {
        let root = PathBuf::from(std::env::var_os("SystemRoot")?);
        let bytes = std::fs::read(root.join("Fonts/segoeui.ttf")).ok()?;
        ab_glyph::FontRef::try_from_slice(&bytes).ok()?;
        Some(bytes)
    })
    .as_deref()
}

fn theme(ctx: &Context) {
    #[cfg(windows)]
    if let Some(bytes) = system_font() {
        let mut fonts = FontDefinitions::default();
        let name = "Segoe UI".to_owned();
        fonts
            .font_data
            .insert(name.clone(), FontData::from_static(bytes).into());
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, name);
        ctx.set_fonts(fonts);
    }
    let mut visuals = Visuals::dark();
    visuals.override_text_color = Some(TEXT);
    visuals.weak_text_color = Some(MUTED);
    visuals.selection.bg_fill = Color32::from_rgb(130, 62, 33);
    visuals.window_fill = SURFACE;
    visuals.panel_fill = BAR;
    visuals.widgets.inactive.bg_fill = LINE;
    visuals.widgets.hovered.bg_fill = HOVER;
    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0f32, LINE);
    ctx.set_visuals(visuals);
}

fn window_icon() -> IconData {
    IconData {
        rgba: BRAND.to_vec(),
        width: 128,
        height: 128,
    }
}
fn tabs(ui: &mut Ui, profile: &mut Profile) -> bool {
    let r = ui.max_rect();
    let p = ui.painter().clone();
    p.rect_filled(r, 0, INK);
    let available = (r.width() - 252.).max(96.);
    let width = (available / profile.tabs.len() as f32).clamp(96., 218.);
    let count = (available / width).floor().max(1.) as usize;
    let start = (profile.active + 1).saturating_sub(count);
    let mut change = None;
    let mut close = None;
    let mut x = r.left() + 8.;
    for (i, t) in profile.tabs.iter().enumerate().skip(start).take(count) {
        let area = Rect::from_min_size(pos2(x, r.top() + 6.), vec2(width - 3., 34.));
        let response = ui.interact(area, ui.id().with(("tab", i)), Sense::click());
        if response.clicked() {
            change = Some(i);
        }
        if response.middle_clicked() {
            close = Some(i);
        }
        let active = transition(
            ui.ctx(),
            response.id.with("selected"),
            profile.active == i,
            0.19,
        );
        let base = INK.lerp_to_gamma(Color32::from_gray(36), hover(&response));
        p.rect_filled(area, 10, base.lerp_to_gamma(SURFACE, active));
        let c = area.left_center();
        let site = c + vec2(17., 0.);
        if t.load.is_some() {
            p.circle_filled(site, 4., ACCENT);
        } else if t.nav.current().is_some() {
            glyph(&p, site, "globe", MUTED);
        } else {
            logo(&p, site, 9., profile.private);
        }
        let mut clip = area;
        clip.max.x -= 28.;
        p.with_clip_rect(clip).text(
            c + vec2(33., 0.),
            Align2::LEFT_CENTER,
            t.label(),
            FontId::proportional(14.),
            TEXT,
        );
        ui.push_id(i, |ui| {
            if icon(
                ui,
                Rect::from_center_size(area.right_center() - vec2(16., 0.), Vec2::splat(22.)),
                "close",
                "Закрыть вкладку",
                false,
            ) {
                close = Some(i);
            }
        });
        x += width;
    }
    let add = icon(
        ui,
        Rect::from_center_size(pos2(x + 17., r.center().y + 2.), Vec2::splat(29.)),
        "plus",
        "Новая вкладка · Ctrl+T",
        false,
    );
    if add {
        profile.add()
    } else if let Some(i) = close {
        profile.close(i)
    } else if let Some(i) = change {
        profile.select(i)
    }
    let overflow = profile.tabs.len() > count;
    if overflow {
        let n = profile.tabs.len();
        let area = Rect::from_min_size(pos2(x + 35., r.top() + 7.), vec2(47., 28.));
        if ui
            .put(area, Button::new(format!("{}/{n}", profile.active + 1)))
            .on_hover_text("Следующая вкладка · Ctrl+Tab")
            .clicked()
        {
            let next = (profile.active + 1) % n;
            change = Some(next);
            profile.select(next);
        }
    }
    window::controls(ui, r, x + if overflow { 84. } else { 34. });
    add || close.is_some() || change.is_some()
}

fn bookmarks(ui: &mut Ui, profile: &mut Profile, drawer: &mut Option<Drawer>) {
    let r = ui.max_rect();
    let mut x = r.left() + 8.;
    let p = ui.painter().clone();
    let mut open = None;
    for (i, url) in profile.marks.iter().enumerate() {
        let name = url.host_str().unwrap_or_default();
        let title = p.layout_no_wrap(name.into(), FontId::proportional(13.), LABEL);
        let width = (title.size().x + 36.).min(172.);
        if x + width > r.right() - 38. {
            break;
        }
        let area = Rect::from_min_size(pos2(x, r.top()), vec2(width, 26.));
        let res = ui
            .interact(area, ui.id().with(i), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        p.rect_filled(area, 7, BAR.lerp_to_gamma(SURFACE, hover(&res)));
        glyph(&p, area.left_center() + vec2(13., 0.), "globe", MUTED);
        p.with_clip_rect(area)
            .galley(area.min + vec2(27., 5.), title, LABEL);
        if res.clicked() {
            open = Some(url.clone());
        }
        x += width + 3.;
    }
    if let Some(url) = open {
        profile.go(Action::Open(url.as_str()));
    }
    let area = Rect::from_min_size(
        pos2(x, r.top()),
        vec2(if profile.marks.is_empty() { 140. } else { 30. }, 26.),
    );
    let res = ui
        .interact(area, ui.id().with("all"), Sense::click())
        .on_hover_text("Все закладки");
    p.rect_filled(area, 7, BAR.lerp_to_gamma(SURFACE, hover(&res)));
    glyph(&p, area.left_center() + vec2(13., 0.), "marks", LABEL);
    if profile.marks.is_empty() {
        p.text(
            area.left_center() + vec2(28., 0.),
            Align2::LEFT_CENTER,
            "Все закладки",
            FontId::proportional(13.),
            LABEL,
        );
    }
    if res.clicked() {
        *drawer = (*drawer != Some(Drawer::Marks)).then_some(Drawer::Marks);
    }
}

fn toolbar(
    ui: &mut Ui,
    profile: &mut Profile,
    menu: &mut menu::Menu,
    drawer: &mut Option<Drawer>,
    file: &mut String,
) -> bool {
    let r = ui.max_rect();
    let p = ui.painter().clone();
    p.rect_filled(r, 0, BAR);
    let at = |x: f32| {
        Rect::from_center_size(
            pos2(
                if x < 0. { r.right() + x } else { r.left() + x },
                r.center().y,
            ),
            Vec2::splat(32.),
        )
    };
    if icon(ui, at(24.), "back", "Назад", false) {
        profile.go(Action::Back)
    }
    if icon(ui, at(60.), "forward", "Вперёд", false) {
        profile.go(Action::Forward)
    }
    if profile.tab().load.is_some() {
        if icon(ui, at(96.), "stop", "Остановить", false) {
            profile.current().stop()
        }
    } else if icon(ui, at(96.), "reload", "Обновить · Ctrl+R", false) {
        profile.go(Action::Reload)
    }
    #[cfg(windows)]
    if ui
        .put(
            Rect::from_center_size(at(143.).center(), vec2(46., 30.)),
            Button::new("Web"),
        )
        .on_hover_text("Открыть адрес в отдельном окне WebView2 с JavaScript и временным профилем")
        .clicked()
        && let Some(url) = model::address(&profile.tab().input)
    {
        crate::web::launch(url);
    }
    let field = Rect::from_min_max(
        pos2(
            r.left() + (r.width() * 0.10).max(if cfg!(windows) { 174. } else { 120. }),
            r.top() + 4.,
        ),
        pos2(r.right() - (r.width() * 0.10).max(120.), r.bottom() - 4.),
    );
    p.rect_filled(field, 11, Color32::from_rgb(36, 37, 38));
    let bookmarked = profile
        .tab()
        .nav
        .current()
        .is_some_and(|url| profile.marks.contains(url));
    if icon(
        ui,
        at(field.right() - r.left() - 22.),
        "mark",
        "Закладка · Ctrl+D",
        bookmarked,
    ) {
        profile.bookmark();
    }
    let mut input = field.shrink2(vec2(17., 6.));
    input.max.x -= 28.;
    let res = ui.put(
        input,
        TextEdit::singleline(&mut profile.current().input)
            .id_salt("url")
            .char_limit(8192)
            .frame(Frame::NONE)
            .font(FontId::proportional(15.))
            .hint_text(
                RichText::new("Поиск или адрес сайта")
                    .size(14.)
                    .color(MUTED),
            ),
    );
    if ui.input(|i| i.modifiers.command && i.key_pressed(Key::L)) {
        res.request_focus();
        if let Some(mut state) = TextEdit::load_state(ui.ctx(), res.id) {
            use egui::text::{CCursor, CCursorRange};
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(0),
                CCursor::new(profile.tab().input.chars().count()),
            )));
            state.store(ui.ctx(), res.id);
        }
    }
    let focus = transition(ui.ctx(), res.id.with("focus"), res.has_focus(), 0.16);
    if focus > 0. {
        p.rect_stroke(
            field,
            11,
            Stroke::new(1.2f32, ACCENT.gamma_multiply(focus)),
            StrokeKind::Inside,
        );
    }
    if res.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
        profile.submit();
    }
    if icon(
        ui,
        at(-96.),
        "files",
        "Загрузки",
        *drawer == Some(Drawer::Downloads),
    ) {
        *drawer = (*drawer != Some(Drawer::Downloads)).then_some(Drawer::Downloads);
        file.clone_from(&profile.tab().input);
    }
    if icon(ui, at(-24.), "menu", "Меню", menu.menu) {
        menu.menu = !menu.menu;
        menu.help = false;
    }
    icon(ui, at(-60.), "private", "Приватный режим", profile.private)
}

fn drawer_view(
    ui: &mut Ui,
    profile: &mut Profile,
    kind: Drawer,
    file: &mut String,
    dir: &std::path::Path,
) {
    ui.add_space(12.);
    match kind {
        Drawer::Marks => {
            ui.heading("Закладки");
            ui.add_space(14.);
            if profile.marks.is_empty() {
                ui.label("Нажмите звезду рядом с адресом страницы.");
            }
            let mut remove = None;
            let mut open = None;
            ScrollArea::vertical().show(ui, |ui| {
                for (i, url) in profile.marks.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.small_button("×").on_hover_text("Убрать").clicked() {
                            remove = Some(i)
                        }
                        if ui
                            .add_sized(
                                [241., 32.],
                                Button::new(url.host_str().unwrap_or_default()).truncate(),
                            )
                            .on_hover_text(url.path())
                            .clicked()
                        {
                            open = Some(url.clone());
                        }
                    });
                }
            });
            if let Some(i) = remove {
                profile.marks.remove(i);
                profile.dirty = true;
            }
            if let Some(url) = open {
                profile.go(Action::Open(url.as_str()));
            }
        }
        Drawer::Downloads => {
            ui.heading("Загрузки");
            ui.add_space(10.);
            ui.label("Прямая ссылка на файл");
            ui.add(
                TextEdit::singleline(file)
                    .char_limit(8192)
                    .desired_width(270.),
            );
            if profile.private {
                ui.colored_label(ACCENT, "Файл останется на диске.");
            }
            let url = Url::parse(file.trim()).ok().filter(model::allowed);
            if ui
                .add_enabled(url.is_some(), Button::new("Скачать"))
                .clicked()
                && let Some(url) = url
            {
                profile.download(url, dir.to_owned());
            }
            ui.small(dir.to_string_lossy());
            ui.separator();
            ScrollArea::vertical().show(ui, |ui| {
                for item in &mut profile.downloads {
                    ui.label(item.path.file_name().unwrap_or_default().to_string_lossy());
                    ui.horizontal(|ui| {
                        ui.colored_label(MUTED, &item.status);
                        if item.load.is_some() && ui.button("Отменить").clicked() {
                            item.load = None;
                            item.status = "Отменено".into();
                        }
                    });
                    ui.separator();
                }
            });
        }
    }
}

impl Browser {
    fn draw(&mut self, root: &mut Ui) {
        let context = root.ctx().clone();
        let ctx = &context;
        let busy = self.normal.tick() | self.private.as_mut().is_some_and(Profile::tick);
        if busy {
            ctx.request_repaint_after(Duration::from_millis(32));
        }
        if self.errors.try_recv().is_ok() {
            self.notice = Some("Не удалось записать сессию");
        }
        let profile = self.private.as_mut().unwrap_or(&mut self.normal);
        let shortcut = |key| ctx.input(|i| i.modifiers.command && i.key_pressed(key));
        let mut changed = false;
        if shortcut(Key::T) {
            profile.add();
            changed = true
        }
        if shortcut(Key::W) {
            profile.close(profile.active);
            changed = true
        }
        if shortcut(Key::Tab) {
            let n = profile.tabs.len();
            let step = if ctx.input(|i| i.modifiers.shift) {
                n - 1
            } else {
                1
            };
            profile.select((profile.active + step) % n);
            changed = true
        }
        if shortcut(Key::D) {
            profile.bookmark()
        }
        if shortcut(Key::R) {
            profile.go(Action::Reload)
        }
        if ctx.input(|i| i.modifiers.alt && i.key_pressed(Key::ArrowLeft)) {
            profile.go(Action::Back)
        }
        if ctx.input(|i| i.modifiers.alt && i.key_pressed(Key::ArrowRight)) {
            profile.go(Action::Forward)
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.menu.menu {
                self.menu.close();
            } else if self.drawer.is_some() {
                self.drawer = None
            } else {
                profile.current().stop();
            }
            self.notice = None;
        }
        if shortcut(Key::B) {
            self.hide_marks = !self.hide_marks;
        }
        Panel::top("tabs")
            .exact_size(44.)
            .frame(Frame::NONE)
            .show_inside(root, |ui| {
                changed |= tabs(ui, profile);
            });
        if changed {
            self.query.clear();

            self.generation += 1;
        }
        let mut toggle = false;
        Panel::top("toolbar")
            .exact_size(42.)
            .frame(Frame::NONE)
            .show_inside(root, |ui| {
                ui.push_id(self.generation, |ui| {
                    toggle = toolbar(
                        ui,
                        profile,
                        &mut self.menu,
                        &mut self.drawer,
                        &mut self.download_url,
                    );
                });
            });
        if !self.hide_marks {
            Panel::top("marks")
                .exact_size(30.)
                .frame(Frame::NONE.fill(BAR))
                .show_inside(root, |ui| bookmarks(ui, profile, &mut self.drawer));
        }
        toggle |= self
            .menu
            .popup(ctx, profile, &mut self.drawer, &mut self.download_url);
        if toggle || shortcut(Key::N) && ctx.input(|i| i.modifiers.shift) {
            self.menu.close();
            if self.private.is_some() {
                self.private = None;
            } else {
                match Profile::new(true) {
                    Ok(p) => self.private = Some(p),
                    Err(_) => self.notice = Some("Ошибка профиля"),
                }
            }
            self.generation += 1;

            self.drawer = None;
            self.download_url.clear();
            self.query.clear();
            ctx.request_repaint();
            return;
        }
        let profile = self.private.as_mut().unwrap_or(&mut self.normal);
        if let Some(drawer) = self.drawer {
            Panel::right("drawer")
                .exact_size(290.)
                .frame(Frame::NONE.fill(SURFACE).inner_margin(12).corner_radius(18))
                .resizable(false)
                .show_inside(root, |ui| {
                    ui.push_id(self.generation, |ui| {
                        drawer_view(ui, profile, drawer, &mut self.download_url, &self.dir)
                    });
                });
        }
        if let Some(msg) = self.notice.or(profile.tab().error.as_deref()) {
            Panel::top("error").show_inside(root, |ui| {
                ui.colored_label(Color32::LIGHT_RED, msg);
            });
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(BAR))
            .show_inside(root, |ui| {
                if profile.tab().doc.is_some() {
                    let result = profile.current().forms.show(ui);
                    if let Some(url) = result.target {
                        profile.go(Action::Open(url.as_str()));
                    }
                    if result.active {
                        profile.current().focus = None;
                    }
                    view::page(ui, profile);
                } else {
                    ui.push_id(self.generation, |ui| {
                        view::home(ui, profile, &mut self.query)
                    });
                }
            });
        if profile.tabs.iter().any(|t| t.load.is_some())
            || profile.downloads.iter().any(|d| d.load.is_some())
        {
            ctx.request_repaint_after(Duration::from_millis(32));
        }
        window::edges(ctx);
        if self.normal.dirty {
            self.normal.dirty = false;
            if let Some(data) = session::snapshot(&self.normal) {
                let _ = self.tx.send(data);
            }
        }
    }
}
