//! CSS values for the native box tree. Reject unbounded track expansion.
use crate::css::rgb;
use taffy::prelude::*;

#[derive(Clone, PartialEq)]
pub(crate) struct BoxStyle {
    pub style: Style,
    pub background: Option<[u8; 3]>,
    pub border: [u8; 3],
    pub order: i32,
}
impl Default for BoxStyle {
    fn default() -> Self {
        Self {
            style: Style {
                display: Display::Block,
                box_sizing: BoxSizing::ContentBox,
                ..Default::default()
            },
            background: None,
            border: [0; 3],
            order: 0,
        }
    }
}

fn number(s: &str) -> Option<f32> {
    s.parse::<f32>()
        .ok()
        .filter(|n| n.is_finite() && (0.0..=1_000_000.).contains(n))
}
fn size<T: FromLength + FromPercent>(s: &str) -> Option<T> {
    if let Some(v) = s.strip_suffix('%') {
        Some(percent(number(v)? / 100.))
    } else if s == "0" {
        Some(length(0f32))
    } else {
        Some(length(number(s.strip_suffix("px")?)?))
    }
}
fn dim<T: FromLength + FromPercent + TaffyAuto>(s: &str) -> Option<T> {
    if s == "auto" { Some(auto()) } else { size(s) }
}
fn margin(s: &str) -> Option<LengthPercentageAuto> {
    if let Some(v) = s.strip_prefix('-') {
        if let Some(p) = v.strip_suffix('%') {
            Some(percent(-number(p)? / 100.))
        } else {
            Some(length(-number(v.strip_suffix("px")?)?))
        }
    } else {
        dim(s)
    }
}
fn sides<T: Copy>(s: &str, parse: fn(&str) -> Option<T>) -> Option<Rect<T>> {
    let mut it = s.split_ascii_whitespace();
    let top = parse(it.next()?)?;
    let right = if let Some(v) = it.next() {
        parse(v)?
    } else {
        top
    };
    let bottom = if let Some(v) = it.next() {
        parse(v)?
    } else {
        top
    };
    let left = if let Some(v) = it.next() {
        parse(v)?
    } else {
        right
    };
    it.next().is_none().then_some(Rect {
        left,
        right,
        top,
        bottom,
    })
}
fn items(v: &str) -> Option<AlignItems> {
    Some(match v {
        "start" | "flex-start" => AlignItems::FlexStart,
        "end" | "flex-end" => AlignItems::FlexEnd,
        "center" => AlignItems::Center,
        "stretch" => AlignItems::Stretch,
        "baseline" => AlignItems::Baseline,
        _ => return None,
    })
}
fn content(v: &str) -> Option<AlignContent> {
    Some(match v {
        "start" | "flex-start" => AlignContent::FlexStart,
        "end" | "flex-end" => AlignContent::FlexEnd,
        "center" => AlignContent::Center,
        "stretch" => AlignContent::Stretch,
        "space-between" => AlignContent::SpaceBetween,
        "space-around" => AlignContent::SpaceAround,
        "space-evenly" => AlignContent::SpaceEvenly,
        _ => return None,
    })
}
fn track(s: &str) -> Option<TrackSizingFunction> {
    if let Some(v) = s.strip_suffix("fr") {
        return Some(fr(number(v)?));
    }
    if let Some(pair) = s.strip_prefix("minmax(").and_then(|v| v.strip_suffix(')')) {
        let (a, b) = pair.split_once(',')?;
        let max = if let Some(v) = b.trim().strip_suffix("fr") {
            fr(number(v)?)
        } else {
            dim(b.trim())?
        };
        return Some(minmax(dim(a.trim())?, max));
    }
    match s {
        "min-content" => Some(min_content()),
        "max-content" => Some(max_content()),
        _ => dim(s),
    }
}
fn tracks(s: &str) -> Option<Vec<TrackSizingFunction>> {
    let mut result = Vec::new();
    let mut depth = 0u32;
    let parts = s
        .split(|c: char| {
            match c {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                _ => {}
            }
            depth == 0 && c.is_ascii_whitespace()
        })
        .filter(|v| !v.is_empty());
    for part in parts {
        if let Some(body) = part
            .strip_prefix("repeat(")
            .and_then(|v| v.strip_suffix(')'))
        {
            let (n, items) = body.split_once(',')?;
            let n = n.trim().parse::<usize>().ok()?;
            if n == 0 || n > 64 || items.contains("repeat(") {
                return None;
            }
            let group = tracks(items)?;
            if n * group.len() > 64 - result.len() {
                return None;
            }
            for _ in 0..n {
                result.extend_from_slice(&group);
            }
        } else {
            if result.len() == 64 {
                return None;
            }
            result.push(track(part)?);
        }
    }
    (!result.is_empty()).then_some(result)
}
fn placement<T: TaffyGridLine + TaffyGridSpan + TaffyAuto>(s: &str) -> Option<T> {
    let s = s.trim();
    if s == "auto" {
        return Some(auto());
    }
    if let Some(v) = s.strip_prefix("span ") {
        let n = v.parse::<u16>().ok()?;
        return (1..=64).contains(&n).then(|| span(n));
    }
    let n = s.parse::<i16>().ok()?;
    (n != 0 && n.unsigned_abs() <= 64).then(|| line(n))
}
pub(crate) fn supports(k: &str) -> bool {
    matches!(
        k,
        "width"
            | "height"
            | "min-width"
            | "min-height"
            | "max-width"
            | "max-height"
            | "box-sizing"
            | "background"
            | "background-color"
            | "gap"
            | "row-gap"
            | "column-gap"
            | "order"
            | "place-items"
            | "place-content"
            | "aspect-ratio"
            | "position"
            | "top"
            | "bottom"
            | "left"
            | "right"
    ) || [
        "margin", "padding", "border", "grid", "flex", "align", "justify",
    ]
    .iter()
    .any(|p| k.starts_with(p))
}

impl BoxStyle {
    pub fn apply(&mut self, k: &str, v: &str) -> Option<()> {
        let s = &mut self.style;
        match k {
            "width" => s.size.width = dim(v)?,
            "height" => s.size.height = dim(v)?,
            "min-width" => s.min_size.width = dim(v)?,
            "min-height" => s.min_size.height = dim(v)?,
            "max-width" => s.max_size.width = dim(v)?,
            "max-height" => s.max_size.height = dim(v)?,
            "aspect-ratio" => {
                let (a, b) = v.split_once('/').unwrap_or((v, "1"));
                let ratio = number(a.trim())? / number(b.trim())?;
                if ratio.is_finite() && ratio > 0. {
                    s.aspect_ratio = Some(ratio)
                }
            }
            "box-sizing" => {
                s.box_sizing = match v {
                    "border-box" => BoxSizing::BorderBox,
                    "content-box" => BoxSizing::ContentBox,
                    _ => return None,
                }
            }
            "position" => {
                s.position = match v {
                    "absolute" => Position::Absolute,
                    "relative" | "static" => Position::Relative,
                    _ => return None,
                }
            }
            "left" => s.inset.left = margin(v)?,
            "right" => s.inset.right = margin(v)?,
            "top" => s.inset.top = margin(v)?,
            "bottom" => s.inset.bottom = margin(v)?,
            "margin" => s.margin = sides(v, margin)?,
            "margin-left" => s.margin.left = margin(v)?,
            "margin-right" => s.margin.right = margin(v)?,
            "margin-top" => s.margin.top = margin(v)?,
            "margin-bottom" => s.margin.bottom = margin(v)?,
            "padding" => s.padding = sides(v, size)?,
            "padding-left" => s.padding.left = size(v)?,
            "padding-right" => s.padding.right = size(v)?,
            "padding-top" => s.padding.top = size(v)?,
            "padding-bottom" => s.padding.bottom = size(v)?,
            "border-width" => s.border = sides(v, size)?,
            "border-left-width" => s.border.left = size(v)?,
            "border-right-width" => s.border.right = size(v)?,
            "border-top-width" => s.border.top = size(v)?,
            "border-bottom-width" => s.border.bottom = size(v)?,
            "border-color" => self.border = rgb(v)?,
            "border" | "border-left" | "border-right" | "border-top" | "border-bottom" => {
                let w = if v == "none" || v == "0" {
                    zero()
                } else {
                    let w = v.split_ascii_whitespace().find_map(size)?;
                    if !v.split_ascii_whitespace().any(|a| a == "solid") {
                        return None;
                    }
                    if let Some(col) = v.split_ascii_whitespace().find_map(rgb) {
                        self.border = col
                    }
                    w
                };
                match k {
                    "border-left" => s.border.left = w,
                    "border-right" => s.border.right = w,
                    "border-top" => s.border.top = w,
                    "border-bottom" => s.border.bottom = w,
                    _ => {
                        s.border = Rect {
                            left: w,
                            right: w,
                            top: w,
                            bottom: w,
                        }
                    }
                }
            }
            "background" | "background-color" => {
                self.background = if v == "transparent" {
                    None
                } else {
                    Some(rgb(v)?)
                }
            }
            "gap" => {
                let r = sides(v, size)?;
                s.gap = Size {
                    width: r.right,
                    height: r.top,
                };
            }
            "row-gap" => s.gap.height = size(v)?,
            "column-gap" => s.gap.width = size(v)?,
            "order" => self.order = v.parse().ok()?,
            "flex-direction" => {
                s.flex_direction = match v {
                    "row" => FlexDirection::Row,
                    "column" => FlexDirection::Column,
                    "row-reverse" => FlexDirection::RowReverse,
                    "column-reverse" => FlexDirection::ColumnReverse,
                    _ => return None,
                }
            }
            "flex-wrap" => {
                s.flex_wrap = match v {
                    "wrap" => FlexWrap::Wrap,
                    "nowrap" => FlexWrap::NoWrap,
                    "wrap-reverse" => FlexWrap::WrapReverse,
                    _ => return None,
                }
            }
            "flex-flow" => {
                for part in v.split_ascii_whitespace() {
                    self.apply(
                        if part.contains("wrap") {
                            "flex-wrap"
                        } else {
                            "flex-direction"
                        },
                        part,
                    )?;
                }
            }
            "justify-content" => s.justify_content = Some(content(v)?),
            "align-content" => s.align_content = Some(content(v)?),
            "align-items" => s.align_items = Some(items(v)?),
            "justify-items" => s.justify_items = Some(items(v)?),
            "align-self" => s.align_self = Some(items(v)?),
            "justify-self" => s.justify_self = Some(items(v)?),
            "place-items" => {
                let (a, b) = v.split_once(' ').unwrap_or((v, v));
                s.align_items = Some(items(a)?);
                s.justify_items = Some(items(b)?);
            }
            "place-content" => {
                let (a, b) = v.split_once(' ').unwrap_or((v, v));
                s.align_content = Some(content(a)?);
                s.justify_content = Some(content(b)?);
            }
            "flex-grow" => s.flex_grow = number(v)?,
            "flex-shrink" => s.flex_shrink = number(v)?,
            "flex-basis" => s.flex_basis = dim(v)?,
            "flex" => {
                let mut parts = v.split_ascii_whitespace();
                let (grow, shrink, basis) = match v {
                    "auto" => (1., 1., auto()),
                    "none" => (0., 0., auto()),
                    "initial" => (0., 1., auto()),
                    _ => {
                        let first = parts.next()?;
                        if let Some(g) = number(first) {
                            let mut sh = 1.;
                            let mut b = percent(0f32);
                            if let Some(second) = parts.next() {
                                if let Some(n) = number(second) {
                                    sh = n;
                                    if let Some(third) = parts.next() {
                                        b = dim(third)?
                                    }
                                } else {
                                    b = dim(second)?
                                }
                            }
                            (g, sh, b)
                        } else {
                            (1., 1., dim(first)?)
                        }
                    }
                };
                s.flex_grow = grow;
                s.flex_shrink = shrink;
                s.flex_basis = basis;
            }
            "grid-template-columns" => {
                s.grid_template_columns = tracks(v)?
                    .into_iter()
                    .map(GridTemplateComponent::Single)
                    .collect()
            }
            "grid-template-rows" => {
                s.grid_template_rows = tracks(v)?
                    .into_iter()
                    .map(GridTemplateComponent::Single)
                    .collect()
            }
            "grid-auto-columns" => s.grid_auto_columns = tracks(v)?,
            "grid-auto-rows" => s.grid_auto_rows = tracks(v)?,
            "grid-auto-flow" => {
                s.grid_auto_flow = match v {
                    "column" => GridAutoFlow::Column,
                    "row" => GridAutoFlow::Row,
                    "dense" | "row dense" => GridAutoFlow::RowDense,
                    "column dense" => GridAutoFlow::ColumnDense,
                    _ => return None,
                }
            }
            "grid-column" | "grid-row" => {
                let (a, b) = v.split_once('/').unwrap_or((v, "auto"));
                let l = Line {
                    start: placement(a)?,
                    end: placement(b)?,
                };
                if k == "grid-row" {
                    s.grid_row = l
                } else {
                    s.grid_column = l
                }
            }
            "grid-column-start" => s.grid_column.start = placement(v)?,
            "grid-column-end" => s.grid_column.end = placement(v)?,
            "grid-row-start" => s.grid_row.start = placement(v)?,
            "grid-row-end" => s.grid_row.end = placement(v)?,
            _ => return None,
        }
        Some(())
    }
}
