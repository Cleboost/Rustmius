//! Snippets: saved commands that can be inserted into, or run in, an open session.

use crate::storage::snippet::Snippet;
use crate::ui::components::button::{
    ButtonVariant, ROW_ACTIONS_W, button, button_enabled, row_icon_actions,
};
use crate::ui::components::card::section_card;
use crate::ui::components::empty_state::empty_state;
use crate::ui::components::input::TextField;
use crate::ui::media::icons::{IconStyle, regular};
use crate::ui::theme;
use egui::{Align, Layout, Margin, RichText, Ui, vec2};
use rust_i18n::t;
use uuid::Uuid;

#[derive(Default)]
pub struct SnippetsState {
    pub search: String,
    pub form: Option<SnippetForm>,
    pub target: Option<Uuid>,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct SnippetForm {
    id: Option<Uuid>,
    label: String,
    command: String,
}

impl SnippetForm {
    fn from_snippet(snippet: &Snippet) -> Self {
        Self {
            id: Some(snippet.id),
            label: snippet.label.clone(),
            command: snippet.command.clone(),
        }
    }

    fn to_snippet(&self) -> Option<Snippet> {
        let command = self.command.trim_end();
        let first_line = command.trim_start().lines().next()?;
        let label = match self.label.trim() {
            "" => first_line,
            label => label,
        };
        Some(Snippet {
            id: self.id.unwrap_or_else(Uuid::new_v4),
            label: label.to_string(),
            command: command.to_string(),
            updated_at: chrono::Utc::now(),
        })
    }
}

pub enum SnippetAction {
    Save(Snippet),
    Delete(Uuid),
    Send { snippet: Uuid, tab: Uuid, run: bool },
}

/// `sessions` are the open terminals that accept input, as `(tab id, title)`.
pub fn render_snippets_view(
    ui: &mut Ui,
    state: &mut SnippetsState,
    snippets: &[Snippet],
    sessions: &[(Uuid, String)],
) -> Option<SnippetAction> {
    let mut action = None;
    if !sessions.iter().any(|s| Some(s.0) == state.target) {
        state.target = sessions.last().map(|s| s.0);
    }
    egui::Frame::NONE
        .inner_margin(Margin::symmetric(24, 20))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&*t!("nav_snippets"))
                        .font(theme::semibold(18.0))
                        .color(theme::text_primary()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let size = vec2(110.0, 30.0);
                    if state.form.is_none()
                        && button(ui, &t!("snip_new"), ButtonVariant::Primary, size).clicked()
                    {
                        state.form = Some(SnippetForm::default());
                    }
                });
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                TextField::new("snip_search", &mut state.search)
                    .hint(&t!("snip_search"))
                    .leading_icon(regular::SEARCH)
                    .width(260.0)
                    .show(ui);
                ui.spacing_mut().interact_size.y = 34.0;
                let selected = sessions
                    .iter()
                    .find(|s| Some(s.0) == state.target)
                    .map_or(t!("snip_no_session").to_string(), |s| s.1.clone());
                egui::ComboBox::from_id_salt("snip_target")
                    .width(220.0)
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        for (id, title) in sessions {
                            ui.selectable_value(&mut state.target, Some(*id), title);
                        }
                    });
            });
            if let Some(error) = &state.error {
                ui.add_space(6.0);
                ui.label(RichText::new(error).size(12.0).color(theme::danger()));
            }
            ui.add_space(12.0);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if state.form.is_some() {
                        render_form(ui, &mut state.form, &mut action);
                        ui.add_space(12.0);
                    } else if snippets.is_empty() {
                        empty_state(
                            ui,
                            regular::BRACKETS_CURLY,
                            IconStyle::Regular,
                            &t!("snip_empty"),
                            &t!("snip_empty_desc"),
                        );
                    }
                    for snippet in snippets.iter().filter(|s| s.matches(&state.search)) {
                        render_snippet(ui, snippet, state.target, &mut state.form, &mut action);
                        ui.add_space(8.0);
                    }
                });
        });
    action
}

fn render_snippet(
    ui: &mut Ui,
    snippet: &Snippet,
    target: Option<Uuid>,
    form: &mut Option<SnippetForm>,
    action: &mut Option<SnippetAction>,
) {
    section_card(ui, None, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - ROW_ACTIONS_W).max(120.0));
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(
                    RichText::new(&snippet.label)
                        .font(theme::semibold(13.5))
                        .color(theme::text_primary()),
                );
                ui.label(
                    RichText::new(&snippet.command)
                        .monospace()
                        .size(12.0)
                        .color(theme::text_muted()),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (edit, delete) = row_icon_actions(ui);
                if delete {
                    *action = Some(SnippetAction::Delete(snippet.id));
                }
                if edit {
                    *form = Some(SnippetForm::from_snippet(snippet));
                }
                for (label, variant, run) in [
                    (t!("snip_run"), ButtonVariant::Primary, true),
                    (t!("snip_insert"), ButtonVariant::Secondary, false),
                ] {
                    if button_enabled(ui, target.is_some(), &label, variant, vec2(0.0, 28.0))
                        .clicked()
                        && let Some(tab) = target
                    {
                        *action = Some(SnippetAction::Send {
                            snippet: snippet.id,
                            tab,
                            run,
                        });
                    }
                }
            });
        });
    });
}

fn render_form(
    ui: &mut Ui,
    form_slot: &mut Option<SnippetForm>,
    action: &mut Option<SnippetAction>,
) {
    let Some(form) = form_slot else {
        return;
    };
    let mut close = false;
    section_card(ui, None, |ui| {
        TextField::new("snip_label", &mut form.label)
            .hint(&t!("panel_label_hint"))
            .show(ui);
        ui.add_space(8.0);
        ui.add(
            egui::TextEdit::multiline(&mut form.command)
                .code_editor()
                .hint_text(&*t!("snip_command_hint"))
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        ui.add_space(8.0);
        let snippet = form.to_snippet();
        ui.horizontal(|ui| {
            let size = vec2(100.0, 32.0);
            let save = &t!("panel_save");
            if button_enabled(ui, snippet.is_some(), save, ButtonVariant::Primary, size).clicked() {
                *action = snippet.map(SnippetAction::Save);
                close = true;
            }
            let cancel = &t!("host_delete_cancel");
            close |= button(ui, cancel, ButtonVariant::Secondary, size).clicked();
        });
    });
    if close {
        *form_slot = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_needs_a_command_and_defaults_the_label() {
        let mut form = SnippetForm {
            command: " \n".into(),
            ..Default::default()
        };
        assert!(form.to_snippet().is_none());
        form.command = "df -h\nuptime\n\n".into();
        let snippet = form.to_snippet().unwrap();
        assert_eq!(snippet.label, "df -h");
        assert_eq!(snippet.command, "df -h\nuptime");
        assert!(snippet.matches("UPTIME") && snippet.matches("") && !snippet.matches("reboot"));
    }
}
