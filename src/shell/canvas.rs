use super::pictures::Pictures;
use egui::{ColorImage, Context, FontDefinitions, FontFamily, TextureHandle};
use oxide_browser::{
    document::Document,
    dom::NodeId,
    render::{RenderError, Renderer},
};
use std::sync::{Arc, OnceLock};

self_cell::self_cell! {
    struct Scene {
        owner: Arc<Document>,
        #[not_covariant]
        dependent: Renderer,
    }
}

fn fonts() -> Vec<&'static [u8]> {
    static DEFAULT: OnceLock<FontDefinitions> = OnceLock::new();
    let defs = DEFAULT.get_or_init(FontDefinitions::default);
    let mut list = Vec::new();
    #[cfg(windows)]
    if let Some(font) = super::system_font() {
        list.push(font);
    }
    list.extend(
        defs.families[&FontFamily::Proportional]
            .iter()
            .chain(defs.families[&FontFamily::Monospace].first())
            .map(|name| defs.font_data[name].font.as_ref()),
    );
    list
}
#[derive(Default)]
pub struct Canvas {
    scene: Option<Scene>,
    dimensions: (u32, usize),
    frame: Frame,
}

#[derive(Default)]
pub struct Frame {
    painted: Option<(u32, u32, Option<NodeId>)>,
    texture: Option<TextureHandle>,
}

impl Canvas {
    pub fn show<R>(
        &mut self,
        doc: &Arc<Document>,
        width: u32,
        pictures: &Pictures,
        draw: impl FnOnce(&mut Renderer<'_>, &mut Frame) -> R,
    ) -> Result<R, RenderError> {
        let dimensions = (width, pictures.textures.len());
        if self.dimensions != dimensions
            || self
                .scene
                .as_ref()
                .is_none_or(|s| !Arc::ptr_eq(doc, s.borrow_owner()))
        {
            self.scene = Some(Scene::try_new(doc.clone(), |d| {
                Renderer::with_fonts(d, width, fonts(), |id| {
                    pictures
                        .textures
                        .get(&id)
                        .map(|t| t.size().map(|n| n as u32))
                })
            })?);
            self.dimensions = dimensions;
            self.frame = Frame::default();
        }
        Ok(self
            .scene
            .as_mut()
            .expect("scene initialized")
            .with_dependent_mut(|_, renderer| draw(renderer, &mut self.frame)))
    }
}

impl Frame {
    pub fn texture(
        &mut self,
        ctx: &Context,
        renderer: &Renderer<'_>,
        width: u32,
        height: u32,
        scroll: u32,
    ) -> Result<egui::TextureId, RenderError> {
        let key = (
            height,
            scroll,
            renderer.page.focused_link().map(|l| l.element.id()),
        );
        if self.painted != Some(key) {
            let pixels = renderer.paint(height, scroll)?;
            let data = ColorImage::from_rgb([width as usize, height as usize], &pixels);
            if let Some(t) = &mut self.texture {
                t.set(data, Default::default());
            } else {
                self.texture = Some(ctx.load_texture("document", data, Default::default()));
            }
            self.painted = Some(key);
        }
        Ok(self.texture.as_ref().expect("frame initialized").id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxide_browser::{Url, interaction::Key};
    #[test]
    fn reflow_and_scroll_match_pixels_and_click_targets() {
        let doc = Arc::new(
            Document::parse(
                Url::parse("https://example.org/").unwrap(),
                "<p>Заголовок</p><p><a href='next'>Открыть следующую страницу</a></p>",
            )
            .unwrap(),
        );
        let mut canvas = Canvas::default();
        let pictures = Pictures::default();
        let mut heights = Vec::new();
        for width in [140, 480] {
            canvas
                .show(&doc, width, &pictures, |r, _| {
                    let h = r.page.layout.height();
                    heights.push(h);
                    r.page.key(Key::Tab);
                    let top = r.page.focus_scroll(24, 0);
                    let v = r.page.layout.viewport(24, top);
                    let f = v.visible().find(|f| f.link.is_some()).unwrap();
                    assert_eq!(
                        r.page.link_at(24, top, f.x, f.y - top).unwrap().url.path(),
                        "/next"
                    );
                    let full = r.paint(h, 0).unwrap();
                    let crop = r.paint(24, top).unwrap();
                    let offset = (top * width * 3) as usize;
                    assert!(crop == full[offset..offset + crop.len()]);
                })
                .unwrap();
            canvas
                .show(&doc, width, &pictures, |r, _| {
                    assert!(r.page.focused_link().is_some())
                })
                .unwrap();
        }
        assert!(heights[0] > heights[1]);
    }
}
