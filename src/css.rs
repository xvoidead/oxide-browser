//! Small author cascade for the text backend. Unsupported selectors are ignored.
use crate::dom::{Dom, NodeId, NodeRef};
use std::collections::HashMap;

#[derive(Clone, Copy, Default)]
pub(crate) struct Style {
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
}

#[derive(Clone, Copy, Default)]
pub(crate) enum Align {
    #[default]
    Left,
    Center,
    Right,
}

type Rank = (bool, u8, usize);
#[derive(Default, Copy, Clone)]
struct Cascade {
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

fn rgb(s: &str) -> Option<[u8; 3]> {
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
    fn merge(&mut self, other: Self) {
        choose(&mut self.color, other.color);
        choose(&mut self.display, other.display);
        choose(&mut self.align, other.align);
        choose(&mut self.line_height, other.line_height);
    }
    fn parse(&mut self, body: &str, specificity: u8, order: usize) {
        for decl in body.split(';') {
            let Some((key, value)) = decl.split_once(':') else {
                continue;
            };
            let value = value.trim().to_ascii_lowercase();
            let important = value.strip_suffix("!important");
            let value = important.unwrap_or(&value).trim();
            let rank = (important.is_some(), specificity, order);
            match key.trim().to_ascii_lowercase().as_str() {
                "color" => choose(&mut self.color, rgb(value).map(|c| (rank, c))),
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
pub(crate) struct Styles(HashMap<NodeId, Style>);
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
    pub fn new(dom: &Dom) -> Self {
        Self::with_sheets(dom, &HashMap::new())
    }
    pub(crate) fn with_sheets(dom: &Dom, sheets: &HashMap<NodeId, String>) -> Self {
        let mut rules = HashMap::<String, Cascade>::new();
        let mut order = 0;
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
                        let (key, weight) = match selector.as_bytes().first() {
                            Some(b'#') => (selector.to_owned(), 3),
                            Some(b'.') => (selector.to_owned(), 2),
                            Some(b'*') => (selector.to_owned(), 0),
                            _ => (selector.to_ascii_lowercase(), 1),
                        };
                        let mut rule = declarations;
                        if let Some((ref mut rank, _)) = rule.color {
                            rank.1 = weight;
                        }
                        if let Some((ref mut rank, _)) = rule.display {
                            rank.1 = weight;
                        }
                        rules.entry(key).or_default().merge(rule);
                    }
                }
            }
        }
        let mut result = Self::default();
        for n in dom.elements() {
            let mut c = Cascade::default();
            let mut apply = |key: &str| {
                if let Some(rule) = rules.get(key) {
                    c.merge(*rule)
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
                c.parse(inline, 4, order + 1);
            }
            if c.align.is_some()
                || c.line_height.is_some()
                || c.color.is_some()
                || c.display.is_some()
            {
                result.0.insert(
                    n.id(),
                    Style {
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
