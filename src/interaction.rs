//! Keyboard events for rendered links. Navigation remains owned by the host.
use crate::{Action, document::Link, layout::Layout, render::Page};

#[derive(Clone, Copy, Debug)]
pub enum Key {
    Tab,
    ShiftTab,
    Enter,
    Escape,
}

struct Stop {
    id: usize,
    y: u32,
    height: u32,
    priority: i32,
}

pub(crate) struct Focus {
    stops: Vec<Stop>,
    cursor: Option<usize>,
}

impl Focus {
    pub(crate) fn new(layout: &Layout, links: &[Link<'_>]) -> Self {
        let mut seen = vec![false; links.len()];
        let mut stops = Vec::new();
        for f in layout.viewport(layout.height(), 0).visible() {
            let Some(id) = f.link else { continue };
            if std::mem::replace(&mut seen[id], true) {
                continue;
            }
            let node = links[id].element;
            let priority = node
                .attr("tabindex")
                .and_then(|v| v.trim().parse::<i32>().ok())
                .unwrap_or(0);
            if priority < 0
                || std::iter::successors(Some(node), |n| n.parent())
                    .any(|n| n.attr("inert").is_some())
            {
                continue;
            }
            stops.push(Stop {
                id,
                y: f.y,
                height: f.height,
                priority,
            });
        }
        stops.sort_by_key(|s| (s.priority == 0, s.priority));
        Self {
            stops,
            cursor: None,
        }
    }

    pub(crate) fn id(&self) -> Option<usize> {
        self.cursor.map(|i| self.stops[i].id)
    }
}

impl<'a> Page<'a> {
    /// Restore a rendered link after reflow of the same document.
    pub fn restore_focus(&mut self, node: crate::dom::NodeId) {
        self.focus.cursor = self
            .focus
            .stops
            .iter()
            .position(|stop| self.links[stop.id].element.id() == node);
    }

    pub fn focused_link(&self) -> Option<&Link<'a>> {
        self.links.get(self.focus.id()?)
    }

    /// Tab cycles inside this page. Enter returns an action for Tab or LocalPages.
    pub fn key(&mut self, key: Key) -> Option<Action<'_>> {
        let n = self.focus.stops.len();
        if n == 0 {
            return None;
        }
        self.focus.cursor = match key {
            Key::Tab => Some(self.focus.cursor.map_or(0, |i| (i + 1) % n)),
            Key::ShiftTab => Some(
                self.focus
                    .cursor
                    .unwrap_or(0)
                    .checked_sub(1)
                    .unwrap_or(n - 1),
            ),
            Key::Escape => None,
            Key::Enter => return Some(Action::Open(self.focused_link()?.url.as_str())),
        };
        None
    }

    /// Scroll just enough to expose the first fragment of the focused link.
    pub fn focus_scroll(&self, height: u32, scroll: u32) -> u32 {
        let top = self.layout.viewport(height, scroll).scroll_offset();
        let Some(i) = self.focus.cursor else {
            return top;
        };
        let stop = &self.focus.stops[i];
        if stop.y < top || height < stop.height {
            stop.y
        } else {
            top.max((stop.y + stop.height).saturating_sub(height))
        }
    }
}
