use egui::{ColorImage, Context, TextureHandle};
use oxide_browser::{
    Url,
    document::Document,
    dom::NodeId,
    network::{Load, Network},
};
use std::{
    collections::{HashMap, VecDeque},
    time::Duration,
};

#[derive(Default)]
pub struct Pictures {
    queue: VecDeque<(NodeId, Url)>,
    pending: Option<(NodeId, Load<image::RgbaImage>)>,
    pub textures: HashMap<NodeId, TextureHandle>,
}

impl Pictures {
    pub fn new(doc: &Document) -> Self {
        let queue = doc
            .dom()
            .elements()
            .filter(|n| n.html_name() == Some("img"))
            .filter_map(|n| {
                let src = n.attr("src")?.trim();
                if src.is_empty() {
                    return None;
                }
                let url = doc.resolve_url(src).ok()?;
                (url.origin() == doc.url().origin()).then_some((n.id(), url))
            })
            .take(12)
            .collect();
        Self {
            queue,
            ..Default::default()
        }
    }

    pub fn update(&mut self, net: &Network, ctx: &Context) {
        if let Some((id, load)) = &mut self.pending
            && let Some(result) = load.poll()
        {
            if let Ok(img) = result {
                let size = [img.width() as usize, img.height() as usize];
                let data = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
                self.textures.insert(
                    *id,
                    ctx.load_texture("page-image", data, Default::default()),
                );
            }
            self.pending = None;
        }
        if self.pending.is_none()
            && let Some((id, url)) = self.queue.pop_front()
        {
            self.pending = Some((id, net.preview(url)));
        }
        if self.pending.is_some() {
            ctx.request_repaint_after(Duration::from_millis(32));
        }
    }
}
