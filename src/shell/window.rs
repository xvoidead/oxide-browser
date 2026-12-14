use super::{Browser, HOVER, TEXT, theme, window_icon};
use egui::*;
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use std::{num::NonZeroU32, sync::Arc, time::Instant};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

type Error = Box<dyn std::error::Error>;

struct Desktop {
    browser: Browser,
    frame: Option<FrameState>,
    repaint: Option<Instant>,
    error: Option<Error>,
}

struct FrameState {
    window: Arc<Window>,
    surface: softbuffer::Surface<Arc<Window>, Arc<Window>>,
    input: egui_winit::State,
    renderer: EguiSoftwareRender,
}

pub fn run(browser: Browser) -> Result<(), String> {
    let events = EventLoop::new().map_err(|e| e.to_string())?;
    let mut desktop = Desktop {
        browser,
        frame: None,
        repaint: None,
        error: None,
    };
    events.run_app(&mut desktop).map_err(|e| e.to_string())?;
    desktop.error.map_or(Ok(()), |e| Err(e.to_string()))
}

impl FrameState {
    fn new(events: &ActiveEventLoop) -> Result<Self, Error> {
        let ctx = Context::default();
        theme(&ctx);
        let viewport = ViewportBuilder::default()
            .with_title("Oxide")
            .with_inner_size([1120., 740.])
            .with_min_inner_size([680., 540.])
            .with_decorations(false)
            .with_icon(window_icon());
        let window = Arc::new(egui_winit::create_window(&ctx, events, &viewport)?);
        let display = softbuffer::Context::new(window.clone())?;
        let surface = softbuffer::Surface::new(&display, window.clone())?;
        let input = egui_winit::State::new(
            ctx,
            ViewportId::ROOT,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            window.theme(),
            None,
        );
        window.request_redraw();
        Ok(Self {
            window,
            surface,
            input,
            renderer: EguiSoftwareRender::new(ColorFieldOrder::Bgra).with_caching(false),
        })
    }

    fn draw(
        &mut self,
        app: &mut Browser,
        events: &ActiveEventLoop,
    ) -> Result<Option<Instant>, Error> {
        let w = &self.window;
        let size = w.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return Ok(None);
        };
        let ctx = self.input.egui_ctx().clone();
        let mut raw = self.input.take_egui_input(w);
        let info = raw.viewports.entry(ViewportId::ROOT).or_default();
        egui_winit::update_viewport_info(info, &ctx, w, true);
        info.maximized = Some(w.is_maximized());
        let mut output = ctx.run_ui(raw, |ui| app.draw(ui));
        self.input.handle_platform_output(w, output.platform_output);
        let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
        self.surface.resize(width, height)?;
        let mut buffer = self.surface.buffer_mut()?;
        let mut pixels = BufferMutRef::new(
            bytemuck::cast_slice_mut(&mut buffer[..]),
            size.width as usize,
            size.height as usize,
        );
        self.renderer.render(
            &mut pixels,
            &jobs,
            &output.textures_delta,
            output.pixels_per_point,
        );
        w.pre_present_notify();
        buffer.present()?;
        let Some(viewport) = output.viewport_output.remove(&ViewportId::ROOT) else {
            return Ok(None);
        };
        if viewport.commands.contains(&ViewportCommand::Close) {
            events.exit();
            return Ok(None);
        }
        let info = self
            .input
            .egui_input_mut()
            .viewports
            .entry(ViewportId::ROOT)
            .or_default();
        egui_winit::process_viewport_commands(&ctx, info, viewport.commands, w, &mut Vec::new());
        Ok(Instant::now().checked_add(viewport.repaint_delay))
    }
}

impl ApplicationHandler for Desktop {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.frame.is_none() {
            match FrameState::new(events) {
                Ok(frame) => self.frame = Some(frame),
                Err(e) => {
                    self.error = Some(e);
                    events.exit();
                }
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(frame) = &mut self.frame else { return };
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::RedrawRequested => match frame.draw(&mut self.browser, events) {
                Ok(next) => self.repaint = next,
                Err(e) => {
                    self.error = Some(e);
                    events.exit();
                }
            },
            _ => {
                if frame.input.on_window_event(&frame.window, &event).repaint {
                    frame.window.request_redraw();
                }
            }
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if let Some(t) = self.repaint
            && t <= Instant::now()
            && let Some(frame) = &self.frame
        {
            self.repaint = None;
            frame.window.request_redraw();
        }
        events.set_control_flow(
            self.repaint
                .map_or(ControlFlow::Wait, ControlFlow::WaitUntil),
        );
    }
}

fn maximized(ctx: &Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false))
}

pub fn drag(ui: &mut Ui, r: Rect) {
    let response = ui.interact(r, ui.id().with("drag"), Sense::click_and_drag());
    if response.double_clicked() {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Maximized(!maximized(ui.ctx())));
    } else if response.drag_started_by(PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

pub fn controls(ui: &mut Ui, r: Rect, start: f32) {
    let max = maximized(ui.ctx());
    drag(
        ui,
        Rect::from_min_max(pos2(start, r.top() + 4.), r.right_bottom() - vec2(138., 0.)),
    );
    for (i, (label, cmd)) in [
        ("Свернуть", ViewportCommand::Minimized(true)),
        (
            if max {
                "Восстановить"
            } else {
                "Развернуть"
            },
            ViewportCommand::Maximized(!max),
        ),
        ("Закрыть", ViewportCommand::Close),
    ]
    .into_iter()
    .enumerate()
    {
        let c = r.right_center() - vec2(115. - 46. * i as f32, 0.);
        let rect = Rect::from_center_size(c, vec2(46., 42.));
        let res = ui
            .interact(rect, ui.id().with(("caption", i)), Sense::click())
            .on_hover_text(label);
        let p = ui.painter();
        if res.hovered() {
            p.rect_filled(
                rect.shrink(2.),
                8,
                if i == 2 {
                    Color32::from_rgb(196, 43, 48)
                } else {
                    HOVER
                },
            );
        }
        let stroke = Stroke::new(1.2f32, TEXT);
        let square = |center, size| {
            p.rect_stroke(
                Rect::from_center_size(center, Vec2::splat(size)),
                1,
                stroke,
                StrokeKind::Middle,
            )
        };
        match i {
            0 => {
                p.hline(c.x - 5.5..=c.x + 5.5, c.y, stroke);
            }
            1 if max => {
                square(c + vec2(-1.5, 1.5), 9.);
                p.add(Shape::line(
                    vec![
                        c + vec2(-3., -4.),
                        c + vec2(-3., -6.),
                        c + vec2(6., -6.),
                        c + vec2(6., 3.),
                        c + vec2(4., 3.),
                    ],
                    stroke,
                ));
            }
            1 => {
                square(c, 10.);
            }
            _ => {
                for d in [vec2(5., 5.), vec2(5., -5.)] {
                    p.line_segment([c - d, c + d], stroke);
                }
            }
        }
        if res.clicked() {
            ui.ctx().send_viewport_cmd(cmd);
        }
    }
}

pub fn edges(ctx: &Context) {
    use egui::viewport::ResizeDirection::*;
    if maximized(ctx) {
        return;
    }
    let Some(pos) = ctx.pointer_hover_pos() else {
        return;
    };
    let r = ctx.content_rect();
    let (dir, cursor) = match (
        pos.x - r.left() < 4.,
        r.right() - pos.x < 4.,
        pos.y - r.top() < 4.,
        r.bottom() - pos.y < 4.,
    ) {
        (true, _, true, _) => (NorthWest, CursorIcon::ResizeNwSe),
        (true, _, _, true) => (SouthWest, CursorIcon::ResizeNeSw),
        (_, true, true, _) => (NorthEast, CursorIcon::ResizeNeSw),
        (_, true, _, true) => (SouthEast, CursorIcon::ResizeNwSe),
        (true, _, _, _) => (West, CursorIcon::ResizeHorizontal),
        (_, true, _, _) => (East, CursorIcon::ResizeHorizontal),
        (_, _, true, _) => (North, CursorIcon::ResizeVertical),
        (_, _, _, true) => (South, CursorIcon::ResizeVertical),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
    }
}
