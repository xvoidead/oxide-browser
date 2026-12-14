mod art;
mod forms;
pub(crate) mod model;
mod session;
#[cfg(test)]
mod tests;
mod view;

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
    focus: i32,
    dir: PathBuf,
    tx: mpsc::Sender<String>,
    errors: mpsc::Receiver<()>,
    notice: Option<&'static str>,
    generation: u64,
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
        focus: 0,
        dir: home.join("Downloads/Oxide"),
        tx,
        errors,
        notice,
        generation: 0,
    };
    let mut opts = egui_software_backend::SoftwareBackendAppConfiguration::new().viewport_builder(
        ViewportBuilder::default()
            .with_title("Oxide")
            .with_inner_size([1120., 740.])
            .with_min_inner_size([680., 540.])
            .with_icon(window_icon()),
    );
    opts.caching = false;
    let mut app = Some(app);
    let result = egui_software_backend::run_app_with_software_backend(opts, move |ctx| {
        let mut visuals = Visuals::dark();
        visuals.override_text_color = Some(TEXT);
        visuals.selection.bg_fill = Color32::from_rgb(93, 78, 160);
        visuals.window_fill = BAR;
        ctx.set_visuals(visuals);
        app.take().expect("single window")
    });
    let _ = writer.join();
    result.map_err(|e| format!("{e:?}"))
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
    logo(&p, r.left_center() + vec2(23., 0.), 13., profile.private);
    let width = ((r.width() - 110.) / profile.tabs.len() as f32).clamp(104., 209.);
    let count = ((r.width() - 100.) / width).floor() as usize;
    let start = (profile.active + 1).saturating_sub(count);
    let mut change = None;
    let mut close = None;
    let mut x = r.left() + 47.;
    for (i, t) in profile.tabs.iter().enumerate().skip(start).take(count) {
        let area = Rect::from_min_size(pos2(x, r.top() + 6.), vec2(width - 3., 34.));
        let response = ui.interact(area, ui.id().with(("tab", i)), Sense::click());
        if response.clicked() {
            change = Some(i);
        }
        if response.middle_clicked() {
            close = Some(i);
        }
        if profile.active == i || response.hovered() {
            p.rect_filled(
                area,
                CornerRadius {
                    nw: 10,
                    ne: 10,
                    sw: 0,
                    se: 0,
                },
                if profile.active == i {
                    BAR
                } else {
                    Color32::from_white_alpha(12)
                },
            );
        }
        let c = area.left_center();
        let col = if profile.private {
            Color32::from_rgb(238, 143, 249)
        } else {
            LILAC
        };
        if t.load.is_some() {
            p.circle_filled(c + vec2(15., 0.), 4., col);
        } else {
            p.circle_stroke(
                c + vec2(15., 0.),
                4.,
                Stroke::new(1.6f32, if t.sleeping { MUTED } else { col }),
            );
        }
        let mut clip = area;
        clip.max.x -= 28.;
        p.with_clip_rect(clip).text(
            c + vec2(27., 0.),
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
    if profile.tabs.len() > count {
        let n = profile.tabs.len();
        let area = Rect::from_min_size(pos2(r.right() - 51., r.top() + 7.), vec2(47., 28.));
        if ui
            .put(area, Button::new(format!("{}/{n}", profile.active + 1)))
            .on_hover_text("Следующая вкладка · Ctrl+Tab")
            .clicked()
        {
            profile.select((profile.active + 1) % n);
        }
    }
    add || close.is_some() || change.is_some()
}

fn toolbar(
    ui: &mut Ui,
    profile: &mut Profile,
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
            r.left() + if cfg!(windows) { 172. } else { 120. },
            r.top() + 8.,
        ),
        pos2(r.right() - 127., r.bottom() - 8.),
    );
    p.rect_filled(field, 18, INK);
    let bookmarked = profile
        .tab()
        .nav
        .current()
        .is_some_and(|url| profile.marks.contains(url));
    if icon(ui, at(-149.), "mark", "Закладка · Ctrl+D", bookmarked) {
        profile.bookmark();
    }
    let mut input = field.shrink2(vec2(17., 8.));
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
    if res.has_focus() {
        p.rect_stroke(field, 18, Stroke::new(1.2f32, LILAC), StrokeKind::Inside);
    }
    if res.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
        profile.submit();
    }
    for (x, id, label, kind) in [
        (-98., "marks", "Закладки", Drawer::Marks),
        (-62., "files", "Загрузки", Drawer::Downloads),
    ] {
        let active = *drawer == Some(kind);
        if icon(ui, at(x), id, label, active) {
            *drawer = (!active).then_some(kind);
            if kind == Drawer::Downloads {
                file.clone_from(&profile.tab().input);
            }
        }
    }
    icon(
        ui,
        at(-24.),
        "private",
        if profile.private {
            "Завершить приватную сессию"
        } else {
            "Приватный профиль"
        },
        profile.private,
    )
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
                ui.colored_label(LILAC, "Файл останется на диске.");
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

impl egui_software_backend::App for Browser {
    fn ui(&mut self, root: &mut Ui, _: &mut egui_software_backend::SoftwareBackend) {
        self.draw(root);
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
            profile.current().stop();
            self.drawer = None;
            self.notice = None;
        }
        let top = |id, height| Panel::top(id).exact_size(height).frame(Frame::NONE);
        top("tabs", 40.).show_inside(root, |ui| changed |= tabs(ui, profile));
        if changed {
            self.query.clear();
            self.focus = 0;
            self.generation += 1;
        }
        let mut toggle = false;
        top("toolbar", 52.).show_inside(root, |ui| {
            ui.push_id(self.generation, |ui| {
                toggle = toolbar(ui, profile, &mut self.drawer, &mut self.download_url);
            });
        });
        if toggle || shortcut(Key::N) && ctx.input(|i| i.modifiers.shift) {
            if self.private.is_some() {
                self.private = None;
            } else {
                match Profile::new(true) {
                    Ok(p) => self.private = Some(p),
                    Err(_) => self.notice = Some("Ошибка профиля"),
                }
            }
            self.generation += 1;
            self.focus = 0;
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
            .frame(Frame::NONE.fill(INK))
            .show_inside(root, |ui| {
                if profile.tab().doc.is_some() {
                    let result = profile.current().forms.show(ui);
                    if let Some(url) = result.target {
                        profile.go(Action::Open(url.as_str()));
                    }
                    if result.active {
                        self.focus = 0;
                    }
                    view::page(ui, profile, &mut self.focus);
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
        if self.normal.dirty {
            self.normal.dirty = false;
            if let Some(data) = session::snapshot(&self.normal) {
                let _ = self.tx.send(data);
            }
        }
    }
}
