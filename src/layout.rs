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
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

pub struct Layout<'a> {
    width: u32,
    height: u32,
    fragments: Vec<Fragment<'a>>,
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
            },
            end: None,
            start: 0,
            align: Align::Left,
            padding,
            line_height,
        }
    }

    pub fn set_block(&mut self, align: Align, height: u32) {
        debug_assert!(self.end.is_none());
        self.align = align;
        self.line_height = height;
    }

    fn align_line(&mut self) {
        let Some(end) = self.end else { return };
        let free = self
            .layout
            .width
            .saturating_sub(self.padding)
            .saturating_sub(end);
        let shift = match self.align {
            Align::Left => 0,
            Align::Center => free / 2,
            Align::Right => free,
        };
        if shift > 0 {
            for f in &mut self.layout.fragments[self.start..] {
                f.x += shift;
            }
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
        let right = self.layout.width.saturating_sub(self.padding);
        let mut x = self.padding;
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

    /// Document coordinates. Subtract scroll_offset from y and clip when painting.
    pub fn visible(&self) -> impl Iterator<Item = &Fragment<'a>> {
        let bottom = self.top.saturating_add(self.height);
        let all = &self.layout.fragments;
        let first = all.partition_point(|f| f.y + f.height <= self.top);
        all[first..]
            .iter()
            .take_while(move |f| f.y < bottom)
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
