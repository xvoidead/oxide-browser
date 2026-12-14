use super::{Dom, Element, Node, NodeId, NodeKind};
use html5ever::{
    Attribute, ParseOpts, QualName, parse_document,
    tendril::{StrTendril, TendrilSink},
    tree_builder::{ElementFlags, NodeOrText, QuirksMode, TreeSink},
};
use std::{
    borrow::Cow,
    cell::{Ref, RefCell},
};

const ROOT: NodeId = NodeId(0);

impl Dom {
    pub fn parse(source: &str) -> Self {
        let mut dom = Self {
            nodes: Vec::new(),
            quirks: QuirksMode::NoQuirks,
        };
        dom.create(NodeKind::Document);
        // Oxide does not run scripts. Parse the fallback markup in noscript.
        let mut options = ParseOpts::default();
        options.tree_builder.scripting_enabled = false;
        parse_document(Builder(RefCell::new(dom)), options).one(source)
    }

    fn create(&mut self, kind: NodeKind) -> NodeId {
        let id = NodeId(self.nodes.len());
        self.nodes.push(Node {
            kind,
            parent: None,
            children: Vec::new(),
        });
        id
    }

    fn element(&self, id: NodeId) -> &Element {
        let NodeKind::Element(e) = &self.nodes[id.0].kind else {
            unreachable!("html5ever requires an element handle")
        };
        e
    }

    fn detach(&mut self, id: NodeId) {
        if let Some(parent) = self.nodes[id.0].parent.take() {
            self.nodes[parent.0].children.retain(|&child| child != id);
        }
    }

    // Both ordinary insertion and table foster parenting must merge text.
    fn insert(&mut self, parent: NodeId, before: Option<NodeId>, child: NodeOrText<NodeId>) {
        if let NodeOrText::AppendNode(id) = child {
            self.detach(id);
        }
        let children = &self.nodes[parent.0].children;
        let at = before
            .and_then(|id| children.iter().rposition(|&n| n == id))
            .unwrap_or(children.len());
        let id = match child {
            NodeOrText::AppendNode(id) => id,
            NodeOrText::AppendText(text) => {
                if let Some(&prev) = children[..at].last()
                    && let NodeKind::Text(s) = &mut self.nodes[prev.0].kind
                {
                    s.push_str(&text);
                    return;
                }
                self.create(NodeKind::Text(text.to_string()))
            }
        };
        self.nodes[id.0].parent = Some(parent);
        self.nodes[parent.0].children.insert(at, id);
    }
}

struct Builder(RefCell<Dom>);

impl TreeSink for Builder {
    type Output = Dom;
    type Handle = NodeId;
    type ElemName<'a> = Ref<'a, QualName>;

    fn finish(self) -> Dom {
        self.0.into_inner()
    }
    // HTML syntax errors are recoverable. Do not retain source snippets.
    fn parse_error(&self, _: Cow<'static, str>) {}
    fn get_document(&self) -> NodeId {
        ROOT
    }
    fn same_node(&self, a: &NodeId, b: &NodeId) -> bool {
        a == b
    }
    fn set_quirks_mode(&self, mode: QuirksMode) {
        self.0.borrow_mut().quirks = mode;
    }

    fn elem_name<'a>(&'a self, id: &NodeId) -> Ref<'a, QualName> {
        Ref::map(self.0.borrow(), |dom| &dom.element(*id).name)
    }

    fn create_element(&self, name: QualName, attrs: Vec<Attribute>, flags: ElementFlags) -> NodeId {
        let mut dom = self.0.borrow_mut();
        let template = flags.template.then(|| dom.create(NodeKind::Fragment));
        dom.create(NodeKind::Element(Element {
            name,
            template,
            attributes: attrs
                .into_iter()
                .map(|a| (a.name, a.value.to_string()))
                .collect(),
            mathml_integration: flags.mathml_annotation_xml_integration_point,
        }))
    }

    fn get_template_contents(&self, id: &NodeId) -> NodeId {
        self.0
            .borrow()
            .element(*id)
            .template
            .expect("template handle")
    }

    fn is_mathml_annotation_xml_integration_point(&self, id: &NodeId) -> bool {
        self.0.borrow().element(*id).mathml_integration
    }

    fn create_comment(&self, text: StrTendril) -> NodeId {
        self.0
            .borrow_mut()
            .create(NodeKind::Comment(text.to_string()))
    }

    fn create_pi(&self, target: StrTendril, data: StrTendril) -> NodeId {
        self.0.borrow_mut().create(NodeKind::ProcessingInstruction {
            target: target.to_string(),
            data: data.to_string(),
        })
    }

    fn append_doctype_to_document(
        &self,
        name: StrTendril,
        public_id: StrTendril,
        system_id: StrTendril,
    ) {
        let mut dom = self.0.borrow_mut();
        let id = dom.create(NodeKind::Doctype {
            name: name.to_string(),
            public_id: public_id.to_string(),
            system_id: system_id.to_string(),
        });
        dom.insert(ROOT, None, NodeOrText::AppendNode(id));
    }

    fn append(&self, parent: &NodeId, child: NodeOrText<NodeId>) {
        self.0.borrow_mut().insert(*parent, None, child);
    }

    fn append_before_sibling(&self, sibling: &NodeId, child: NodeOrText<NodeId>) {
        let mut dom = self.0.borrow_mut();
        if let Some(parent) = dom.nodes[sibling.0].parent {
            dom.insert(parent, Some(*sibling), child);
        }
    }

    fn append_based_on_parent_node(
        &self,
        element: &NodeId,
        previous: &NodeId,
        child: NodeOrText<NodeId>,
    ) {
        if self.0.borrow().nodes[element.0].parent.is_some() {
            self.append_before_sibling(element, child);
        } else {
            self.append(previous, child);
        }
    }

    fn add_attrs_if_missing(&self, target: &NodeId, attrs: Vec<Attribute>) {
        let mut dom = self.0.borrow_mut();
        if let NodeKind::Element(e) = &mut dom.nodes[target.0].kind {
            for attr in attrs {
                if !e.attributes.iter().any(|(name, _)| *name == attr.name) {
                    e.attributes.push((attr.name, attr.value.to_string()));
                }
            }
        }
    }

    fn remove_from_parent(&self, id: &NodeId) {
        self.0.borrow_mut().detach(*id);
    }

    fn reparent_children(&self, id: &NodeId, parent: &NodeId) {
        let mut dom = self.0.borrow_mut();
        let children = std::mem::take(&mut dom.nodes[id.0].children);
        for child in &children {
            dom.nodes[child.0].parent = Some(*parent);
        }
        dom.nodes[parent.0].children.extend(children);
    }
}
