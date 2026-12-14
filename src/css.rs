//! Small author cascade for the text backend. Unsupported selectors are ignored.
type Declarations = Box<[(Arc<str>, Arc<str>)]>;
use crate::dom::{Dom, NodeId, NodeRef};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy, Default)]
pub(crate) struct Style {
    pub background: Option<[u8; 3]>,
    pub size: Option<u16>,
    pub margin: Option<[u16; 4]>,
    pub padding: Option<[u16; 4]>,
    pub width: Option<Length>,
    pub max_width: Option<Length>,
    pub underline: Option<bool>,
    pub color: Option<[u8; 3]>,
    pub align: Option<Align>,
    pub line_height: Option<u16>,
    pub display: Option<Display>,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Display {
    None,
    Block,
    Inline,
    Flex,
    Grid,
}

#[derive(Clone, Copy, Default)]
pub(crate) enum Align {
    #[default]
    Left,
    Center,
    Right,
}

type Rank = (bool, u32, usize);
#[derive(Default, Clone)]
struct Cascade {
    background: Option<(Rank, [u8; 3])>,
    size: Option<(Rank, u16)>,
    margin: Option<(Rank, [u16; 4])>,
    padding: Option<(Rank, [u16; 4])>,
    width: Option<(Rank, Length)>,
    max_width: Option<(Rank, Length)>,
    underline: Option<(Rank, bool)>,
    geometry: Vec<(Rank, Arc<str>, Arc<str>)>,
    color: Option<(Rank, [u8; 3])>,
    align: Option<(Rank, Align)>,
    line_height: Option<(Rank, u16)>,
    display: Option<(Rank, Display)>,
}

fn choose<T: Copy>(slot: &mut Option<(Rank, T)>, value: Option<(Rank, T)>) {
    if let Some((rank, _)) = value
        && slot.is_none_or(|(old, _)| rank >= old)
    {
        *slot = value;
    }
}

pub(crate) fn rgb(s: &str) -> Option<[u8; 3]> {
    match s {
        "red" => Some([255, 0, 0]),
        "blue" => Some([0, 0, 255]),
        "green" => Some([0, 128, 0]),
        "white" => Some([255; 3]),
        "black" => Some([0; 3]),
        _ => {
            let hex = s.strip_prefix('#')?;
            if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let n = u32::from_str_radix(hex, 16).ok()?;
            match hex.len() {
                3 => Some([
                    ((n >> 8) as u8) * 17,
                    ((n >> 4) & 15) as u8 * 17,
                    (n & 15) as u8 * 17,
                ]),
                6 => Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]),
                _ => None,
            }
        }
    }
}

impl Cascade {
    fn set_weight(&mut self, weight: u32) {
        if let Some((rank, _)) = &mut self.background {
            rank.1 = weight;
        }
        if let Some((rank, _)) = &mut self.size {
            rank.1 = weight;
        }
        if let Some((rank, _)) = &mut self.margin {
            rank.1 = weight;
        }
        if let Some((rank, _)) = &mut self.padding {
            rank.1 = weight;
        }
        if let Some((rank, _)) = &mut self.width {
            rank.1 = weight;
        }
        if let Some((rank, _)) = &mut self.max_width {
            rank.1 = weight;
        }
        if let Some((rank, _)) = &mut self.underline {
            rank.1 = weight;
        }
        for (rank, _, _) in &mut self.geometry {
            rank.1 = weight;
        }
        if let Some((rank, _)) = &mut self.color {
            rank.1 = weight;
        }
        if let Some((rank, _)) = &mut self.align {
            rank.1 = weight;
        }
        if let Some((rank, _)) = &mut self.line_height {
            rank.1 = weight;
        }
        if let Some((rank, _)) = &mut self.display {
            rank.1 = weight;
        }
    }
    fn merge(&mut self, other: &Self) {
        self.geometry.extend(
            other
                .geometry
                .iter()
                .take(128usize.saturating_sub(self.geometry.len()))
                .cloned(),
        );
        choose(&mut self.background, other.background);
        choose(&mut self.size, other.size);
        choose(&mut self.margin, other.margin);
        choose(&mut self.padding, other.padding);
        choose(&mut self.width, other.width);
        choose(&mut self.max_width, other.max_width);
        choose(&mut self.underline, other.underline);
        choose(&mut self.color, other.color);
        choose(&mut self.display, other.display);
        choose(&mut self.align, other.align);
        choose(&mut self.line_height, other.line_height);
    }
    fn parse(&mut self, body: &str, specificity: u32, order: usize) {
        for decl in body.split(';') {
            let Some((key, value)) = decl.split_once(':') else {
                continue;
            };
            let value = value.trim().to_ascii_lowercase();
            let important = value.strip_suffix("!important");
            let value = important.unwrap_or(&value).trim();
            let rank = (important.is_some(), specificity, order);
            let key = key.trim().to_ascii_lowercase();
            if crate::box_style::supports(&key) && value.len() <= 1024 && self.geometry.len() < 128
            {
                self.geometry
                    .push((rank, key.as_str().into(), value.into()));
            }
            match key.as_str() {
                "color" => choose(&mut self.color, rgb(value).map(|c| (rank, c))),
                "background" | "background-color" => {
                    choose(&mut self.background, rgb(value).map(|v| (rank, v)))
                }
                "font-size" => choose(
                    &mut self.size,
                    pixels(value)
                        .filter(|v| (1..=256).contains(v))
                        .map(|v| (rank, v)),
                ),
                "width" => choose(&mut self.width, length(value).map(|v| (rank, v))),
                "max-width" => choose(&mut self.max_width, length(value).map(|v| (rank, v))),
                "margin" => choose(&mut self.margin, edges(value).map(|v| (rank, v))),
                "padding" => choose(&mut self.padding, edges(value).map(|v| (rank, v))),
                "text-decoration" => match value {
                    "none" => choose(&mut self.underline, Some((rank, false))),
                    "underline" => choose(&mut self.underline, Some((rank, true))),
                    _ => {}
                },
                "text-align" => {
                    let align = match value {
                        "left" => Align::Left,
                        "center" => Align::Center,
                        "right" => Align::Right,
                        _ => continue,
                    };
                    choose(&mut self.align, Some((rank, align)));
                }
                "line-height" => {
                    if let Some(px) = value
                        .strip_suffix("px")
                        .and_then(|v| v.parse::<u16>().ok())
                        .filter(|&v| v > 0)
                    {
                        choose(&mut self.line_height, Some((rank, px)));
                    }
                }
                "display" => {
                    let d = match value {
                        "none" => Display::None,
                        "block" => Display::Block,
                        "inline" => Display::Inline,
                        "flex" | "inline-flex" => Display::Flex,
                        "grid" | "inline-grid" => Display::Grid,
                        _ => continue,
                    };
                    choose(&mut self.display, Some((rank, d)));
                }
                _ => {}
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Styles(
    HashMap<NodeId, Style>,
    pub(crate) HashMap<NodeId, Declarations>,
);
pub(crate) fn screen(n: NodeRef<'_>) -> bool {
    n.attr("media").is_none_or(|m| {
        m.split(',').any(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "" | "all" | "screen"
            )
        })
    })
}
impl Styles {
    pub fn has_containers(&self) -> bool {
        self.0
            .values()
            .any(|s| matches!(s.display, Some(Display::Flex | Display::Grid)))
    }
    pub fn new(dom: &Dom) -> Self {
        Self::with_sheets(dom, &HashMap::new())
    }
    pub(crate) fn with_sheets(dom: &Dom, sheets: &HashMap<NodeId, String>) -> Self {
        let mut rules = HashMap::<String, Vec<(Selector, Cascade)>>::new();
        let mut order = 0;
        // Bound fan-out from comma-separated selectors and repeated class matches.
        let mut rule_budget = 32768usize;
        for tag in dom
            .elements()
            .filter(|n| matches!(n.html_name(), Some("style" | "link")) && screen(*n))
        {
            let external = sheets.get(&tag.id()).map(String::as_str);
            let inline = tag.text().filter(|_| tag.html_name() == Some("style"));
            for text in inline.chain(external) {
                let mut rest = text;
                let mut css = String::new();
                while let Some((before, comment)) = rest.split_once("/*") {
                    css.push_str(before);
                    rest = comment.split_once("*/").map_or("", |(_, after)| after);
                }
                css.push_str(rest);
                for rule in css.split('}') {
                    let Some((selectors, body)) = rule.split_once('{') else {
                        continue;
                    };
                    if body.contains('{') || selectors.starts_with('@') {
                        continue;
                    }
                    order += 1;
                    // Bound work for large selector lists.
                    let mut declarations = Cascade::default();
                    declarations.parse(body, 0, order);
                    for selector in selectors.split(',').map(str::trim).take(256) {
                        let Some((key, selector, weight)) = Selector::parse(selector) else {
                            continue;
                        };
                        if declarations.geometry.len() > rule_budget {
                            declarations.geometry.clear();
                        }
                        rule_budget -= declarations.geometry.len();
                        let mut rule = declarations.clone();
                        rule.set_weight(weight);
                        rules.entry(key).or_default().push((selector, rule));
                    }
                }
            }
        }
        let mut result = Self::default();
        let mut property_budget = 65536usize;
        let mut budget = 4_000_000usize;
        for n in dom.elements() {
            let mut c = Cascade::default();
            let mut apply = |key: &str| {
                if let Some(group) = rules.get(key) {
                    for (selector, rule) in group {
                        if budget == 0 {
                            break;
                        }
                        if selector.matches(n, &mut budget) {
                            c.merge(rule);
                        }
                    }
                }
            };
            if !rules.is_empty() {
                apply("*");
                if let Some(name) = n.html_name() {
                    apply(name);
                }
                if let Some(id) = n.attr("id") {
                    apply(&format!("#{id}"));
                }
                for class in n.attr("class").unwrap_or_default().split_ascii_whitespace() {
                    apply(&format!(".{class}"));
                }
            }
            if let Some(inline) = n.attr("style") {
                c.parse(inline, u32::MAX, order + 1);
            }
            if c.geometry.len() > property_budget {
                c.geometry.clear();
            }
            property_budget -= c.geometry.len();
            if result.1.len() < 4097
                && (!c.geometry.is_empty()
                    || matches!(c.display, Some((_, Display::Flex | Display::Grid))))
            {
                c.geometry.sort_by_key(|d| d.0);
                result.1.insert(
                    n.id(),
                    c.geometry.into_iter().map(|(_, k, v)| (k, v)).collect(),
                );
            }
            if c.background.is_some()
                || c.size.is_some()
                || c.margin.is_some()
                || c.padding.is_some()
                || c.width.is_some()
                || c.max_width.is_some()
                || c.underline.is_some()
                || c.align.is_some()
                || c.line_height.is_some()
                || c.color.is_some()
                || c.display.is_some()
            {
                result.0.insert(
                    n.id(),
                    Style {
                        background: c.background.map(|v| v.1),
                        size: c.size.map(|v| v.1),
                        margin: c.margin.map(|v| v.1),
                        padding: c.padding.map(|v| v.1),
                        width: c.width.map(|v| v.1),
                        max_width: c.max_width.map(|v| v.1),
                        underline: c.underline.map(|v| v.1),
                        align: c.align.map(|v| v.1),
                        line_height: c.line_height.map(|v| v.1),
                        color: c.color.map(|v| v.1),
                        display: c.display.map(|v| v.1),
                    },
                );
            }
        }
        result
    }
    pub fn get(&self, n: NodeRef<'_>) -> Style {
        self.0.get(&n.id()).copied().unwrap_or_default()
    }
}

// Match right-to-left. Each component stores whether its left neighbor
// must be the immediate parent. Limit both selector depth and DOM work.
struct Selector(Vec<(Vec<String>, bool)>);
impl Selector {
    fn parse(source: &str) -> Option<(String, Self, u32)> {
        if source.len() > 512 {
            return None;
        }
        let mut parts = Vec::new();
        let mut direct = false;
        let mut weight = 0;
        for part in source.replace('>', " > ").split_ascii_whitespace() {
            if part == ">" {
                if parts.is_empty() || direct {
                    return None;
                }
                direct = true;
                continue;
            }
            if parts.len() == 16 {
                return None;
            }
            let mut tests = Vec::new();
            let mut tail = part;
            while !tail.is_empty() {
                let prefix = tail.starts_with(['#', '.']);
                let from = usize::from(prefix);
                let end = tail[from..]
                    .find(['#', '.'])
                    .map_or(tail.len(), |i| i + from);
                let (test, rest) = tail.split_at(end);
                if test != "*"
                    && (end == from
                        || !test[from..]
                            .chars()
                            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')))
                {
                    return None;
                }
                weight += match test.as_bytes()[0] {
                    b'#' => 1 << 20,
                    b'.' => 1 << 10,
                    b'*' => 0,
                    _ => 1,
                };
                tests.push(if prefix {
                    test.to_owned()
                } else {
                    test.to_ascii_lowercase()
                });
                tail = rest;
            }
            parts.push((tests, direct));
            direct = false;
        }
        if direct {
            return None;
        }
        let key = parts.last()?.0.last()?.clone();
        Some((key, Self(parts), weight))
    }

    fn matches(&self, n: NodeRef<'_>, budget: &mut usize) -> bool {
        // The index already matched the rightmost token.
        if self.0.len() == 1 && self.0[0].0.len() == 1 {
            *budget -= 1;
            return true;
        }
        let mut stack = vec![(n, self.0.len() - 1, false)];
        while let Some((node, i, ancestors)) = stack.pop() {
            if *budget == 0 {
                return false;
            }
            *budget -= 1;
            let (tests, direct) = &self.0[i];
            if ancestors && let Some(parent) = node.parent() {
                stack.push((parent, i, true));
            }
            if !tests.iter().all(|s| match s.as_bytes()[0] {
                b'#' => node.attr("id") == Some(&s[1..]),
                b'.' => node
                    .attr("class")
                    .is_some_and(|v| v.split_ascii_whitespace().any(|c| c == &s[1..])),
                b'*' => node.html_name().is_some(),
                _ => node.html_name() == Some(s.as_str()),
            }) {
                continue;
            }
            if i == 0 {
                return true;
            }
            if let Some(parent) = node.parent() {
                stack.push((parent, i - 1, !direct));
            }
        }
        false
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Length {
    Px(u16),
    Percent(u16),
}
impl Length {
    pub fn resolve(self, available: u32) -> u32 {
        match self {
            Self::Px(px) => u32::from(px),
            Self::Percent(p) => {
                ((u64::from(available) * u64::from(p) / 100).min(u64::from(u32::MAX))) as u32
            }
        }
    }
}

fn pixels(s: &str) -> Option<u16> {
    if s == "0" {
        Some(0)
    } else {
        s.strip_suffix("px")?.parse().ok()
    }
}
fn length(s: &str) -> Option<Length> {
    if let Some(p) = s.strip_suffix('%') {
        Some(Length::Percent(p.parse().ok()?))
    } else {
        pixels(s).map(Length::Px)
    }
}
fn edges(s: &str) -> Option<[u16; 4]> {
    let mut parts = s.split_ascii_whitespace();
    let top = pixels(parts.next()?)?;
    let right = match parts.next() {
        Some(v) => pixels(v)?,
        None => top,
    };
    let bottom = match parts.next() {
        Some(v) => pixels(v)?,
        None => top,
    };
    let left = match parts.next() {
        Some(v) => pixels(v)?,
        None => right,
    };
    parts.next().is_none().then_some([top, right, bottom, left])
}
