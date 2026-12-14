//! Editable controls for simple HTML GET forms, owned by a single document view.
use crate::{Url, document::Document, dom::NodeRef};

#[derive(Debug)]
pub enum Kind {
    Text,
    TextArea,
    Select(Vec<Choice>),
    Checkbox(bool),
    Hidden,
    Submit,
}

#[derive(Debug)]
pub struct Choice {
    pub label: String,
    pub value: String,
}

pub struct Field {
    pub name: String,
    pub label: String,
    pub value: String,
    pub kind: Kind,
    pub required: bool,
    pub readonly: bool,
}

pub struct Form {
    pub action: Url,
    pub fields: Vec<Field>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SubmitError {
    Required(usize),
    InvalidButton,
}

impl Form {
    pub fn from_document(doc: &Document) -> Vec<Self> {
        let labels: std::collections::HashMap<_, _> = doc
            .dom()
            .elements()
            .filter(|n| n.html_name() == Some("label"))
            .filter_map(|n| {
                Some((
                    n.attr("for")?,
                    n.text().collect::<String>().trim().to_owned(),
                ))
            })
            .collect();
        doc.dom()
            .elements()
            .filter(|n| n.html_name() == Some("form"))
            .filter_map(|node| Self::parse(doc, node, &labels))
            .collect()
    }

    fn parse(
        doc: &Document,
        form: NodeRef<'_>,
        labels: &std::collections::HashMap<&str, String>,
    ) -> Option<Self> {
        if !form
            .attr("method")
            .unwrap_or("get")
            .eq_ignore_ascii_case("get")
            || std::iter::successors(Some(form), |n| n.parent()).any(|n| {
                n.attr("hidden").is_some()
                    || n.attr("inert").is_some()
                    || doc.styles.get(n).display == Some(crate::css::Display::None)
            })
        {
            return None;
        }
        let action = match form.attr("action") {
            None | Some("") => doc.url().clone(),
            Some(v) => doc.resolve_url(v).ok()?,
        };
        if !action.username().is_empty() || action.password().is_some() {
            return None;
        }
        let mut fields = Vec::new();
        let mut stack: Vec<_> = form.children().rev().collect();
        while let Some(node) = stack.pop() {
            if node.attr("disabled").is_some()
                || node.attr("inert").is_some()
                || node.attr("hidden").is_some()
            {
                continue;
            }
            let button = node.html_name() == Some("button");
            if !matches!(
                node.html_name(),
                Some("button" | "input" | "textarea" | "select")
            ) {
                match node.html_name() {
                    Some("form") => return None,
                    _ => stack.extend(node.children().rev()),
                }
                continue;
            }
            if node.attr("form").is_some()
                || node.attr("formmethod").is_some()
                || node.attr("formaction").is_some()
            {
                return None;
            }
            let ty = node
                .attr("type")
                .unwrap_or(if button { "submit" } else { "text" })
                .to_ascii_lowercase();
            let mut initial = None;
            let kind = match node.html_name() {
                Some("textarea") => {
                    initial = Some(node.text().collect());
                    Kind::TextArea
                }
                Some("select") => {
                    if node.attr("multiple").is_some() {
                        return None;
                    }
                    let mut choices = Vec::new();
                    for opt in node.subtree().filter(|n| n.html_name() == Some("option")) {
                        if opt.attr("disabled").is_some()
                            || opt.parent().is_some_and(|p| p.attr("disabled").is_some())
                        {
                            continue;
                        }
                        let text = opt
                            .text()
                            .collect::<String>()
                            .split_ascii_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        let value = opt.attr("value").unwrap_or(&text).to_owned();
                        if initial.is_none() || opt.attr("selected").is_some() {
                            initial = Some(value.clone());
                        }
                        choices.push(Choice {
                            value,
                            label: opt.attr("label").unwrap_or(&text).to_owned(),
                        });
                    }
                    if choices.is_empty() {
                        return None;
                    }
                    Kind::Select(choices)
                }
                _ => match ty.as_str() {
                    "submit" => Kind::Submit,
                    "button" | "reset" => continue,
                    "text" | "search" | "" if !button => Kind::Text,
                    "checkbox" if !button => Kind::Checkbox(node.attr("checked").is_some()),
                    "hidden" if !button => Kind::Hidden,
                    _ => return None,
                },
            };
            let name = node.attr("name").unwrap_or_default().to_owned();
            let value = node
                .attr("value")
                .unwrap_or(if matches!(kind, Kind::Checkbox(_)) {
                    "on"
                } else {
                    ""
                })
                .to_owned();
            let value = initial.unwrap_or(value);
            let label = if button {
                node.text().collect::<String>().trim().to_owned()
            } else if matches!(kind, Kind::Submit) {
                value.clone()
            } else {
                node.attr("aria-label")
                    .or_else(|| labels.get(node.attr("id")?).map(String::as_str))
                    .or_else(|| node.attr("placeholder"))
                    .unwrap_or(&name)
                    .to_owned()
            };
            fields.push(Field {
                name,
                value,
                label,
                kind,
                required: node.attr("required").is_some(),
                readonly: node.attr("readonly").is_some(),
            });
        }
        fields
            .iter()
            .any(|f| !matches!(f.kind, Kind::Hidden))
            .then_some(Self { action, fields })
    }

    /// Build a navigation target without doing I/O. None selects the default button.
    pub fn submit(&self, button: Option<usize>) -> Result<Url, SubmitError> {
        let button = button.or_else(|| {
            self.fields
                .iter()
                .position(|f| matches!(f.kind, Kind::Submit))
        });
        if let Some(i) = button
            && !matches!(self.fields.get(i).map(|f| &f.kind), Some(Kind::Submit))
        {
            return Err(SubmitError::InvalidButton);
        }
        let mut url = self.action.clone();
        url.set_query(None);
        for (i, f) in self.fields.iter().enumerate() {
            if f.required
                && match f.kind {
                    Kind::Checkbox(v) => !v,
                    Kind::Select(_) => f.value.is_empty(),
                    Kind::Text | Kind::TextArea => !f.readonly && f.value.is_empty(),
                    _ => false,
                }
            {
                return Err(SubmitError::Required(i));
            }
            if f.name.is_empty()
                || matches!(f.kind, Kind::Checkbox(false))
                || matches!(f.kind, Kind::Submit) && Some(i) != button
            {
                continue;
            }
            if matches!(f.kind, Kind::TextArea) {
                let normalized = f
                    .value
                    .replace("\r\n", "\n")
                    .replace('\r', "\n")
                    .replace('\n', "\r\n");
                url.query_pairs_mut().append_pair(&f.name, &normalized);
            } else {
                url.query_pairs_mut().append_pair(&f.name, &f.value);
            }
        }
        Ok(url)
    }
}
