//! Right-hand side drawer for creating/editing an SSH host.

use crate::i18n::Language;
use crate::storage::{AuthMethod, Host, HostSource, JumpHost, OsKind, Vault};
use crate::ui::components::badge::paint_icon_tile;
use crate::ui::components::button::{ButtonVariant, button_enabled};
use crate::ui::components::card::section_card;
use crate::ui::components::input::TextField;
use crate::ui::components::side_panel::render_side_panel;
use crate::ui::media::icons::{IconStyle, fill, regular};
use crate::ui::theme;
use chrono::Utc;
use egui::{RichText, Sense, Ui, vec2};
use rust_i18n::t;
use uuid::Uuid;

pub struct HostModalState {
    pub editing_id: Option<Uuid>,
    pub label: String,
    pub hostname: String,
    pub port: String,
    pub username: String,
    pub auth_mode: usize, // 0 = Auto/Agent, 1 = Password, 2 = PrivateKey
    pub password: String,
    pub show_password: bool,
    pub key_path: String,
    pub keychain_key_id: Option<Uuid>,
    pub source: HostSource,
    pub ssh_config_alias: Option<String>,
    pub os: OsKind,
    pub jump: Option<JumpHost>,
    pub group: String,
}

impl HostModalState {
    pub fn new_empty() -> Self {
        Self {
            editing_id: None,
            label: String::new(),
            hostname: String::new(),
            port: "22".to_string(),
            username: std::env::var("USER").unwrap_or_else(|_| "root".to_string()),
            auth_mode: 0,
            password: String::new(),
            show_password: false,
            key_path: "~/.ssh/id_ed25519".to_string(),
            keychain_key_id: None,
            source: HostSource::Manual,
            ssh_config_alias: None,
            os: OsKind::Unknown,
            jump: None,
            group: String::new(),
        }
    }

    pub fn from_host(host: &Host, vault: &Vault) -> Self {
        let (auth_mode, key_path, keychain_key_id) = match &host.auth {
            AuthMethod::Agent => (0, "~/.ssh/id_ed25519".to_string(), None),
            AuthMethod::Password => (1, "~/.ssh/id_ed25519".to_string(), None),
            AuthMethod::PrivateKey { path } => (2, path.clone(), None),
            AuthMethod::Keychain { key_id } => (2, "~/.ssh/id_ed25519".to_string(), Some(*key_id)),
        };
        Self {
            editing_id: Some(host.id),
            label: host.label.clone(),
            hostname: host.hostname.clone(),
            port: host.port.to_string(),
            username: host.username.clone(),
            auth_mode,
            password: host.password.clone().unwrap_or_default(),
            show_password: false,
            key_path,
            keychain_key_id,
            source: host.source.clone(),
            ssh_config_alias: host.ssh_config_alias.clone(),
            os: host.os,
            jump: host.jump.clone(),
            group: vault.group_name(host.group_id).unwrap_or_default().into(),
        }
    }

    pub fn parsed_port(&self) -> Option<u16> {
        self.port.trim().parse::<u16>().ok().filter(|&p| p >= 1)
    }

    /// Creates the group in `vault` if it has a new name.
    pub fn to_host(&self, vault: &mut Vault) -> Host {
        let auth = match self.auth_mode {
            1 => AuthMethod::Password,
            2 => {
                if let Some(key_id) = self.keychain_key_id {
                    AuthMethod::Keychain { key_id }
                } else {
                    AuthMethod::PrivateKey {
                        path: self.key_path.trim().to_string(),
                    }
                }
            }
            _ => AuthMethod::Agent,
        };
        Host {
            id: self.editing_id.unwrap_or_else(Uuid::new_v4),
            label: if self.label.trim().is_empty() {
                self.hostname.trim().to_string()
            } else {
                self.label.trim().to_string()
            },
            hostname: self.hostname.trim().to_string(),
            port: self.parsed_port().unwrap_or(22),
            username: self.username.trim().to_string(),
            auth,
            password: if self.password.is_empty() {
                None
            } else {
                Some(self.password.clone())
            },
            group_id: vault.group_named(&self.group),
            source: self.source.clone(),
            ssh_config_alias: self.ssh_config_alias.clone(),
            os: self.os,
            jump: self.jump.clone(),
            updated_at: Utc::now(),
        }
    }
}

pub enum HostModalAction {
    None,
    Save(Host),
    SaveAndConnect(Host),
    Cancel,
}

pub fn render_host_panel(
    ui: &mut Ui,
    state: &mut HostModalState,
    vault: &mut Vault,
    _lang: Language,
) -> HostModalAction {
    let mut action = HostModalAction::None;
    let keychain_keys = &vault.keys;
    let hosts = &vault.hosts;
    let mut submitted: Option<bool> = None;
    let title = if state.editing_id.is_some() {
        t!("panel_edit_host")
    } else {
        t!("panel_new_host")
    };
    let subtitle = t!("panel_vault");

    let closed = render_side_panel(ui, &title, Some(&subtitle), |ui| {
        let footer_h = 46.0;
        let scroll_h = (ui.available_height() - footer_h).max(80.0);

        egui::ScrollArea::vertical()
            .max_height(scroll_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Card 1: Address
                section_card(ui, Some(&*t!("panel_address")), |ui| {
                    ui.horizontal(|ui| {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
                        paint_icon_tile(
                            ui.painter(),
                            icon_rect,
                            theme::HOST_BADGE_BG,
                            fill::HARD_DRIVES,
                            IconStyle::Fill,
                            18.0,
                            theme::RADIUS_MD,
                        );
                        ui.add_space(6.0);
                        TextField::new("panel_hostname", &mut state.hostname)
                            .hint(&t!("panel_ip_hint"))
                            .show(ui);
                    });
                });

                ui.add_space(10.0);

                // Card 2: General (label and group)
                section_card(ui, Some(&*t!("panel_general")), |ui| {
                    TextField::new("panel_label", &mut state.label)
                        .hint(&t!("panel_label_hint"))
                        .show(ui);
                    ui.add_space(8.0);
                    TextField::new("panel_group", &mut state.group)
                        .hint(&t!("panel_group_hint"))
                        .leading_icon(regular::FOLDER)
                        .show(ui);
                    let typed = state.group.trim().to_lowercase();
                    let mut names = vault.group_names();
                    names.retain(|n| n.to_lowercase() != typed);
                    if !names.is_empty() {
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            for name in names {
                                if ui.small_button(&name).clicked() {
                                    state.group = name;
                                }
                            }
                        });
                    }
                });

                ui.add_space(10.0);

                section_card(ui, Some(&*t!("panel_jump")), |ui| {
                    let selected = match &state.jump {
                        None => t!("panel_jump_none").to_string(),
                        Some(JumpHost::Spec { spec }) => spec.clone(),
                        Some(JumpHost::Saved { host_id }) => hosts
                            .iter()
                            .find(|h| h.id == *host_id)
                            .map(|h| h.label.clone())
                            .unwrap_or_else(|| t!("panel_jump_missing").to_string()),
                    };
                    egui::ComboBox::from_id_salt("host_jump_select")
                        .width(ui.available_width())
                        .selected_text(selected)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut state.jump, None, &*t!("panel_jump_none"));
                            for host in hosts.iter().filter(|h| Some(h.id) != state.editing_id) {
                                ui.selectable_value(
                                    &mut state.jump,
                                    Some(JumpHost::Saved { host_id: host.id }),
                                    &host.label,
                                );
                            }
                        });
                });

                ui.add_space(10.0);

                // Card 3: SSH port + Credentials
                let port_valid = state.parsed_port().is_some();
                section_card(ui, None, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&*t!("panel_ssh_on"))
                                .font(theme::semibold(13.0))
                                .color(theme::text_primary()),
                        );
                        TextField::new("panel_port", &mut state.port)
                            .width(64.0)
                            .height(28.0)
                            .corner_radius(theme::RADIUS_SM)
                            .invalid(!port_valid)
                            .show(ui);
                        if !t!("panel_port").is_empty() {
                            ui.label(
                                RichText::new(&*t!("panel_port"))
                                    .font(theme::regular(13.0))
                                    .color(theme::text_muted()),
                            );
                        }
                    });
                    if !port_valid {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(&*t!("panel_port_invalid"))
                                .font(theme::regular(11.5))
                                .color(theme::danger()),
                        );
                    }

                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(&*t!("panel_credentials"))
                            .font(theme::semibold(13.0))
                            .color(theme::text_primary()),
                    );
                    ui.add_space(8.0);

                    TextField::new("panel_user", &mut state.username)
                        .hint(&t!("panel_username"))
                        .leading_icon(regular::USER)
                        .show(ui);
                    ui.add_space(10.0);

                    ui.horizontal(|ui| {
                        ui.radio_value(&mut state.auth_mode, 0, &*t!("panel_auth_auto"));
                        ui.radio_value(&mut state.auth_mode, 1, &*t!("panel_auth_password"));
                        ui.radio_value(&mut state.auth_mode, 2, &*t!("panel_auth_key"));
                    });

                    if state.auth_mode == 1 {
                        ui.add_space(8.0);
                        TextField::new("panel_pass", &mut state.password)
                            .hint(&t!("panel_password"))
                            .leading_icon(regular::LOCK)
                            .secret(&mut state.show_password, true)
                            .show(ui);
                    } else if state.auth_mode == 2 {
                        ui.add_space(8.0);
                        let selected_label = state
                            .keychain_key_id
                            .and_then(|id| keychain_keys.iter().find(|k| k.id == id))
                            .map(|k| k.display_label().to_string())
                            .unwrap_or_else(|| {
                                if keychain_keys.is_empty() {
                                    "No keys in Keychain".to_string()
                                } else {
                                    "Select a key...".to_string()
                                }
                            });
                        egui::ComboBox::from_id_salt("host_keychain_select")
                            .width(ui.available_width())
                            .selected_text(selected_label)
                            .show_ui(ui, |ui| {
                                for key in keychain_keys {
                                    ui.selectable_value(
                                        &mut state.keychain_key_id,
                                        Some(key.id),
                                        format!(
                                            "{} ({})",
                                            key.display_label(),
                                            key.key_type.label()
                                        ),
                                    );
                                }
                            });
                    }
                });
            });

        // Footer CTA
        ui.add_space(8.0);
        let can_submit = !state.hostname.trim().is_empty() && state.parsed_port().is_some();
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 8.0) / 2.0;
            if button_enabled(
                ui,
                can_submit,
                &t!("panel_save"),
                ButtonVariant::Secondary,
                vec2(half, 36.0),
            )
            .clicked()
            {
                submitted = Some(false);
            }
            if button_enabled(
                ui,
                can_submit,
                &t!("connect"),
                ButtonVariant::Primary,
                vec2(half, 36.0),
            )
            .clicked()
            {
                submitted = Some(true);
            }
        });
    });

    if let Some(connect) = submitted {
        let host = state.to_host(vault);
        action = if connect {
            HostModalAction::SaveAndConnect(host)
        } else {
            HostModalAction::Save(host)
        };
    }

    if closed {
        HostModalAction::Cancel
    } else {
        action
    }
}

#[cfg(test)]
mod group_tests {
    use super::*;

    #[test]
    fn editing_a_host_keeps_its_group() {
        let mut host = Host::new("web", "a.example", "me");
        let mut vault = Vault::new();
        host.group_id = vault.group_named("Prod");
        let state = HostModalState::from_host(&host, &vault);
        assert_eq!(state.to_host(&mut vault).group_id, host.group_id);
    }
}
