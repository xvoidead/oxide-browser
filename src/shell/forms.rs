use egui::{Key, ScrollArea, TextEdit, Ui};
use oxide_browser::{
    Url,
    document::Document,
    forms::{Form, Kind, SubmitError},
};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Default)]
pub struct Panel {
    id: u64,
    forms: Vec<Form>,
    invalid: Option<(usize, usize)>,
}

#[derive(Default)]
pub struct ResultState {
    pub target: Option<Url>,
    pub active: bool,
}

impl Panel {
    pub fn new(doc: &Document) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            forms: Form::from_document(doc),
            invalid: None,
        }
    }

    pub fn show(&mut self, ui: &mut Ui) -> ResultState {
        let mut result = ResultState::default();
        if self.forms.is_empty() {
            return result;
        }
        let max = ui.available_height() * 0.4;
        ScrollArea::vertical()
            .id_salt(("forms", self.id))
            .max_height(max)
            .show(ui, |ui| {
                for (index, form) in self.forms.iter_mut().enumerate() {
                    ui.push_id((self.id, index), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!(
                                "GET · {}",
                                form.action.origin().ascii_serialization()
                            ));
                            let mut submit = None;
                            let mut has_button = false;
                            for (i, f) in form.fields.iter_mut().enumerate() {
                                let response = match &mut f.kind {
                                    Kind::Hidden => continue,
                                    Kind::Text => {
                                        let label = ui.label(&f.label);
                                        let r = ui
                                            .add(
                                                TextEdit::singleline(&mut f.value)
                                                    .id(egui::Id::new(("field", self.id, index, i)))
                                                    .desired_width(200.)
                                                    .interactive(!f.readonly),
                                            )
                                            .labelled_by(label.id);
                                        if r.lost_focus() && ui.input(|k| k.key_pressed(Key::Enter))
                                        {
                                            submit = Some(None);
                                        }
                                        r
                                    }
                                    Kind::TextArea => {
                                        let label = ui.label(&f.label);
                                        ui.add(
                                            TextEdit::multiline(&mut f.value)
                                                .desired_width(220.)
                                                .desired_rows(3)
                                                .interactive(!f.readonly),
                                        )
                                        .labelled_by(label.id)
                                    }
                                    Kind::Select(choices) => {
                                        let selected = choices
                                            .iter()
                                            .find(|c| c.value == f.value)
                                            .map_or("", |c| c.label.as_str());
                                        let label = ui.label(&f.label);
                                        let mut combo = egui::ComboBox::from_id_salt(("select", i))
                                            .selected_text(selected)
                                            .show_ui(ui, |ui| {
                                                let mut changed = false;
                                                for choice in choices {
                                                    if ui
                                                        .selectable_label(
                                                            f.value == choice.value,
                                                            &choice.label,
                                                        )
                                                        .clicked()
                                                    {
                                                        f.value.clone_from(&choice.value);
                                                        changed = true;
                                                    }
                                                }
                                                changed
                                            });
                                        if combo.inner == Some(true) {
                                            combo.response.mark_changed();
                                        }
                                        combo.response.labelled_by(label.id)
                                    }
                                    Kind::Checkbox(v) => ui.checkbox(v, &f.label),
                                    Kind::Submit => {
                                        has_button = true;
                                        let r = ui.button(if f.label.is_empty() {
                                            "Отправить"
                                        } else {
                                            &f.label
                                        });
                                        if r.clicked() {
                                            submit = Some(Some(i));
                                        }
                                        r
                                    }
                                };
                                result.active |= response.has_focus() || response.clicked();
                                if self.invalid == Some((index, i)) {
                                    if response.changed() {
                                        self.invalid = None;
                                    } else {
                                        ui.colored_label(
                                            egui::Color32::LIGHT_RED,
                                            "Обязательное поле",
                                        );
                                    }
                                }
                            }
                            if !has_button && ui.button("Отправить").clicked() {
                                submit = Some(None);
                            }
                            if let Some(button) = submit {
                                result.active = true;
                                self.invalid = None;
                                match form.submit(button) {
                                    Ok(url) => result.target = Some(url),
                                    Err(SubmitError::Required(i)) => {
                                        self.invalid = Some((index, i))
                                    }
                                    Err(SubmitError::InvalidButton) => {}
                                }
                            }
                        });
                    });
                }
            });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, Id, Modifiers, RawInput};
    #[test]
    fn edit_then_enter() {
        let doc = Document::parse(
            Url::parse("https://example.org/").unwrap(),
            "<form><input name=q required><button>Search</button></form>",
        )
        .unwrap();
        let mut panel = Panel::new(&doc);
        let ctx = Context::default();
        let id = Id::new(("field", panel.id, 0usize, 0usize));
        let mut frame = |events| {
            let mut target = None;
            let _ = ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    if let Some(url) = panel.show(ui).target {
                        target = Some(url);
                    }
                },
            );
            target
        };
        frame(vec![]);
        ctx.memory_mut(|m| m.request_focus(id));
        frame(vec![Event::Text("поиск".into())]);
        let url = frame(vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }])
        .unwrap();
        assert_eq!(url.query_pairs().next().unwrap().1, "поиск");
    }
}
