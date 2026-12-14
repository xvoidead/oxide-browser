//! Vertical block flow in integer CSS pixels. Text is already split at
//! permitted line breaks. The caller supplies font metrics and link IDs.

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

impl<'a> Layout<'a> {
    /// Long words overflow their line without creating a leading empty line.
    pub fn flow(
        width: u32,
        blocks: &[FlowBlock<'_, 'a>],
        mut measure: impl FnMut(&str) -> u32,
    ) -> Result<Self, LayoutError> {
        Self::flow_with_spacing(width, blocks, |word, space| {
            (measure(word.text), space, None)
        })
    }

    pub(crate) fn flow_with_spacing(
        width: u32,
        blocks: &[FlowBlock<'_, 'a>],
        mut metrics: impl FnMut(&Word, u32) -> (u32, u32, Option<[u8; 3]>),
    ) -> Result<Self, LayoutError> {
        let mut fragments = Vec::new();
        let mut y = 0;
        for block in blocks {
            if block.line_height == 0 {
                return Err(LayoutError::ZeroLineHeight);
            }
            y = add(y, block.padding)?;
            let right = width.saturating_sub(block.padding);
            let mut end = None;
            for word in block.words.iter().filter(|w| !w.text.is_empty()) {
                let (advance, space, color) = metrics(word, block.space);
                let mut x = block.padding;
                if let Some(previous) = end {
                    if let Some(next) = u32::checked_add(previous, space)
                        .filter(|&start| start <= right && advance <= right - start)
                    {
                        x = next;
                    } else {
                        y = add(y, block.line_height)?;
                    }
                }
                end = Some(add(x, advance)?);
                fragments.push(Fragment {
                    text: word.text,
                    link: word.link,
                    color,
                    x,
                    y,
                    width: advance,
                    height: block.line_height,
                });
            }
            if end.is_some() {
                y = add(y, block.line_height)?;
            }
            y = add(y, block.padding)?;
        }
        Ok(Self {
            width,
            height: y,
            fragments,
        })
    }

    pub(crate) fn fragment(&self, index: usize) -> &Fragment<'a> {
        &self.fragments[index]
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
