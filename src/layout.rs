//! Vertical block flow in integer CSS pixels. Text is already split at
//! permitted line breaks. The caller supplies font metrics and link IDs.

use crate::css::Align;

#[derive(Clone, Copy, Debug)]
pub struct Word<'a> {
    pub text: &'a str,
    pub link: Option<usize>,
}

pub type Block<'a> = FlowBlock<'a, 'a>;

pub struct FlowBlock<'b, 'a> {
    pub words: &'b [Word<'a>],
    /// Uniform inner spacing on all sides.
    pub padding: u32,
    pub line_height: u32,
    /// Advance between words on the same line.
    pub space: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Fragment<'a> {
    pub text: &'a str,
    pub link: Option<usize>,
    pub color: Option<[u8; 3]>,
    pub background: Option<[u8; 3]>,
    pub font_size: u16,
    pub underline: bool,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug)]
pub struct PaintedBox {
    pub node: crate::dom::NodeId,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub border: [u32; 4],
    pub border_color: [u8; 3],
    pub background: Option<[u8; 3]>,
}

pub struct Layout<'a> {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) fragments: Vec<Fragment<'a>>,
    pub boxes: Vec<PaintedBox>,
    pub(crate) pictures: std::collections::HashMap<(u32, u32), crate::dom::NodeId>,
    pub(crate) backgrounds: Vec<Background>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum LayoutError {
    ZeroLineHeight,
    CoordinateOverflow,
}

fn add(a: u32, b: u32) -> Result<u32, LayoutError> {
    a.checked_add(b).ok_or(LayoutError::CoordinateOverflow)
}

/// Emits final fragments directly, without buffering a paragraph of words.
pub(crate) struct Flow<'a> {
    layout: Layout<'a>,
    end: Option<u32>,
    start: usize,
    left: u32,
    right: u32,
    pub size: u16,
    pub inline_background: Option<[u8; 3]>,
    pub underline: bool,
    min_height: u32,
    align: Align,
    padding: u32,
    line_height: u32,
}

impl<'a> Flow<'a> {
    pub fn new(width: u32, padding: u32, line_height: u32) -> Self {
        Self {
            layout: Layout {
                width,
                height: 0,
                fragments: Vec::new(),
                boxes: Vec::new(),
                pictures: Default::default(),
                backgrounds: Vec::new(),
            },
            end: None,
            start: 0,
            left: 0,
            right: width,
            size: 20,
            inline_background: None,
            underline: false,
            min_height: line_height,
            align: Align::Left,
            padding,
            line_height,
        }
    }

    pub fn set_block(&mut self, align: Align, height: u32) {
        debug_assert!(self.end.is_none());
        self.align = align;
        self.min_height = height;
        self.line_height = height;
    }

    fn align_line(&mut self) {
        let Some(end) = self.end else { return };
        let free = self.right.saturating_sub(self.padding).saturating_sub(end);
        let shift = match self.align {
            Align::Left => 0,
            Align::Center => free / 2,
            Align::Right => free,
        };
        for f in &mut self.layout.fragments[self.start..] {
            f.x += shift;
            f.height = self.line_height;
        }
        self.start = self.layout.fragments.len();
    }

    pub fn push(
        &mut self,
        word: Word<'a>,
        advance: u32,
        space: u32,
        color: Option<[u8; 3]>,
    ) -> Result<u32, LayoutError> {
        let right = self.right.saturating_sub(self.padding);
        let mut x = add(self.left, self.padding)?;
        let mut y = self.layout.height;
        if let Some(previous) = self.end {
            if let Some(next) = previous
                .checked_add(space)
                .filter(|&start| start <= right && advance <= right - start)
            {
                x = next;
            } else {
                self.align_line();
                y = add(y, self.line_height)?;
                self.line_height = self.min_height;
            }
        } else {
            y = add(y, self.padding)?;
        }
        self.layout.height = y;
        self.end = Some(add(x, advance)?);
        self.layout.fragments.push(Fragment {
            text: word.text,
            link: word.link,
            color,
            font_size: self.size,
            background: self.inline_background,
            underline: self.underline,
            x,
            y,
            width: advance,
            height: self.line_height,
        });
        Ok(y)
    }

    pub fn flush(&mut self, empty_height: u32) -> Result<(), LayoutError> {
        self.align_line();
        let y = &mut self.layout.height;
        if self.end.take().is_some() {
            *y = add(add(*y, self.line_height)?, self.padding)?;
            self.line_height = self.min_height;
        } else {
            *y = add(*y, empty_height)?;
        }
        Ok(())
    }

    pub fn image(&mut self, word: Word<'a>, width: u32, height: u32) -> Result<u32, LayoutError> {
        self.flush(0)?;
        let normal = self.line_height;
        self.line_height = height;
        let y = self.push(word, width, 0, None)?;
        self.flush(0)?;
        self.line_height = normal;
        Ok(y)
    }

    pub fn finish(mut self) -> Result<Layout<'a>, LayoutError> {
        self.flush(0)?;
        Ok(self.layout)
    }
}

impl<'a> Layout<'a> {
    /// Long words overflow their line without creating a leading empty line.
    pub fn flow(
        width: u32,
        blocks: &[FlowBlock<'_, 'a>],
        mut measure: impl FnMut(&str) -> u32,
    ) -> Result<Self, LayoutError> {
        let mut flow = Flow::new(width, 0, 1);
        for block in blocks {
            if block.line_height == 0 {
                return Err(LayoutError::ZeroLineHeight);
            }
            flow.padding = block.padding;
            flow.line_height = block.line_height;
            flow.min_height = block.line_height;
            let mut empty = true;
            for word in block.words.iter().filter(|w| !w.text.is_empty()) {
                flow.push(*word, measure(word.text), block.space, None)?;
                empty = false;
            }
            flow.flush(if empty {
                add(block.padding, block.padding)?
            } else {
                0
            })?;
        }
        flow.finish()
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Clamp vertical scrolling to the last page. Reflow only on width changes.
    pub fn viewport(&self, height: u32, scroll: u32) -> Viewport<'_, 'a> {
        Viewport {
            layout: self,
            height,
            top: scroll.min(self.height.saturating_sub(height)),
        }
    }
}

pub struct Viewport<'l, 'a> {
    layout: &'l Layout<'a>,
    height: u32,
    top: u32,
}

impl<'a> Viewport<'_, 'a> {
    pub fn scroll_offset(&self) -> u32 {
        self.top
    }

    pub fn paint_boxes(&self, mut fill: impl FnMut(u32, u32, u32, u32, [u8; 3])) {
        for b in &self.layout.boxes {
            let x = i64::from(b.x);
            let y = i64::from(b.y) - i64::from(self.top);
            let w = i64::from(b.width);
            let h = i64::from(b.height);
            let mut draw = |left: i64, top: i64, right: i64, bottom: i64, color| {
                let x0 = left.max(0);
                let y0 = top.max(0);
                let x1 = right.min(self.layout.width.into());
                let y1 = bottom.min(self.height.into());
                if x1 > x0 && y1 > y0 {
                    fill(
                        x0 as u32,
                        y0 as u32,
                        (x1 - x0) as u32,
                        (y1 - y0) as u32,
                        color,
                    )
                }
            };
            if let Some(color) = b.background {
                draw(x, y, x + w, y + h, color)
            }
            let [t, r, d, l] = b.border.map(i64::from);
            draw(x, y, x + w, y + t, b.border_color);
            draw(x, y + h - d, x + w, y + h, b.border_color);
            draw(x, y, x + l, y + h, b.border_color);
            draw(x + w - r, y, x + w, y + h, b.border_color);
        }
    }

    /// Document coordinates. Subtract scroll_offset from y and clip when painting.
    pub fn visible(&self) -> impl Iterator<Item = &Fragment<'a>> {
        let bottom = self.top.saturating_add(self.height);
        let all = &self.layout.fragments;
        let ordered = self.layout.boxes.is_empty();
        let first = if ordered {
            all.partition_point(|f| f.y + f.height <= self.top)
        } else {
            0
        };
        all[first..]
            .iter()
            .take_while(move |f| !ordered || f.y < bottom)
            .filter(move |f| ordered || (f.y < bottom && f.y + f.height > self.top))
            .filter(|f| self.height > 0 && f.width > 0 && f.x < self.layout.width)
    }

    /// Viewport coordinates, with exclusive right and bottom edges.
    pub fn link_at(&self, x: u32, y: u32) -> Option<usize> {
        if x >= self.layout.width || y >= self.height {
            return None;
        }
        let doc_y = self.top.checked_add(y)?;
        self.visible()
            .find(|f| f.y <= doc_y && doc_y < f.y + f.height && f.x <= x && x < f.x + f.width)?
            .link
    }
}

pub(crate) struct Background {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub color: [u8; 3],
}
pub(crate) struct Parent {
    left: u32,
    right: u32,
    padding: u32,
    bottom: u32,
    margin: u32,
    background: Option<usize>,
}
impl Flow<'_> {
    pub fn available(&self) -> u32 {
        self.right
            .saturating_sub(self.left)
            .saturating_sub(self.padding.saturating_mul(2))
    }
    pub fn enter(&mut self, style: crate::css::Style, root: bool) -> Result<Parent, LayoutError> {
        let mut old = Parent {
            left: self.left,
            right: self.right,
            padding: self.padding,
            bottom: 0,
            margin: 0,
            background: None,
        };
        let custom = style.padding.is_some()
            || style.margin.is_some()
            || style.width.is_some()
            || style.max_width.is_some();
        let [mt, mr, mb, ml] = style.margin.unwrap_or_default().map(u32::from);
        let [pt, pr, pb, pl] = style.padding.unwrap_or_default().map(u32::from);
        if custom && root {
            self.padding = 0;
        }
        let inset = if custom { self.padding } else { 0 };
        let x = add(self.left, add(inset, ml)?)?;
        let available = self
            .right
            .saturating_sub(inset)
            .saturating_sub(mr)
            .saturating_sub(x);
        let inner = available.saturating_sub(pr + pl);
        let width = style
            .width
            .map_or(inner, |w| w.resolve(available))
            .min(style.max_width.map_or(inner, |w| w.resolve(available)))
            .min(inner);
        self.layout.height = add(self.layout.height, mt)?;
        if let Some(color) = style.background {
            old.background = Some(self.layout.backgrounds.len());
            self.layout.backgrounds.push(Background {
                x,
                y: self.layout.height,
                width: add(width, pl + pr)?.min(available),
                height: 0,
                color,
            });
        }
        if custom {
            self.left = add(x, pl)?;
            self.right = add(self.left, width)?;
            self.padding = 0;
            self.layout.height = add(self.layout.height, pt)?;
            old.bottom = pb;
            old.margin = mb;
        }
        Ok(old)
    }
    pub fn leave(&mut self, old: Parent) -> Result<(), LayoutError> {
        self.layout.height = add(self.layout.height, old.bottom)?;
        if let Some(index) = old.background {
            let area = &mut self.layout.backgrounds[index];
            area.height = self.layout.height - area.y;
        }
        self.layout.height = add(self.layout.height, old.margin)?;
        self.left = old.left;
        self.right = old.right;
        self.padding = old.padding;
        Ok(())
    }
    pub fn grow_line(&mut self, height: u32) {
        self.line_height = self.line_height.max(height);
    }
}
