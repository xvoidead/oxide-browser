//! Oxide's document tree. Only the builder can change node relationships.
//! Arena indices stay stable during HTML error recovery and moves.

mod builder;
use html5ever::{QualName, ns, tree_builder::QuirksMode};
use std::iter::successors;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct NodeId(usize);

pub enum NodeKind {
    Document,
    Fragment,
    Doctype {
        name: String,
        public_id: String,
        system_id: String,
    },
    Element(Element),
    Text(String),
    Comment(String),
    ProcessingInstruction {
        target: String,
        data: String,
    },
}

pub struct Element {
    pub name: QualName,
    pub attributes: Vec<(QualName, String)>,
    template: Option<NodeId>,
    mathml_integration: bool,
}

struct Node {
    kind: NodeKind,
    parent: Option<NodeId>,
    children: Vec<NodeId>,
}

pub struct Dom {
    nodes: Vec<Node>,
    quirks: QuirksMode,
}

impl Dom {
    pub fn root(&self) -> NodeRef<'_> {
        self.node(NodeId(0))
    }

    fn node(&self, id: NodeId) -> NodeRef<'_> {
        NodeRef { dom: self, id }
    }

    pub fn quirks_mode(&self) -> QuirksMode {
        self.quirks
    }

    pub fn elements(&self) -> impl Iterator<Item = NodeRef<'_>> {
        self.root()
            .subtree()
            .filter(|n| matches!(n.kind(), NodeKind::Element(_)))
    }

    /// First match in document order, excluding detached template fragments.
    pub fn get_element_by_id(&self, id: &str) -> Option<NodeRef<'_>> {
        if id.is_empty() {
            return None;
        }
        self.elements().find(|node| node.attr("id") == Some(id))
    }

    pub fn body(&self) -> Option<NodeRef<'_>> {
        self.elements()
            .find(|node| matches!(node.html_name(), Some("body" | "frameset")))
    }
}

#[derive(Clone, Copy)]
pub struct NodeRef<'a> {
    dom: &'a Dom,
    id: NodeId,
}

impl<'a> NodeRef<'a> {
    /// Unique within this document, independent of tree order.
    pub fn id(self) -> NodeId {
        self.id
    }

    pub fn kind(self) -> &'a NodeKind {
        &self.dom.nodes[self.id.0].kind
    }

    pub fn parent(self) -> Option<Self> {
        self.dom.nodes[self.id.0].parent.map(|id| self.dom.node(id))
    }

    pub fn children(self) -> impl DoubleEndedIterator<Item = Self> {
        self.dom.nodes[self.id.0]
            .children
            .iter()
            .map(move |&id| self.dom.node(id))
    }

    /// Iterative preorder, including this node. Template fragments are separate.
    pub fn subtree(self) -> impl Iterator<Item = Self> {
        let mut pending = Vec::new();
        successors(Some(self), move |node| {
            pending.extend(node.children().rev());
            pending.pop()
        })
    }

    pub fn template_contents(self) -> Option<Self> {
        match self.kind() {
            NodeKind::Element(e) => e.template.map(|id| self.dom.node(id)),
            _ => None,
        }
    }

    pub fn html_name(self) -> Option<&'a str> {
        match self.kind() {
            NodeKind::Element(e) if e.name.ns == ns!(html) => Some(&e.name.local),
            _ => None,
        }
    }

    pub fn attr(self, name: &str) -> Option<&'a str> {
        let NodeKind::Element(e) = self.kind() else {
            return None;
        };
        e.attributes
            .iter()
            .find(|(key, _)| key.ns == ns!() && &*key.local == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn text(self) -> impl Iterator<Item = &'a str> {
        self.subtree().filter_map(|node| match node.kind() {
            NodeKind::Text(s) => Some(s.as_str()),
            _ => None,
        })
    }
}
