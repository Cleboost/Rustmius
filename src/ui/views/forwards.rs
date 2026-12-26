//! Port forwarding rules: list with start/stop, plus an inline editor.

use crate::storage::Host;
use crate::storage::forward::{ForwardKind, ForwardRule, is_loopback};
use crate::ui::components::badge::pill_badge;
use crate::ui::components::button::{
    ButtonVariant, ROW_ACTIONS_W, button, button_enabled, row_icon_actions,
};
use crate::ui::components::card::section_card;
use crate::ui::components::empty_state::empty_state;
use crate::ui::components::input::TextField;
use crate::ui::components::segmented::segmented_control;
use crate::ui::media::icons::{IconStyle, regular};
use crate::ui::theme;
use egui::{Align, Layout, Margin, RichText, Ui, vec2};
use rust_i18n::t;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForwardStatus {
    Starting,
    Active,
    Failed(String),
}

pub struct ForwardForm {
    id: Option<Uuid>,
    label: String,
    host_id: Option<Uuid>,
    kind: ForwardKind,
    bind_host: String,
    bind_port: String,
    target_host: String,
    target_port: String,
}

impl ForwardForm {
    pub fn new() -> Self {
        Self {
            id: None,
            label: String::new(),
            host_id: None,
            kind: ForwardKind::Local,
            bind_host: "127.0.0.1".into(),
            bind_port: String::new(),
            target_host: "127.0.0.1".into(),
            target_port: String::new(),
        }
    }

    pub fn from_rule(rule: &ForwardRule) -> Self {
        let port = |p: u16| if p == 0 { String::new() } else { p.to_string() };
        Self {
            id: Some(rule.id),
            label: rule.label.clone(),
            host_id: Some(rule.host_id),
            kind: rule.kind,
            bind_host: rule.bind_host.clone(),
            bind_port: port(rule.bind_port),
            target_host: rule.target_host.clone(),
            target_port: port(rule.target_port),
        }
    }

    /// Returns the rule if every field needed by its kind is valid.
    pub fn to_rule(&self) -> Option<ForwardRule> {
        let port = |s: &str| s.trim().parse::<u16>().ok().filter(|p| *p >= 1);
        let bind_host = self.bind_host.trim();
        let (target_host, target_port) = if self.kind == ForwardKind::Dynamic {
            (String::new(), 0)
        } else {
            (
                self.target_host.trim().to_string(),
                port(&self.target_port)?,
            )
        };
        if bind_host.is_empty() || (target_host.is_empty() && self.kind != ForwardKind::Dynamic) {
            return None;
        }
        let mut rule = ForwardRule {
            id: self.id.unwrap_or_else(Uuid::new_v4),
            label: self.label.trim().to_string(),
            host_id: self.host_id?,
            kind: self.kind,
            bind_host: bind_host.to_string(),
            bind_port: port(&self.bind_port)?,
            target_host,
            target_port,
            updated_at: chrono::Utc::now(),
        };
        if rule.label.is_empty() {
            rule.label = rule.summary();
        }
        Some(rule)
    }
}

pub enum ForwardAction {
    New,
    Edit(Uuid),
    CancelEdit,
    Save(ForwardRule),
    Delete(Uuid),
    Start(Uuid),
    Stop(Uuid),
}

pub fn render_forwards_view(
    ui: &mut Ui,
    rules: &[ForwardRule],
    hosts: &[Host],
    form: Option<&mut ForwardForm>,
    status: impl Fn(Uuid) -> Option<ForwardStatus>,
) -> Option<ForwardAction> {
    let mut action = None;
    egui::Frame::NONE
        .inner_margin(Margin::symmetric(24, 20))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&*t!("nav_port_forwarding"))
                        .font(theme::semibold(18.0))
                        .color(theme::text_primary()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let size = vec2(110.0, 30.0);
                    if form.is_none()
                        && button(ui, &t!("fwd_new"), ButtonVariant::Primary, size).clicked()
                    {
                        action = Some(ForwardAction::New);
                    }
                });
            });
            ui.add_space(16.0);
            let editing = form.is_some();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if let Some(form) = form {
                        render_form(ui, form, hosts, &mut action);
                        ui.add_space(12.0);
                    }
                    if rules.is_empty() && !editing {
                        empty_state(
                            ui,
                            regular::SHARE_FAT,
                            IconStyle::Regular,
                            &t!("fwd_empty"),
                            &t!("fwd_empty_desc"),
                        );
                    }
                    for rule in rules {
                        render_rule(ui, rule, hosts, status(rule.id), &mut action);
                        ui.add_space(8.0);
                    }
                });
        });
    action
}

fn render_rule(
    ui: &mut Ui,
    rule: &ForwardRule,
    hosts: &[Host],
    status: Option<ForwardStatus>,
    action: &mut Option<ForwardAction>,
) {
    section_card(ui, None, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - ROW_ACTIONS_W).max(120.0));
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&rule.label)
                            .font(theme::semibold(13.5))
                            .color(theme::text_primary()),
                    );
                    let (text, color) = match &status {
                        None => (t!("fwd_stopped"), theme::text_muted()),
                        Some(ForwardStatus::Starting) => (t!("fwd_starting"), theme::text_muted()),
                        Some(ForwardStatus::Active) => (t!("fwd_active"), theme::accent()),
                        Some(ForwardStatus::Failed(_)) => (t!("fwd_failed"), theme::danger()),
                    };
                    pill_badge(ui, &text, theme::shade(12), color);
                });
                let host = hosts.iter().find(|h| h.id == rule.host_id);
                let host = host.map_or(t!("panel_jump_missing").to_string(), |h| h.label.clone());
                ui.label(
                    RichText::new(format!("{host} · {}", rule.summary()))
                        .font(theme::regular(12.0))
                        .color(theme::text_muted()),
                );
                if let Some(ForwardStatus::Failed(error)) = &status {
                    ui.label(RichText::new(error).size(12.0).color(theme::danger()));
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let size = vec2(0.0, 28.0);
                let (edit, delete) = row_icon_actions(ui);
                if delete {
                    *action = Some(ForwardAction::Delete(rule.id));
                }
                if edit {
                    *action = Some(ForwardAction::Edit(rule.id));
                }
                let running = matches!(
                    status,
                    Some(ForwardStatus::Starting | ForwardStatus::Active)
                );
                if running {
                    if button(ui, &t!("fwd_stop"), ButtonVariant::Secondary, size).clicked() {
                        *action = Some(ForwardAction::Stop(rule.id));
                    }
                } else if button(ui, &t!("fwd_start"), ButtonVariant::Primary, size).clicked() {
                    *action = Some(ForwardAction::Start(rule.id));
                }
            });
        });
    });
}

fn address_row(ui: &mut Ui, id: &str, label: &str, host: &mut String, port: &mut String) {
    ui.label(
        RichText::new(label)
            .font(theme::regular(12.0))
            .color(theme::text_muted()),
    );
    ui.horizontal(|ui| {
        TextField::new(&format!("{id}_host"), host)
            .hint(&t!("panel_ip_hint"))
            .width(240.0)
            .show(ui);
        TextField::new(&format!("{id}_port"), port)
            .hint(&t!("panel_port"))
            .width(80.0)
            .show(ui);
    });
    ui.add_space(8.0);
}

fn render_form(
    ui: &mut Ui,
    form: &mut ForwardForm,
    hosts: &[Host],
    action: &mut Option<ForwardAction>,
) {
    section_card(ui, None, |ui| {
        segmented_control(
            ui,
            &mut form.kind,
            &[
                (ForwardKind::Local, &*t!("fwd_kind_local")),
                (ForwardKind::Remote, &*t!("fwd_kind_remote")),
                (ForwardKind::Dynamic, &*t!("fwd_kind_dynamic")),
            ],
            90.0,
        );
        ui.add_space(4.0);
        let help = match form.kind {
            ForwardKind::Local => t!("fwd_help_local"),
            ForwardKind::Remote => t!("fwd_help_remote"),
            ForwardKind::Dynamic => t!("fwd_help_dynamic"),
        };
        ui.label(
            RichText::new(&*help)
                .font(theme::regular(12.0))
                .color(theme::text_muted()),
        );
        ui.add_space(10.0);
        TextField::new("fwd_label", &mut form.label)
            .hint(&t!("panel_label_hint"))
            .width(328.0)
            .show(ui);
        ui.add_space(8.0);
        let selected = form
            .host_id
            .and_then(|id| hosts.iter().find(|h| h.id == id))
            .map_or(t!("sftp_select_host").to_string(), |h| h.label.clone());
        egui::ComboBox::from_id_salt("fwd_host_select")
            .width(328.0)
            .selected_text(selected)
            .show_ui(ui, |ui| {
                for host in hosts {
                    ui.selectable_value(&mut form.host_id, Some(host.id), &host.label);
                }
            });
        ui.add_space(8.0);
        address_row(
            ui,
            "fwd_bind",
            &t!("fwd_listen_on"),
            &mut form.bind_host,
            &mut form.bind_port,
        );
        if !form.bind_host.trim().is_empty() && !is_loopback(form.bind_host.trim()) {
            ui.label(
                RichText::new(&*t!("fwd_exposed_warning"))
                    .size(12.0)
                    .color(theme::danger()),
            );
            ui.add_space(8.0);
        }
        if form.kind != ForwardKind::Dynamic {
            address_row(
                ui,
                "fwd_target",
                &t!("fwd_destination"),
                &mut form.target_host,
                &mut form.target_port,
            );
        }
        let rule = form.to_rule();
        ui.horizontal(|ui| {
            let size = vec2(100.0, 32.0);
            let save = &t!("panel_save");
            if button_enabled(ui, rule.is_some(), save, ButtonVariant::Primary, size).clicked() {
                *action = rule.map(ForwardAction::Save);
            }
            let cancel = &t!("host_delete_cancel");
            if button(ui, cancel, ButtonVariant::Secondary, size).clicked() {
                *action = Some(ForwardAction::CancelEdit);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_validates_fields_required_by_each_kind() {
        let mut form = ForwardForm::new();
        form.bind_port = "8080".into();
        form.target_port = "80".into();
        assert!(form.to_rule().is_none(), "no host selected");
        form.host_id = Some(Uuid::new_v4());
        let rule = form.to_rule().unwrap();
        assert_eq!(rule.label, "127.0.0.1:8080 → 127.0.0.1:80");
        assert_eq!(ForwardForm::from_rule(&rule).to_rule().unwrap().id, rule.id);

        form.target_port = "0".into();
        assert!(form.to_rule().is_none());
        form.kind = ForwardKind::Dynamic;
        assert_eq!(form.to_rule().unwrap().label, "SOCKS5 127.0.0.1:8080");
        form.bind_port = "70000".into();
        assert!(form.to_rule().is_none());
    }
}
