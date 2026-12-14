//! DOM to text layout and software rasterization.
use crate::{
    document::{Document, Link},
    dom::{NodeId, NodeKind},
    layout::{Flow, Layout, LayoutError, Word},
};
use ab_glyph::{Font, FontRef, ScaleFont, point};
use std::collections::HashMap;

use crate::{css::Display, interaction::Focus};

pub struct Page<'a> {
    pub(crate) focus: Focus,
    pub layout: Layout<'a>,
    pub images: HashMap<u32, NodeId>,
    pub links: Vec<Link<'a>>,
}

impl<'a> Page<'a> {
    /// Link IDs index Document::links(), including links outside the visible tree.
    pub fn flow(
        doc: &'a Document,
        width: u32,
        measure: impl FnMut(&str) -> u32,
    ) -> Result<Self, LayoutError> {
        Self::flow_with_images(doc, width, measure, |_| None)
    }

    /// Image blocks occupy their own row. Missing previews fall back to alt text.
    pub fn flow_with_images(
        doc: &'a Document,
        width: u32,
        mut measure: impl FnMut(&str) -> u32,
        image_size: impl FnMut(NodeId) -> Option<[u32; 2]>,
    ) -> Result<Self, LayoutError> {
        Self::styled(
            doc,
            width,
            |s, size| {
                ((u64::from(measure(s)) * u64::from(size))
                    .div_ceil(20)
                    .min(u64::from(u32::MAX))) as u32
            },
            image_size,
        )
    }

    fn styled(
        doc: &'a Document,
        width: u32,
        mut measure: impl FnMut(&str, u16) -> u32,
        mut image_size: impl FnMut(NodeId) -> Option<[u32; 2]>,
    ) -> Result<Self, LayoutError> {
        let links: Vec<_> = doc.links().collect();
        let ids: HashMap<_, _> = links
            .iter()
            .enumerate()
            .map(|(i, l)| (l.element.id(), i))
            .collect();
        if let Some(layout) = crate::boxes::layout(doc, width, &ids, &mut measure, &mut image_size)
        {
            let focus = Focus::new(&layout, &links);
            return Ok(Self {
                layout,
                focus,
                links,
                images: HashMap::new(),
            });
        }
        let mut flow = Flow::new(width, 8, 24);
        let mut images = HashMap::new();
        let mut space = measure(" ", 20);
        let mut space_size = 20;
        let mut gap = false;
        let mut block = (crate::css::Align::Left, 24);
        let mut parents = Vec::new();
        // None marks the end of a block. Avoid recursion on deeply nested input.
        let mut stack = vec![Some((doc.dom().root(), None, None, 20, false, None))];
        while let Some(event) = stack.pop() {
            let Some((node, link, inherited, parent_size, parent_underline, inline_bg)) = event
            else {
                flow.flush(0)?;
                let (prev, area) = parents.pop().expect("paired block exit");
                flow.leave(area)?;
                block = prev;
                flow.set_block(block.0, block.1);
                continue;
            };
            let name = node.html_name();
            let style = doc.styles.get(node);
            let color = style.color.or(inherited);
            let size = style.size.unwrap_or(match name {
                Some("h1") => 36,
                Some("h2") => 30,
                Some("h3") => 24,
                Some("small") => 16,
                _ => parent_size,
            });
            let underline = style
                .underline
                .unwrap_or(parent_underline || name == Some("u") || ids.contains_key(&node.id()));
            flow.inline_background = inline_bg;
            flow.size = size;
            flow.underline = underline;
            if style.display == Some(Display::None)
                || node.attr("hidden").is_some()
                || matches!(
                    name,
                    Some("head" | "script" | "style" | "template" | "title" | "iframe")
                )
            {
                continue;
            }
            if name == Some("img")
                && let Some([w, h]) = image_size(node.id())
                && w > 0
                && h > 0
            {
                let draw = w.min(flow.available()).max(1);
                let height = ((u64::from(h) * u64::from(draw) / u64::from(w)) as u32).max(1);
                let y = flow.image(
                    Word {
                        text: "\u{fffc}",
                        link,
                    },
                    draw,
                    height,
                )?;
                images.insert(y, node.id());
                gap = false;
                continue;
            }
            let text = match node.kind() {
                NodeKind::Text(s) => Some(s.as_str()),
                _ if name == Some("img") => node.attr("alt"),
                _ => None,
            };
            if let Some(text) = text {
                if size != space_size {
                    space = measure(" ", size);
                    space_size = size;
                }
                for part in text.split_inclusive([' ', '\t', '\n', '\r', '\x0c']) {
                    let token = part.trim_end_matches([' ', '\t', '\n', '\r', '\x0c']);
                    if !token.is_empty() {
                        flow.push(
                            Word { text: token, link },
                            measure(token, size),
                            if gap { space } else { 0 },
                            color,
                        )?;
                        if size != 20 {
                            flow.grow_line(u32::from(size) + 4);
                        }
                    }
                    gap = token.len() != part.len();
                }
                continue;
            }
            let default_block = matches!(
                name,
                Some(
                    "body"
                        | "html"
                        | "p"
                        | "div"
                        | "main"
                        | "article"
                        | "section"
                        | "nav"
                        | "header"
                        | "footer"
                        | "aside"
                        | "li"
                        | "ul"
                        | "ol"
                        | "blockquote"
                        | "pre"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "h5"
                        | "h6"
                        | "tr"
                        | "br"
                        | "hr"
                )
            );
            let is_block =
                style.display.map_or(default_block, |d| d == Display::Block) || name == Some("br");
            let next_bg = if is_block {
                None
            } else {
                style.background.or(inline_bg)
            };
            if is_block {
                flow.flush(if name == Some("br") { block.1 } else { 0 })?;
                parents.push((
                    block,
                    flow.enter(style, matches!(name, Some("html" | "body")))?,
                ));
                block = (
                    style.align.unwrap_or(block.0),
                    style.line_height.map(u32::from).unwrap_or(block.1),
                );
                flow.set_block(block.0, block.1);
                stack.push(None);
            }
            let link = ids.get(&node.id()).copied().or(link);
            stack.extend(
                node.children()
                    .rev()
                    .map(|child| Some((child, link, color, size, underline, next_bg))),
            );
        }
        let layout = flow.finish()?;
        let focus = Focus::new(&layout, &links);
        Ok(Self {
            layout,
            images,
            links,
            focus,
        })
    }

    pub fn image_at(&self, x: u32, y: u32) -> Option<&NodeId> {
        self.layout
            .pictures
            .get(&(x, y))
            .or_else(|| self.images.get(&y))
    }

    pub fn link_at(&self, height: u32, scroll: u32, x: u32, y: u32) -> Option<&Link<'a>> {
        let id = self.layout.viewport(height, scroll).link_at(x, y)?;
        self.links.get(id)
    }
}

/// A page measured and painted with the same borrowed TrueType font.
pub struct Renderer<'a> {
    pub page: Page<'a>,
    fonts: Vec<Typeface<'a>>,
    width: u32,
}

#[derive(Debug)]
pub enum RenderError {
    InvalidFont,
    Layout(LayoutError),
    FrameTooLarge,
}

struct Typeface<'a> {
    font: FontRef<'a>,
    face: rustybuzz::Face<'a>,
}
fn select_font<'a, 'f>(fonts: &'f [Typeface<'a>], text: &str) -> &'f Typeface<'a> {
    fonts
        .iter()
        .find(|f| text.chars().all(|c| f.font.glyph_id(c).0 != 0))
        .unwrap_or(&fonts[0])
}

fn shape(face: &rustybuzz::Face<'_>, text: &str) -> rustybuzz::GlyphBuffer {
    let mut buffer = rustybuzz::UnicodeBuffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    rustybuzz::shape(face, &[], buffer)
}

impl<'a> Renderer<'a> {
    pub fn new(doc: &'a Document, width: u32, font_bytes: &'a [u8]) -> Result<Self, RenderError> {
        Self::with_images(doc, width, font_bytes, |_| None)
    }
    pub fn with_images(
        doc: &'a Document,
        width: u32,
        font_bytes: &'a [u8],
        image_size: impl FnMut(NodeId) -> Option<[u32; 2]>,
    ) -> Result<Self, RenderError> {
        Self::with_fonts(doc, width, [font_bytes], image_size)
    }

    /// Use the first font covering the entire word, keeping shaping clusters intact.
    pub fn with_fonts(
        doc: &'a Document,
        width: u32,
        sources: impl IntoIterator<Item = &'a [u8]>,
        image_size: impl FnMut(NodeId) -> Option<[u32; 2]>,
    ) -> Result<Self, RenderError> {
        let fonts: Vec<_> = sources
            .into_iter()
            .filter_map(|bytes| {
                Some(Typeface {
                    font: FontRef::try_from_slice(bytes).ok()?,
                    face: rustybuzz::Face::from_slice(bytes, 0)?,
                })
            })
            .collect();
        if fonts.is_empty() {
            return Err(RenderError::InvalidFont);
        }
        let mut advances = HashMap::new();
        let page = Page::styled(
            doc,
            width,
            |s, size| {
                let advances = advances.entry(size).or_insert_with(HashMap::new);
                if let Some(width) = advances.get(s) {
                    return *width;
                }
                let selected = select_font(&fonts, s);
                let scale = selected.font.as_scaled(f32::from(size)).h_scale_factor();
                let advance = shape(&selected.face, s)
                    .glyph_positions()
                    .iter()
                    .map(|pos| pos.x_advance as f32)
                    .sum::<f32>();
                let width = (advance * scale).ceil() as u32;
                if advances.len() < 4096 && s.len() <= 64 {
                    advances.insert(s.to_owned(), width);
                }
                width
            },
            image_size,
        )
        .map_err(RenderError::Layout)?;
        Ok(Self { page, fonts, width })
    }
    /// Packed RGB8 pixels on white. Limit the frame allocation to 64 MiB.
    pub fn paint(&self, height: u32, scroll: u32) -> Result<Vec<u8>, RenderError> {
        let len = self
            .width
            .checked_mul(height)
            .and_then(|n| n.checked_mul(3))
            .filter(|&n| n <= 64 * 1024 * 1024)
            .ok_or(RenderError::FrameTooLarge)?;
        let mut rgb = vec![255; len as usize];
        let view = self.page.layout.viewport(height, scroll);
        let top = view.scroll_offset();
        for area in &self.page.layout.backgrounds {
            if area.x >= self.width {
                continue;
            }
            let end = (area.y + area.height).saturating_sub(top).min(height);
            for y in area.y.saturating_sub(top)..end {
                let start = y * self.width;
                let right = (area.x + area.width).min(self.width);
                rgb.as_chunks_mut::<3>().0[(start + area.x) as usize..(start + right) as usize]
                    .fill(area.color);
            }
        }
        view.paint_boxes(|x, y, w, h, color| {
            for row in y..y + h {
                let start = (row * self.width + x) as usize;
                rgb.as_chunks_mut::<3>().0[start..start + w as usize].fill(color);
            }
        });
        for f in view.visible() {
            let focused = f.link.is_some() && f.link == self.page.focus.id();
            if let Some(fill) = if focused {
                Some([255, 218, 100])
            } else {
                f.background
            } {
                let top = view.scroll_offset();
                let right = (f.x + f.width).min(self.width);
                for y in f.y.saturating_sub(top)..(f.y + f.height - top).min(height) {
                    let start = (y * self.width + f.x) as usize;
                    let end = (y * self.width + right) as usize;
                    rgb.as_chunks_mut::<3>().0[start..end].fill(fill);
                }
            }
            if self.page.image_at(f.x, f.y).is_some() {
                continue;
            }
            let color = f.color.unwrap_or(if f.link.is_some() {
                [20, 82, 200]
            } else {
                [24, 30, 40]
            });
            // Rasterize relative to the line so scroll offsets cannot change subpixel coverage.
            let size = f32::from(f.font_size);
            let selected = select_font(&self.fonts, f.text);
            let font = selected.font.as_scaled(size);
            let line_y = i64::from(f.y) - i64::from(view.scroll_offset());
            let baseline = font.ascent() + (f.height as f32 - size) * 0.5;
            if f.underline {
                let y = line_y + (baseline + 1.).round() as i64;
                if y >= 0 && y < i64::from(height) {
                    let row = y as u32 * self.width;
                    let right = (f.x + f.width).min(self.width);
                    rgb.as_chunks_mut::<3>().0[(row + f.x) as usize..(row + right) as usize]
                        .fill(color);
                }
            }
            let mut x = f.x as f32;
            let run = shape(&selected.face, f.text);
            let scale = font.h_scale_factor();
            for (info, pos) in run.glyph_infos().iter().zip(run.glyph_positions()) {
                if x >= self.width as f32 {
                    break;
                }
                let id = ab_glyph::GlyphId(info.glyph_id as u16);
                let glyph = id.with_scale_and_position(
                    size,
                    point(
                        x + pos.x_offset as f32 * scale,
                        baseline - pos.y_offset as f32 * scale,
                    ),
                );
                x += pos.x_advance as f32 * scale;
                if let Some(outline) = font.outline_glyph(glyph) {
                    let min = outline.px_bounds().min;
                    outline.draw(|dx, dy, a| {
                        let px = min.x as i64 + i64::from(dx);
                        let py = line_y + min.y as i64 + i64::from(dy);
                        if px < 0
                            || py < 0
                            || px >= i64::from(self.width)
                            || py >= i64::from(height)
                        {
                            return;
                        }
                        let i = ((py as u32 * self.width + px as u32) * 3) as usize;
                        for (dst, src) in rgb[i..i + 3].iter_mut().zip(color) {
                            *dst = (*dst as f32 * (1. - a) + src as f32 * a).round() as u8;
                        }
                    });
                }
            }
        }
        Ok(rgb)
    }
}
