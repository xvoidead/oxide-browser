//! Short-lived geometric tree. Text runs borrow the document and never store words.
use crate::{
    box_style::BoxStyle,
    css::{Align, Display as Mode},
    document::Document,
    dom::{NodeId as Id, NodeKind, NodeRef},
    layout::{Fragment, Layout as Output, PaintedBox},
};
use std::collections::HashMap;
use taffy::prelude::*;

#[derive(Clone, Copy)]
struct Inherited {
    color: Option<[u8; 3]>,
    link: Option<usize>,
    align: Align,
    line: u32,
    size: u16,
    underline: bool,
    background: Option<[u8; 3]>,
}
impl Inherited {
    fn child(self, doc: &Document, n: NodeRef<'_>, ids: &HashMap<Id, usize>) -> Self {
        let s = doc.styles.get(n);
        let size = s.size.unwrap_or(match n.html_name() {
            Some("h1") => 36,
            Some("h2") => 30,
            Some("h3") => 24,
            Some("small") => 16,
            _ => self.size,
        });
        Self {
            size,
            underline: s.underline.unwrap_or(
                self.underline || n.html_name() == Some("u") || ids.contains_key(&n.id()),
            ),
            background: if is_block(doc, n) {
                None
            } else {
                s.background.or(self.background)
            },
            color: s.color.or(self.color),
            link: ids.get(&n.id()).copied().or(self.link),
            align: s.align.unwrap_or(self.align),
            line: s
                .line_height
                .map(u32::from)
                .unwrap_or(self.line)
                .max(u32::from(size) + 4),
        }
    }
}
struct Run<'a> {
    hard_break: bool,
    text: &'a str,
    style: Inherited,
}
enum Leaf<'a> {
    Text(Vec<Run<'a>>),
    Image(Id, [u32; 2], Option<usize>),
}
struct Paint {
    node: Id,
    background: Option<[u8; 3]>,
    border: [u8; 3],
}
struct Tree<'a, 'b> {
    doc: &'a Document,
    ids: &'b HashMap<Id, usize>,
    images: &'b mut dyn FnMut(Id) -> Option<[u32; 2]>,
    tree: TaffyTree<Leaf<'a>>,
    paint: HashMap<NodeId, Paint>,
    visits: usize,
}

fn visible(doc: &Document, n: NodeRef<'_>) -> bool {
    !matches!(
        n.html_name(),
        Some("head" | "title" | "style" | "script" | "iframe" | "template")
    ) && n.attr("hidden").is_none()
        && doc.styles.get(n).display != Some(Mode::None)
}
fn is_block(doc: &Document, n: NodeRef<'_>) -> bool {
    match doc.styles.get(n).display {
        Some(Mode::Inline) => false,
        Some(_) => true,
        None => matches!(
            n.html_name(),
            Some(
                "html"
                    | "body"
                    | "section"
                    | "article"
                    | "aside"
                    | "div"
                    | "nav"
                    | "header"
                    | "footer"
                    | "p"
                    | "main"
                    | "blockquote"
                    | "ol"
                    | "ul"
                    | "li"
                    | "pre"
                    | "hr"
                    | "h1"
                    | "h2"
                    | "h3"
                    | "h4"
                    | "h5"
                    | "h6"
                    | "tr"
                    | "form"
                    | "figure"
                    | "address"
            )
        ),
    }
}
fn block() -> Style {
    Style {
        display: Display::Block,
        box_sizing: BoxSizing::ContentBox,
        ..Default::default()
    }
}
impl<'a> Tree<'a, '_> {
    fn flush(&mut self, runs: &mut Vec<Run<'a>>, children: &mut Vec<(i32, NodeId)>) -> Option<()> {
        if runs
            .iter()
            .any(|r| !r.text.trim_ascii().is_empty() || r.hard_break)
        {
            children.push((
                0,
                self.tree
                    .new_leaf_with_context(block(), Leaf::Text(std::mem::take(runs)))
                    .ok()?,
            ));
        } else {
            runs.clear()
        }
        Some(())
    }
    fn build(&mut self, n: NodeRef<'a>, parent: Inherited, depth: usize) -> Option<(i32, NodeId)> {
        if depth > 16 || self.tree.total_node_count() >= 4096 {
            return None;
        }
        let mut spec = BoxStyle::default();
        if let Some(decls) = self.doc.styles.1.get(&n.id()) {
            for (key, value) in decls {
                spec.apply(key, value);
            }
        }
        let style = parent.child(self.doc, n, self.ids);
        spec.style.display = match self.doc.styles.get(n).display {
            Some(Mode::Flex) => Display::Flex,
            Some(Mode::Grid) => Display::Grid,
            _ => Display::Block,
        };
        let container = spec.style.display != Display::Block;
        let mut children = Vec::new();
        let mut runs = Vec::new();
        let mut stack = Vec::new();
        if n.html_name() == Some("img") {
            if let Some([w, h]) = (self.images)(n.id()).filter(|[w, h]| *w > 0 && *h > 0) {
                spec.style.aspect_ratio.get_or_insert(w as f32 / h as f32);
                let id = self
                    .tree
                    .new_leaf_with_context(spec.style, Leaf::Image(n.id(), [w, h], style.link))
                    .ok()?;
                self.paint.insert(
                    id,
                    Paint {
                        node: n.id(),
                        background: spec.background,
                        border: spec.border,
                    },
                );
                return Some((spec.order, id));
            }
            if let Some(text) = n.attr("alt") {
                runs.push(Run {
                    text,
                    style,
                    hard_break: false,
                })
            }
        }
        for child in n.children().rev() {
            if stack.len() >= 8192 {
                return None;
            }
            stack.push((child, style));
        }
        while let Some((child, inherit)) = stack.pop() {
            self.visits += 1;
            if self.visits > 16384 {
                return None;
            }
            if !visible(self.doc, child) {
                continue;
            }
            if let NodeKind::Text(s) = child.kind() {
                runs.push(Run {
                    text: s,
                    hard_break: false,
                    style: inherit,
                });
                continue;
            }
            if child.html_name() == Some("br") {
                runs.push(Run {
                    text: "\n",
                    hard_break: true,
                    style: inherit,
                });
                continue;
            }
            if child.html_name().is_none() {
                continue;
            }
            if container
                || is_block(self.doc, child)
                || child.html_name() == Some("img")
                || self.doc.styles.1.contains_key(&child.id())
            {
                self.flush(&mut runs, &mut children)?;
                if children.len() >= 256 && spec.style.display == Display::Grid {
                    return None;
                }
                children.push(self.build(child, inherit, depth + 1)?);
            } else {
                let inherited = inherit.child(self.doc, child, self.ids);
                for c in child.children().rev() {
                    if stack.len() >= 8192 {
                        return None;
                    }
                    stack.push((c, inherited));
                }
            }
        }
        let id = if children.is_empty() && !runs.is_empty() && !container {
            self.tree
                .new_leaf_with_context(spec.style, Leaf::Text(runs))
                .ok()?
        } else {
            self.flush(&mut runs, &mut children)?;
            if container {
                children.sort_by_key(|v| v.0)
            }
            let ids: Vec<_> = children.into_iter().map(|v| v.1).collect();
            self.tree.new_with_children(spec.style, &ids).ok()?
        };
        self.paint.insert(
            id,
            Paint {
                node: n.id(),
                background: spec.background,
                border: spec.border,
            },
        );
        Some((spec.order, id))
    }
}

fn align_row(fs: &mut [Fragment<'_>], align: Align, free: u32) {
    let offset = match align {
        Align::Left => 0,
        Align::Center => free / 2,
        Align::Right => free,
    };
    if offset == 0 {
        return;
    }
    for f in fs {
        f.x = f.x.saturating_add(offset)
    }
}

fn text<'a>(
    runs: &[Run<'a>],
    width: u32,
    measure: &mut dyn FnMut(&str, u16) -> u32,
    mut output: Option<&mut Vec<Fragment<'a>>>,
    origin: [u32; 2],
) -> Size<f32> {
    let mut gap = false;
    let mut end = 0u32;
    let mut widest = 0;
    let mut y = 0u32;
    let line = runs.iter().map(|r| r.style.line).max().unwrap_or(24);
    let mut start = output.as_ref().map_or(0, |v| v.len());
    for run in runs {
        let space = measure(" ", run.style.size);
        for part in run.text.split_inclusive(|c: char| c.is_ascii_whitespace()) {
            let word = part.trim_ascii_end();
            let advance = if word.is_empty() {
                0
            } else {
                measure(word, run.style.size)
            };
            let mut x = end.saturating_add(if gap && end != 0 { space } else { 0 });
            if run.hard_break || (!word.is_empty() && end > 0 && x.saturating_add(advance) > width)
            {
                if let Some(fs) = output.as_deref_mut() {
                    align_row(
                        &mut fs[start..],
                        runs[0].style.align,
                        width.saturating_sub(end),
                    );
                    start = fs.len();
                }
                y = y.saturating_add(line);
                x = 0;
                end = 0;
            }
            if !word.is_empty() {
                if let Some(fs) = output.as_deref_mut() {
                    fs.push(Fragment {
                        text: word,
                        font_size: run.style.size,
                        underline: run.style.underline,
                        background: run.style.background,
                        link: run.style.link,
                        color: run.style.color,
                        x: origin[0].saturating_add(x),
                        y: origin[1].saturating_add(y),
                        width: advance,
                        height: line,
                    });
                }
                end = x.saturating_add(advance);
                widest = widest.max(end);
            }
            gap = part.len() != word.len();
        }
    }
    if let Some(fs) = output {
        align_row(
            &mut fs[start..],
            runs[0].style.align,
            width.saturating_sub(end),
        )
    }
    Size {
        width: widest as f32,
        height: y.saturating_add(if end > 0 { line } else { 0 }) as f32,
    }
}

pub(crate) fn layout<'a>(
    doc: &'a Document,
    width: u32,
    ids: &HashMap<Id, usize>,
    measure: &mut dyn FnMut(&str, u16) -> u32,
    images: &mut dyn FnMut(Id) -> Option<[u32; 2]>,
) -> Option<Output<'a>> {
    if doc.styles.1.is_empty() || doc.styles.1.len() > 4096 {
        return None;
    }
    // Retain streaming layout for documents using only its supported properties.
    if doc.styles.1.values().all(|rules| {
        !rules.is_empty()
            && rules.iter().all(|(k, v)| {
                matches!(
                    k.as_ref(),
                    "background"
                        | "background-color"
                        | "width"
                        | "max-width"
                        | "margin"
                        | "padding"
                ) && !v.contains("auto")
                    && !v.contains('-')
                    && !(matches!(k.as_ref(), "margin" | "padding") && v.contains('%'))
            })
    }) && !doc.styles.has_containers()
    {
        return None;
    }
    let mut builder = Tree {
        doc,
        ids,
        images,
        tree: TaffyTree::new(),
        paint: HashMap::new(),
        visits: 0,
    };
    let (_, root) = builder.build(
        doc.dom().root(),
        Inherited {
            line: 24,
            size: 20,
            underline: false,
            background: None,
            color: None,
            link: None,
            align: Align::Left,
        },
        0,
    )?;
    let Tree {
        mut tree, paint, ..
    } = builder;
    if tree.total_node_count() > 4096 {
        return None;
    }
    tree.compute_layout_with_measure(
        root,
        Size {
            width: AvailableSpace::Definite(width as f32),
            height: AvailableSpace::MaxContent,
        },
        |known, available, _, leaf, _| {
            // Available width excludes borders and padding, unlike known dimensions.
            let limit = match available.width {
                AvailableSpace::Definite(w) => w,
                AvailableSpace::MinContent => 0.,
                AvailableSpace::MaxContent => u32::MAX as f32,
            };
            let natural = match leaf {
                Some(Leaf::Text(runs)) => text(runs, limit.floor() as u32, measure, None, [0, 0]),
                Some(Leaf::Image(_, size, _)) => Size {
                    width: size[0] as f32,
                    height: size[1] as f32,
                },
                None => Size::ZERO,
            };
            Size {
                width: known.width.unwrap_or(natural.width),
                height: known.height.unwrap_or(natural.height),
            }
        },
    )
    .ok()?;
    let mut out = Output {
        width,
        height: 0,
        backgrounds: Vec::new(),
        boxes: Vec::new(),
        fragments: Vec::new(),
        pictures: HashMap::new(),
    };
    let mut stack = vec![(root, 0i32, 0i32)];
    while let Some((id, ox, oy)) = stack.pop() {
        let l = tree.layout(id).ok()?;
        let x = ox.checked_add(l.location.x as i32)?;
        let y = oy.checked_add(l.location.y as i32)?;
        let w = l.size.width as u32;
        let h = l.size.height as u32;
        let b = l.border;
        let p = l.padding;
        if let Some(spec) = paint.get(&id) {
            out.boxes.push(PaintedBox {
                node: spec.node,
                x,
                y,
                width: w,
                height: h,
                border: [b.top as u32, b.right as u32, b.bottom as u32, b.left as u32],
                border_color: spec.border,
                background: spec.background,
            });
        }
        out.height = out.height.max(y.max(0) as u32 + h.min(i32::MAX as u32));
        let left = (x as f32 + b.left + p.left) as u32;
        let top = (y as f32 + b.top + p.top) as u32;
        let cw = (l.size.width - b.left - b.right - p.left - p.right) as u32;
        match tree.get_node_context(id) {
            Some(Leaf::Text(runs)) => {
                text(runs, cw, measure, Some(&mut out.fragments), [left, top]);
            }
            Some(Leaf::Image(node, _, link)) => {
                let height = (l.size.height - b.top - b.bottom - p.top - p.bottom) as u32;
                out.pictures.insert((left, top), *node);
                out.fragments.push(Fragment {
                    text: "\u{fffc}",
                    font_size: 20,
                    underline: false,
                    background: None,
                    x: left,
                    y: top,
                    width: cw,
                    height,
                    color: None,
                    link: *link,
                });
            }
            None => {}
        }
        for child in tree.children(id).ok()?.into_iter().rev() {
            stack.push((child, x, y))
        }
    }
    for f in &out.fragments {
        f.x.checked_add(f.width)?;
        out.height = out.height.max(f.y.checked_add(f.height)?);
    }
    Some(out)
}
