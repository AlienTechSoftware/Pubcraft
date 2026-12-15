//! Publication macros dialog: create, edit, save, delete, and explicitly run command sequences.

use std::collections::BTreeMap;

use egui::{Color32, RichText, ScrollArea, Ui, vec2};
use pubcraft_core::model::{MacroStep, PublicationMacro};
use pubcraft_engine::COMMANDS;
use pubcraft_engine::macros::{MacroRunReport, delete_macro, is_allowed_step_command, run_macro_with_rollback, save_macro};
use serde_json::Value;

use super::{Act, Dialog, done, field, form, row};
use crate::app::App;
use crate::lang::{tr, trf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MacroStepDraft {
    pub command: String,
    pub args_json: String,
}

#[derive(Default)]
pub struct MacrosState {
    pub selected: Option<usize>,
    pub name: String,
    pub description: String,
    pub steps: Vec<MacroStepDraft>,
    pub step_command: String,
    pub step_args_json: String,
    pub rollback_on_failure: bool,
    pub report: Option<MacroRunReport>,
    pub error: Option<String>,
    pub status: Option<String>,
}

impl MacrosState {
    pub fn from_doc(macros: &[PublicationMacro]) -> Self {
        let mut state = Self::default();
        if let Some(first) = macros.first() {
            state.load(0, first);
        }
        state
    }

    fn load(&mut self, index: usize, m: &PublicationMacro) {
        self.selected = Some(index);
        self.name = m.name.clone();
        self.description = m.description.clone();
        self.steps = m
            .steps
            .iter()
            .map(|s| MacroStepDraft {
                command: s.command.clone(),
                args_json: if s.args.is_empty() { "{}".to_owned() } else { serde_json::to_string(&s.args).unwrap_or_else(|_| "{}".to_owned()) },
            })
            .collect();
        self.error = None;
        self.status = None;
        self.report = None;
    }

    fn clear_draft(&mut self) {
        self.selected = None;
        self.name.clear();
        self.description.clear();
        self.steps.clear();
        self.error = None;
        self.status = None;
        self.report = None;
    }

    fn to_steps(&self) -> Result<Vec<MacroStep>, String> {
        let mut out = Vec::with_capacity(self.steps.len());
        for (i, s) in self.steps.iter().enumerate() {
            let cmd = s.command.trim();
            if cmd.is_empty() {
                return Err(trf("Step {n} needs a command.", &[("n", &(i + 1))]));
            }
            let args = parse_args_json(&s.args_json).map_err(|e| trf("Step {n}: {error}", &[("n", &(i + 1)), ("error", &e)]))?;
            out.push(MacroStep { command: cmd.to_owned(), args });
        }
        Ok(out)
    }

    fn matches_saved(&self, m: &PublicationMacro) -> bool {
        if self.name.trim() != m.name || self.description.trim() != m.description {
            return false;
        }
        self.to_steps().is_ok_and(|steps| steps == m.steps)
    }
}

fn parse_args_json(raw: &str) -> Result<BTreeMap<String, Value>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(BTreeMap::new());
    }
    let val: Value = serde_json::from_str(trimmed).map_err(|e| e.to_string())?;
    match val {
        Value::Object(map) => Ok(map.into_iter().collect()),
        _ => Err(tr("Step arguments must be a JSON object.").to_owned()),
    }
}

impl App {
    pub fn open_macros(&mut self) {
        self.dialogs.push(Dialog::Macros(Box::new(MacrosState::from_doc(&self.s.doc.macros))));
    }

    pub(super) fn macros_dialog(&mut self, ui: &mut Ui, st: &mut MacrosState) -> Act {
        ui.set_min_width(680.0);
        ui.horizontal_top(|ui| {
            // Left panel: saved macros list.
            ui.vertical(|ui| {
                ui.set_width(185.0);
                ui.strong(tr("Saved Macros"));
                ui.add_space(4.0);
                if ui.button(tr("New Macro")).clicked() {
                    st.clear_draft();
                }
                ui.add_space(4.0);
                let mut picked = None;
                ScrollArea::vertical().id_salt("macros_list").max_height(260.0).show(ui, |ui| {
                    if self.s.doc.macros.is_empty() {
                        ui.label(tr("No macros saved yet."));
                    } else {
                        for (i, m) in self.s.doc.macros.iter().enumerate() {
                            if ui.selectable_label(st.selected == Some(i), &m.name).clicked() {
                                picked = Some(i);
                            }
                        }
                    }
                });
                if let Some(i) = picked
                    && let Some(m) = self.s.doc.macros.get(i).cloned()
                {
                    st.load(i, &m);
                }
            });

            ui.separator();

            // Right panel: editor, step builder, run/undo controls, and report.
            ui.vertical(|ui| {
                ui.set_min_width(470.0);
                form(ui, "macro_meta", |ui| {
                    row(ui, "Name", |ui| field(ui, &mut st.name, "Macro name", 280.0));
                    row(ui, "Description", |ui| {
                        ui.add(egui::TextEdit::singleline(&mut st.description).desired_width(280.0));
                    });
                });
                ui.add_space(6.0);
                ui.strong(tr("Steps"));
                ui.add_space(2.0);
                let mut move_up = None;
                let mut move_down = None;
                let mut remove_idx = None;
                let len = st.steps.len();
                ScrollArea::vertical().id_salt("macro_steps").max_height(150.0).show(ui, |ui| {
                    if st.steps.is_empty() {
                        ui.label(tr("No steps yet. Add a command below."));
                    }
                    for (i, step) in st.steps.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(format!("{}.", i + 1));
                            ui.add(egui::TextEdit::singleline(&mut step.command).desired_width(140.0));
                            ui.add(egui::TextEdit::singleline(&mut step.args_json).hint_text("{}").desired_width(175.0));
                            if ui.add_enabled(i > 0, egui::Button::new(tr("Up"))).clicked() {
                                move_up = Some(i);
                            }
                            if ui.add_enabled(i + 1 < len, egui::Button::new(tr("Down"))).clicked() {
                                move_down = Some(i);
                            }
                            if ui.button(tr("Remove")).clicked() {
                                remove_idx = Some(i);
                            }
                        });
                    }
                });
                if let Some(i) = move_up {
                    st.steps.swap(i - 1, i);
                }
                if let Some(i) = move_down {
                    st.steps.swap(i, i + 1);
                }
                if let Some(i) = remove_idx {
                    st.steps.remove(i);
                }

                ui.add_space(6.0);
                ui.strong(tr("Add Step"));
                ui.horizontal(|ui| {
                    ui.label(tr("Command"));
                    let selected_label = if st.step_command.is_empty() { tr("Choose a command...") } else { st.step_command.as_str() };
                    egui::ComboBox::from_id_salt("macro_add_cmd").selected_text(selected_label).width(175.0).show_ui(ui, |ui| {
                        for c in COMMANDS.iter().filter(|c| is_allowed_step_command(c.id).is_ok()) {
                            ui.selectable_value(&mut st.step_command, c.id.to_owned(), c.id);
                        }
                    });
                    ui.label(tr("Arguments (JSON)"));
                    ui.add(egui::TextEdit::singleline(&mut st.step_args_json).hint_text("{}").desired_width(135.0));
                    if ui.add_enabled(!st.step_command.trim().is_empty(), egui::Button::new(tr("Add"))).clicked() {
                        let args_json = if st.step_args_json.trim().is_empty() { "{}".to_owned() } else { st.step_args_json.trim().to_owned() };
                        match parse_args_json(&args_json) {
                            Ok(_) => {
                                st.steps.push(MacroStepDraft { command: st.step_command.trim().to_owned(), args_json });
                                st.step_args_json.clear();
                                st.error = None;
                            }
                            Err(e) => st.error = Some(e),
                        }
                    }
                });

                ui.add_space(6.0);
                ui.checkbox(&mut st.rollback_on_failure, tr("Rollback if a step fails"));
                ui.add_space(4.0);

                ui.horizontal(|ui| {
                    let can_save = !st.name.trim().is_empty();
                    if ui.add_enabled(can_save, egui::Button::new(RichText::new(tr("Save")).strong()).min_size(vec2(72.0, 24.0))).clicked() {
                        self.save_macro_from_state(st);
                    }
                    let can_run = !st.name.trim().is_empty() && !st.steps.is_empty();
                    if ui.add_enabled(can_run, egui::Button::new(tr("Run")).min_size(vec2(72.0, 24.0))).clicked() {
                        self.run_macro_from_state(st);
                    }
                    let can_delete = st.selected.and_then(|i| self.s.doc.macros.get(i)).is_some();
                    if ui.add_enabled(can_delete, egui::Button::new(tr("Delete")).min_size(vec2(72.0, 24.0))).clicked()
                        && let Some(name) = st.selected.and_then(|i| self.s.doc.macros.get(i)).map(|m| m.name.clone())
                    {
                        match delete_macro(&mut self.s, &name) {
                            Ok(()) => {
                                st.clear_draft();
                                st.status = Some(tr("Macro deleted.").to_owned());
                            }
                            Err(e) => st.error = Some(e),
                        }
                    }
                    let can_undo = self.s.undo_label().is_some();
                    if ui.add_enabled(can_undo, egui::Button::new(tr("Undo")).min_size(vec2(72.0, 24.0))).clicked() && self.s.undo() {
                        st.status = Some(tr("Undid the last change.").to_owned());
                        st.error = None;
                    }
                });

                if let Some(err) = &st.error {
                    ui.add_space(4.0);
                    ui.colored_label(Color32::from_rgb(190, 40, 40), err);
                }
                if let Some(status) = &st.status {
                    ui.add_space(4.0);
                    ui.label(status);
                }

                if let Some(report) = &st.report {
                    ui.add_space(6.0);
                    ui.separator();
                    let summary = if report.succeeded {
                        trf(
                            "Succeeded: {done} of {total} steps completed. Undo steps pushed: {undo}.",
                            &[("done", &report.completed_steps), ("total", &report.total_steps), ("undo", &report.undo_steps_pushed)],
                        )
                    } else if let Some(fail) = &report.failed {
                        let head = trf(
                            "Failed at step {step} ({command}): {error}",
                            &[("step", &(fail.step_index + 1)), ("command", &fail.command), ("error", &fail.error)],
                        );
                        let tail = if report.rolled_back {
                            trf(
                                "Completed {done} of {total} steps before stopping. Rolled back partial changes (0 undo steps pushed).",
                                &[("done", &report.completed_steps), ("total", &report.total_steps)],
                            )
                        } else {
                            trf(
                                "Completed {done} of {total} steps before stopping. Undo steps pushed: {undo}.",
                                &[("done", &report.completed_steps), ("total", &report.total_steps), ("undo", &report.undo_steps_pushed)],
                            )
                        };
                        format!("{head}\n{tail}")
                    } else {
                        String::new()
                    };
                    if !summary.is_empty() {
                        let color = if report.succeeded { ui.visuals().text_color() } else { Color32::from_rgb(190, 40, 40) };
                        ui.colored_label(color, summary);
                    }
                    ScrollArea::vertical().id_salt("macro_report_steps").max_height(90.0).show(ui, |ui| {
                        for step in &report.steps {
                            let line = if step.ok {
                                trf("Step {n}: {command} - OK", &[("n", &(step.index + 1)), ("command", &step.command)])
                            } else {
                                let err = step.error.as_deref().unwrap_or("");
                                trf("Step {n}: {command} - Failed: {error}", &[("n", &(step.index + 1)), ("command", &step.command), ("error", &err)])
                            };
                            ui.label(line);
                        }
                    });
                }
            });
        });

        if done(ui, "Close") { Act::Close } else { Act::Keep }
    }

    fn save_macro_from_state(&mut self, st: &mut MacrosState) -> bool {
        let steps = match st.to_steps() {
            Ok(s) => s,
            Err(e) => {
                st.error = Some(e);
                return false;
            }
        };
        match save_macro(&mut self.s, &st.name, &st.description, steps) {
            Ok(saved) => {
                st.selected = self.s.doc.macros.iter().position(|m| m.name == saved.name);
                st.name = saved.name;
                st.description = saved.description;
                st.error = None;
                st.status = Some(tr("Macro saved.").to_owned());
                true
            }
            Err(e) => {
                st.error = Some(e);
                false
            }
        }
    }

    fn run_macro_from_state(&mut self, st: &mut MacrosState) {
        let needs_save = match st.selected.and_then(|i| self.s.doc.macros.get(i)) {
            Some(saved) => !st.matches_saved(saved),
            None => true,
        };
        if needs_save && !self.save_macro_from_state(st) {
            return;
        }
        let name = st.name.trim().to_owned();
        match run_macro_with_rollback(&mut self.s, &name, st.rollback_on_failure) {
            Ok(report) => {
                st.error = None;
                st.status = None;
                st.report = Some(report);
            }
            Err(e) => {
                st.error = Some(e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Startup;

    fn test_app() -> App {
        let ctx = egui::Context::default();
        crate::theme::add_symbols(&ctx);
        App::new(&ctx, Startup { screenshot: Some("unused.png".into()), scene: Some("template=blankletter".into()), ..Default::default() })
    }

    #[test]
    fn macros_dialog_saves_runs_reports_failure_and_undoes() {
        let mut app = test_app();
        let mut st = MacrosState {
            name: "partial".to_owned(),
            description: "Adds a page then fails".to_owned(),
            steps: vec![
                MacroStepDraft { command: "page.add".to_owned(), args_json: r#"{"name":"Extra"}"#.to_owned() },
                MacroStepDraft { command: "object.set".to_owned(), args_json: r#"{"id":999999,"x":50}"#.to_owned() },
            ],
            ..Default::default()
        };
        assert!(app.save_macro_from_state(&mut st));
        assert_eq!(app.s.doc.macros.len(), 1);
        assert_eq!(st.selected, Some(0));

        app.run_macro_from_state(&mut st);
        let report = st.report.as_ref().expect("report populated");
        assert!(!report.succeeded);
        assert_eq!(report.completed_steps, 1);
        assert_eq!(report.undo_steps_pushed, 1);
        assert_eq!(report.failed.as_ref().map(|f| f.step_index), Some(1));
        assert_eq!(app.s.doc.pages.len(), 2);

        assert!(app.s.undo());
        assert_eq!(app.s.doc.pages.len(), 1);
    }

    #[test]
    fn macros_dialog_renders_cleanly_in_all_states() {
        let mut app = test_app();
        let mut st = MacrosState::from_doc(&app.s.doc.macros);
        let ctx = app.ctx.clone();
        crate::lang::set("pseudo");
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = app.macros_dialog(ui, &mut st);
        });
        out.textures_delta.clear();

        st.name = "demo".to_owned();
        st.steps.push(MacroStepDraft { command: "page.add".to_owned(), args_json: r#"{"name":"Two"}"#.to_owned() });
        app.run_macro_from_state(&mut st);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = app.macros_dialog(ui, &mut st);
        });
        out.textures_delta.clear();
        crate::lang::set("en");

        let missing: Vec<_> = crate::lang::missing().into_iter().filter(|(_, k)| k.contains("Macro") || k.contains("Step")).collect();
        assert!(missing.is_empty(), "missing macro i18n keys: {missing:?}");
    }
}
