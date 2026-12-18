//! Termius-inspired Keychain view for managing SSH keys.

use crate::storage::keychain::{
    DiscoveredSshKey, EcdsaCurveSize, RsaKeySize, SshKeyEntry, SshKeyType, discover_system_ssh_keys,
};
use crate::ui::icons::{self, IconStyle, bold, regular};
use crate::ui::theme;
use egui::{
    Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, TextEdit, Ui, Vec2, pos2, vec2,
};
use uuid::Uuid;

#[derive(Debug, Clone, Default)]
pub struct GenerateKeyForm {
    pub label: String,
    pub key_type: SshKeyType,
    pub ecdsa_bits: EcdsaCurveSize,
    pub rsa_bits: RsaKeySize,
    pub passphrase: String,
    pub show_passphrase: bool,
    pub save_passphrase: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ImportKeyForm {
    pub label: String,
    pub private_key_pem: String,
    pub public_key: String,
    pub certificate: String,
    pub passphrase: String,
    pub show_passphrase: bool,
    pub save_passphrase: bool,
    pub discovered_keys: Vec<DiscoveredSshKey>,
    pub error: Option<String>,
}

impl ImportKeyForm {
    pub fn open() -> Self {
        Self {
            discovered_keys: discover_system_ssh_keys(),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone)]
pub struct EditKeyForm {
    pub id: Uuid,
    pub label: String,
    pub dirty: bool,
    pub last_edit: Option<std::time::Instant>,
}

impl EditKeyForm {
    pub fn new(id: Uuid, label: String) -> Self {
        Self {
            id,
            label,
            dirty: false,
            last_edit: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub enum KeychainPanelMode {
    #[default]
    None,
    GenerateKey(GenerateKeyForm),
    ImportKey(ImportKeyForm),
    EditKey(EditKeyForm),
}

#[derive(Debug, Default)]
pub struct KeychainViewState {
    pub search_query: String,
    pub search_open: bool,
    pub new_key_menu_open: bool,
    pub selected_key_id: Option<Uuid>,
    pub panel_mode: KeychainPanelMode,
    pub pending_delete_id: Option<Uuid>,
}

pub enum KeychainAction {
    None,
    Generate {
        label: String,
        key_type: SshKeyType,
        ecdsa_bits: EcdsaCurveSize,
        rsa_bits: RsaKeySize,
        passphrase: Option<String>,
        save_passphrase: bool,
    },
    Import {
        label: String,
        private_key_pem: String,
        passphrase: Option<String>,
        save_passphrase: bool,
    },
    Rename {
        id: Uuid,
        label: String,
    },
    Delete(Uuid),
    CopyPublicKey(String),
}

const ACCENT_BLUE: Color32 = Color32::from_rgb(0x1E, 0x88, 0xE5);
const KEY_BADGE_BG: Color32 = Color32::from_rgb(0x0D, 0x47, 0x7A);
const PANEL_WIDTH: f32 = 324.0;

pub fn render_keychain_view(
    ui: &mut Ui,
    keys: &[SshKeyEntry],
    state: &mut KeychainViewState,
) -> KeychainAction {
    let mut action = KeychainAction::None;

    let panel_open = !matches!(state.panel_mode, KeychainPanelMode::None);
    let anim_t =
        ui.ctx()
            .animate_bool_with_time(egui::Id::unique("keychain_panel_anim"), panel_open, 0.18);
    let animated_panel_w = if anim_t > 0.0 {
        (PANEL_WIDTH * anim_t).max(1.0)
    } else {
        0.0
    };
    let full_rect = ui.available_rect_before_wrap();
    let main_width = (full_rect.width() - animated_panel_w).max(260.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;

        // Main left/center column (toolbar + empty state or keys list)
        ui.allocate_ui_with_layout(
            vec2(main_width, full_rect.height()),
            Layout::top_down(Align::LEFT),
            |ui| {
                render_toolbar(ui, state, &mut action);

                let query = state.search_query.trim().to_lowercase();
                let filtered: Vec<&SshKeyEntry> = keys
                    .iter()
                    .filter(|k| {
                        query.is_empty()
                            || k.label.to_lowercase().contains(&query)
                            || k.key_type.label().to_lowercase().contains(&query)
                    })
                    .collect();

                let is_generating = matches!(state.panel_mode, KeychainPanelMode::GenerateKey(_));

                if filtered.is_empty() && !is_generating {
                    render_empty_state(ui);
                } else {
                    render_keys_list(ui, &filtered, state);
                }
            },
        );

        // Right side panel (reusable drawer from host_modal, same Panel::right + 0.18s slide)
        if anim_t > 0.0 {
            let (title, subtitle): (&str, Option<&str>) = match state.panel_mode {
                KeychainPanelMode::None => ("", None),
                KeychainPanelMode::GenerateKey(_) => ("Generate Key", Some("Personal vault")),
                KeychainPanelMode::ImportKey(_) => ("Import Key", Some("Personal vault")),
                KeychainPanelMode::EditKey(_) => ("Key Details", Some("Personal vault")),
            };
            egui::Panel::right("keychain_editor_panel")
                .exact_size(animated_panel_w)
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    let closed =
                        crate::ui::side_panel::render_side_panel(ui, title, subtitle, |ui| {
                            render_right_panel(ui, keys, state, &mut action);
                        });
                    if closed {
                        if let KeychainPanelMode::EditKey(ref mut form) = state.panel_mode
                            && form.dirty
                        {
                            form.dirty = false;
                            form.last_edit = None;
                            action = KeychainAction::Rename {
                                id: form.id,
                                label: form.label.clone(),
                            };
                        }
                        state.panel_mode = KeychainPanelMode::None;
                    }
                });
        }
    });

    if let Some(delete_id) = state.pending_delete_id {
        let key_name = keys
            .iter()
            .find(|k| k.id == delete_id)
            .map(|k| k.display_label().to_string())
            .unwrap_or_else(|| "this key".to_string());
        let ctx = ui.ctx().clone();
        egui::Area::new(egui::Id::unique("keychain_delete_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(0.0, 0.0))
            .show(&ctx, |ui| {
                let screen = ctx.content_rect();
                ui.painter()
                    .rect_filled(screen, 0.0, Color32::from_black_alpha(110));
            });
        let mut close_modal = false;
        egui::Window::new("Delete SSH key")
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Tooltip)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .fixed_size(vec2(320.0, 0.0))
            .show(&ctx, |ui| {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "Are you sure you want to delete \"{key_name}\"? This action cannot be undone."
                    ))
                    .size(13.0)
                    .color(theme::TEXT_SIDEBAR),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let delete_btn = egui::Button::new(
                            RichText::new("Delete").color(Color32::WHITE).strong(),
                        )
                        .fill(Color32::from_rgb(0xC6, 0x28, 0x28))
                        .corner_radius(CornerRadius::same(6));
                        if ui.add(delete_btn).clicked() {
                            action = KeychainAction::Delete(delete_id);
                            close_modal = true;
                        }
                        if ui.button("Cancel").clicked() {
                            close_modal = true;
                        }
                    });
                });
            });
        if close_modal || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            state.pending_delete_id = None;
        }
    }

    action
}

fn render_toolbar(ui: &mut Ui, state: &mut KeychainViewState, _action: &mut KeychainAction) {
    Frame::new()
        .inner_margin(Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                // Reusable split button: + New key | v
                let btn_h = 30.0;
                let left_top = ui.cursor().min;
                let split = crate::ui::split_button::render_split_button(
                    ui,
                    "kc_new_key",
                    left_top,
                    btn_h,
                    "New key",
                    &mut state.new_key_menu_open,
                );
                let _ = ui.allocate_exact_size(split.rect.size(), Sense::hover());
                let rect = split.rect;
                if split.primary_clicked {
                    state.panel_mode = KeychainPanelMode::GenerateKey(GenerateKeyForm::default());
                    state.new_key_menu_open = false;
                }

                if state.new_key_menu_open {
                    let menu_pos = pos2(rect.left(), rect.bottom() + 4.0);
                    egui::Area::new(ui.scope_id().with("new_key_dropdown"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(menu_pos)
                        .show(ui.ctx(), |ui| {
                            Frame::new()
                                .fill(Color32::from_rgb(0xEC, 0xEF, 0xF1))
                                .stroke(Stroke::new(1.0_f32, theme::SEPARATOR))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::same(6))
                                .show(ui, |ui| {
                                    ui.set_min_width(150.0);
                                    if dropdown_item(ui, regular::KEY, "Generate key") {
                                        state.panel_mode = KeychainPanelMode::GenerateKey(
                                            GenerateKeyForm::default(),
                                        );
                                        state.new_key_menu_open = false;
                                    }
                                    if dropdown_item(ui, bold::PLUS, "Import key") {
                                        state.panel_mode =
                                            KeychainPanelMode::ImportKey(ImportKeyForm::open());
                                        state.new_key_menu_open = false;
                                    }
                                    ui.add_enabled_ui(false, |ui| {
                                        let _ = dropdown_item(ui, regular::USER, "New Identity");
                                    });
                                });
                        });
                }

                ui.add_space(10.0);
                let (import_rect, import_resp) =
                    ui.allocate_exact_size(vec2(86.0, btn_h), Sense::click());
                ui.painter().rect_filled(
                    import_rect,
                    CornerRadius::same(6),
                    theme::shade(if import_resp.hovered() { 30 } else { 20 }),
                );
                icons::paint(
                    ui.painter(),
                    pos2(import_rect.left() + 14.0, import_rect.center().y),
                    regular::FOLDER_SIMPLE,
                    15.0,
                    theme::TEXT_PRIMARY,
                    IconStyle::Regular,
                );
                ui.painter().text(
                    pos2(import_rect.left() + 29.0, import_rect.center().y),
                    Align2::LEFT_CENTER,
                    "Import",
                    theme::medium(13.0),
                    theme::TEXT_PRIMARY,
                );
                if import_resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Detect and import SSH keys from your system")
                    .clicked()
                {
                    state.panel_mode = KeychainPanelMode::ImportKey(ImportKeyForm::open());
                    state.new_key_menu_open = false;
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if state.search_open {
                        let edit = TextEdit::singleline(&mut state.search_query)
                            .hint_text("Search keys...")
                            .desired_width(140.0);
                        ui.add(edit);
                        let (crect, cresp) =
                            ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                        if cresp.hovered() {
                            ui.painter().rect_filled(
                                crect,
                                CornerRadius::same(6),
                                theme::shade(14),
                            );
                        }
                        ui.painter().text(
                            crect.center(),
                            Align2::CENTER_CENTER,
                            "×",
                            theme::medium(16.0),
                            theme::ICON_DARK,
                        );
                        if cresp
                            .on_hover_text("Close search")
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            state.search_query.clear();
                            state.search_open = false;
                        }
                    } else {
                        let (srect, sresp) =
                            ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                        if sresp.hovered() {
                            ui.painter().rect_filled(
                                srect,
                                CornerRadius::same(6),
                                theme::shade(14),
                            );
                        }
                        icons::paint(
                            ui.painter(),
                            srect.center(),
                            regular::SEARCH,
                            15.0,
                            theme::ICON_DARK,
                            IconStyle::Regular,
                        );
                        if sresp
                            .on_hover_text("Search keys")
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            state.search_open = true;
                        }
                    }
                });
            });
        });

    let sep_y = ui.cursor().top();
    ui.painter().hline(
        ui.max_rect().x_range(),
        sep_y,
        Stroke::new(1.0_f32, theme::SEPARATOR),
    );
}

fn dropdown_item(ui: &mut Ui, glyph: &str, label: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(150.0, 30.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), theme::shade(16));
    }
    icons::paint(
        ui.painter(),
        pos2(rect.left() + 14.0, rect.center().y),
        glyph,
        14.0,
        theme::ICON_DARK,
        IconStyle::Regular,
    );
    ui.painter().text(
        pos2(rect.left() + 34.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::medium(13.0),
        theme::TEXT_SIDEBAR,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

fn render_empty_state(ui: &mut Ui) {
    let avail = ui.available_rect_before_wrap();
    let center = avail.center();
    let badge_rect = Rect::from_center_size(pos2(center.x, center.y - 42.0), vec2(48.0, 48.0));
    ui.painter()
        .rect_filled(badge_rect, CornerRadius::same(12), theme::shade(18));
    icons::paint(
        ui.painter(),
        badge_rect.center(),
        regular::KEY,
        22.0,
        theme::ICON_DARK,
        IconStyle::Regular,
    );
    ui.painter().text(
        pos2(center.x, center.y + 4.0),
        Align2::CENTER_CENTER,
        "Add credentials",
        theme::semibold(15.0),
        theme::TEXT_SIDEBAR,
    );
    ui.painter().text(
        pos2(center.x, center.y + 28.0),
        Align2::CENTER_CENTER,
        "Store your credentials to quick and securely access your servers.",
        theme::regular(12.5),
        theme::TEXT_MUTED,
    );
}

fn render_keys_list(ui: &mut Ui, keys: &[&SshKeyEntry], state: &mut KeychainViewState) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        Frame::new().inner_margin(Margin::same(16)).show(ui, |ui| {
            ui.label(
                RichText::new("Keys")
                    .size(13.0)
                    .strong()
                    .color(theme::TEXT_SIDEBAR),
            );
            ui.add_space(10.0);

            if let KeychainPanelMode::GenerateKey(ref form) = state.panel_mode {
                let preview_label = if form.label.trim().is_empty() {
                    "Add a label..."
                } else {
                    form.label.trim()
                };
                render_key_card(
                    ui,
                    preview_label,
                    &format!("Type {}", form.key_type.label()),
                    true,
                );
                ui.add_space(8.0);
            }

            for entry in keys {
                let selected = state.selected_key_id == Some(entry.id)
                    && matches!(state.panel_mode, KeychainPanelMode::EditKey(ref f) if f.id == entry.id);
                let (clicked, edit_clicked, delete_clicked) = render_key_card_with_actions(
                    ui,
                    entry.id,
                    entry.display_label(),
                    &format!("Type {}", entry.key_type.label()),
                    selected,
                );
                if delete_clicked {
                    state.pending_delete_id = Some(entry.id);
                } else if edit_clicked || clicked {
                    if selected {
                        state.selected_key_id = None;
                        state.panel_mode = KeychainPanelMode::None;
                    } else {
                        state.selected_key_id = Some(entry.id);
                        state.panel_mode = KeychainPanelMode::EditKey(EditKeyForm::new(
                            entry.id,
                            entry.label.clone(),
                        ));
                    }
                }
                ui.add_space(8.0);
            }
        });
    });
}

fn render_key_card(ui: &mut Ui, title: &str, subtitle: &str, selected: bool) -> egui::Response {
    let width = ui.available_width().min(360.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 54.0), Sense::click());
    let stroke = if selected {
        Stroke::new(1.5_f32, ACCENT_BLUE)
    } else if resp.hovered() {
        Stroke::new(1.0_f32, theme::shade(36))
    } else {
        Stroke::new(1.0_f32, theme::SEPARATOR)
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(10),
        Color32::from_rgba_unmultiplied(255, 255, 255, 160),
        stroke,
        StrokeKind::Inside,
    );

    let badge = Rect::from_min_size(pos2(rect.left() + 10.0, rect.top() + 9.0), vec2(36.0, 36.0));
    ui.painter()
        .rect_filled(badge, CornerRadius::same(8), KEY_BADGE_BG);
    icons::paint(
        ui.painter(),
        badge.center(),
        regular::KEY,
        17.0,
        Color32::WHITE,
        IconStyle::Regular,
    );

    ui.painter().text(
        pos2(badge.right() + 12.0, rect.top() + 19.0),
        Align2::LEFT_CENTER,
        title,
        theme::medium(13.0),
        theme::TEXT_SIDEBAR,
    );
    ui.painter().text(
        pos2(badge.right() + 12.0, rect.top() + 36.0),
        Align2::LEFT_CENTER,
        subtitle,
        theme::regular(11.5),
        theme::TEXT_MUTED,
    );

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn render_key_card_with_actions(
    ui: &mut Ui,
    id: Uuid,
    title: &str,
    subtitle: &str,
    selected: bool,
) -> (bool, bool, bool) {
    let width = ui.available_width().min(360.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 54.0), Sense::hover());

    let card_resp = ui
        .interact(rect, ui.scope_id().with((id, "card")), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);

    let stroke = if selected {
        Stroke::new(1.5_f32, ACCENT_BLUE)
    } else if card_resp.hovered() {
        Stroke::new(1.0_f32, theme::shade(36))
    } else {
        Stroke::new(1.0_f32, theme::SEPARATOR)
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(10),
        Color32::from_rgba_unmultiplied(255, 255, 255, 160),
        stroke,
        StrokeKind::Inside,
    );

    let badge = Rect::from_min_size(pos2(rect.left() + 10.0, rect.top() + 9.0), vec2(36.0, 36.0));
    ui.painter()
        .rect_filled(badge, CornerRadius::same(8), KEY_BADGE_BG);
    icons::paint(
        ui.painter(),
        badge.center(),
        regular::KEY,
        17.0,
        Color32::WHITE,
        IconStyle::Regular,
    );

    ui.painter().text(
        pos2(badge.right() + 12.0, rect.top() + 19.0),
        Align2::LEFT_CENTER,
        title,
        theme::medium(13.0),
        theme::TEXT_SIDEBAR,
    );
    ui.painter().text(
        pos2(badge.right() + 12.0, rect.top() + 36.0),
        Align2::LEFT_CENTER,
        subtitle,
        theme::regular(11.5),
        theme::TEXT_MUTED,
    );

    let actions = crate::ui::item_card::render_card_actions(
        ui,
        id,
        rect,
        true,
        card_resp.hovered() || selected,
    );

    (
        card_resp.clicked() && !actions.edit_clicked && !actions.delete_clicked,
        actions.edit_clicked,
        actions.delete_clicked,
    )
}

fn render_right_panel(
    ui: &mut Ui,
    keys: &[SshKeyEntry],
    state: &mut KeychainViewState,
    action: &mut KeychainAction,
) {
    let close_panel = false;

    match &mut state.panel_mode {
        KeychainPanelMode::None => {}
        KeychainPanelMode::GenerateKey(form) => {
            ui.label(RichText::new("Label").size(11.5).color(ACCENT_BLUE));
            ui.add_space(4.0);
            ui.add(
                TextEdit::singleline(&mut form.label)
                    .hint_text("My SSH key")
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(14.0);

            ui.label(
                RichText::new("Key type")
                    .size(12.0)
                    .color(theme::TEXT_SIDEBAR),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for kt in SshKeyType::ALL {
                    let active = form.key_type == kt;
                    let btn =
                        egui::Button::new(RichText::new(kt.label()).size(12.0).color(if active {
                            Color32::WHITE
                        } else {
                            theme::TEXT_SIDEBAR
                        }))
                        .fill(if active {
                            ACCENT_BLUE
                        } else {
                            theme::shade(14)
                        })
                        .corner_radius(CornerRadius::same(6))
                        .min_size(vec2(82.0, 28.0));
                    if ui.add(btn).clicked() {
                        form.key_type = kt;
                    }
                }
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(form.key_type.openssh_hint())
                    .size(11.0)
                    .color(theme::TEXT_MUTED),
            );

            match form.key_type {
                SshKeyType::Ecdsa => {
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("Elliptic curve size (bits)")
                            .size(12.0)
                            .color(theme::TEXT_SIDEBAR),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for bits in EcdsaCurveSize::ALL {
                            let active = form.ecdsa_bits == bits;
                            let btn = egui::Button::new(
                                RichText::new(bits.label()).size(12.0).color(if active {
                                    Color32::WHITE
                                } else {
                                    theme::TEXT_SIDEBAR
                                }),
                            )
                            .fill(if active {
                                ACCENT_BLUE
                            } else {
                                theme::shade(14)
                            })
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(82.0, 28.0));
                            if ui.add(btn).clicked() {
                                form.ecdsa_bits = bits;
                            }
                        }
                    });
                }
                SshKeyType::Rsa => {
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("Key size (bits)")
                            .size(12.0)
                            .color(theme::TEXT_SIDEBAR),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for bits in RsaKeySize::ALL {
                            let active = form.rsa_bits == bits;
                            let btn = egui::Button::new(
                                RichText::new(bits.label()).size(12.0).color(if active {
                                    Color32::WHITE
                                } else {
                                    theme::TEXT_SIDEBAR
                                }),
                            )
                            .fill(if active {
                                ACCENT_BLUE
                            } else {
                                theme::shade(14)
                            })
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(82.0, 28.0));
                            if ui.add(btn).clicked() {
                                form.rsa_bits = bits;
                            }
                        }
                    });
                }
                SshKeyType::Ed25519 => {}
            }

            ui.add_space(16.0);

            ui.label(
                RichText::new("Passphrase")
                    .size(12.0)
                    .color(theme::TEXT_SIDEBAR),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add(
                    TextEdit::singleline(&mut form.passphrase)
                        .password(!form.show_passphrase)
                        .hint_text("Optional passphrase")
                        .desired_width(ui.available_width() - 32.0),
                );
                let (erect, eresp) = ui.allocate_exact_size(vec2(26.0, 24.0), Sense::click());
                if eresp.hovered() {
                    ui.painter()
                        .rect_filled(erect, CornerRadius::same(5), theme::shade(14));
                }
                icons::paint(
                    ui.painter(),
                    erect.center(),
                    if form.show_passphrase {
                        regular::EYE_SLASH
                    } else {
                        regular::EYE
                    },
                    15.0,
                    theme::ICON_DARK,
                    IconStyle::Regular,
                );
                if eresp
                    .on_hover_text("Toggle visibility")
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    form.show_passphrase = !form.show_passphrase;
                }
            });
            ui.add_space(8.0);
            ui.checkbox(&mut form.save_passphrase, "Save passphrase");

            if let Some(err) = &form.error {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(err)
                        .size(11.5)
                        .color(Color32::from_rgb(0xC6, 0x28, 0x28)),
                );
            }

            ui.add_space(18.0);
            let save_btn = egui::Button::new(
                RichText::new("Generate & save")
                    .size(13.0)
                    .strong()
                    .color(Color32::WHITE),
            )
            .fill(ACCENT_BLUE)
            .corner_radius(CornerRadius::same(8))
            .min_size(Vec2::new(ui.available_width(), 36.0));
            if ui.add(save_btn).clicked() {
                let pw = if form.passphrase.trim().is_empty() {
                    None
                } else {
                    Some(form.passphrase.clone())
                };
                *action = KeychainAction::Generate {
                    label: form.label.clone(),
                    key_type: form.key_type,
                    ecdsa_bits: form.ecdsa_bits,
                    rsa_bits: form.rsa_bits,
                    passphrase: pw,
                    save_passphrase: form.save_passphrase,
                };
            }
        }
        KeychainPanelMode::ImportKey(form) => {
            // Handle OS drag-and-drop of a private key file onto the app
            let dropped_paths: Vec<std::path::PathBuf> = ui.ctx().input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .collect()
            });
            if let Some(path) = dropped_paths.into_iter().next()
                && let Ok(content) = std::fs::read_to_string(&path)
            {
                form.private_key_pem = content.trim().to_string();
                if form.label.trim().is_empty()
                    && let Some(stem) = path.file_name().and_then(|n| n.to_str())
                {
                    form.label = stem.to_string();
                }
                let pub_path = path.with_file_name(format!(
                    "{}.pub",
                    path.file_name().and_then(|n| n.to_str()).unwrap_or("")
                ));
                if let Ok(pub_content) = std::fs::read_to_string(pub_path) {
                    form.public_key = pub_content.trim().to_string();
                }
                form.error = None;
            }

            egui::ScrollArea::vertical().show(ui, |ui| {
                if !form.discovered_keys.is_empty() {
                    ui.label(
                        RichText::new("Detected on this system (~/.ssh)")
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                    );
                    ui.add_space(4.0);
                    let mut picked: Option<DiscoveredSshKey> = None;
                    for dk in &form.discovered_keys {
                        let resp = ui
                            .add(
                                egui::Button::new(
                                    RichText::new(&dk.name)
                                        .size(12.0)
                                        .color(theme::TEXT_SIDEBAR),
                                )
                                .fill(theme::shade(14))
                                .corner_radius(CornerRadius::same(6))
                                .min_size(Vec2::new(ui.available_width(), 26.0)),
                            )
                            .on_hover_text(dk.path.display().to_string());
                        if resp.clicked() {
                            picked = Some(dk.clone());
                        }
                    }
                    if let Some(dk) = picked {
                        form.label = dk.name;
                        form.private_key_pem = dk.private_key_pem;
                        form.public_key = dk.public_key.unwrap_or_default();
                        form.error = None;
                    }
                    ui.add_space(10.0);
                }

                ui.label(RichText::new("Label").size(11.5).color(theme::TEXT_MUTED));
                ui.add(
                    TextEdit::singleline(&mut form.label)
                        .hint_text("Label")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(8.0);

                ui.label(RichText::new("Private key *").size(11.5).color(ACCENT_BLUE));
                ui.add(
                    TextEdit::multiline(&mut form.private_key_pem)
                        .desired_rows(4)
                        .desired_width(f32::INFINITY)
                        .hint_text("-----BEGIN OPENSSH PRIVATE KEY-----"),
                );
                ui.add_space(8.0);

                ui.label(
                    RichText::new("Public key")
                        .size(11.5)
                        .color(theme::TEXT_MUTED),
                );
                ui.add(
                    TextEdit::multiline(&mut form.public_key)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text("ssh-ed25519 AAAA... (optional)"),
                );
                ui.add_space(8.0);

                ui.label(
                    RichText::new("Certificate")
                        .size(11.5)
                        .color(theme::TEXT_MUTED),
                );
                ui.add(
                    TextEdit::multiline(&mut form.certificate)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text("Optional certificate"),
                );
                ui.add_space(8.0);

                ui.label(
                    RichText::new("Passphrase")
                        .size(11.5)
                        .color(theme::TEXT_SIDEBAR),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut form.passphrase)
                            .password(!form.show_passphrase)
                            .hint_text("If encrypted")
                            .desired_width(ui.available_width() - 32.0),
                    );
                    let (erect, eresp) = ui.allocate_exact_size(vec2(26.0, 24.0), Sense::click());
                    if eresp.hovered() {
                        ui.painter()
                            .rect_filled(erect, CornerRadius::same(5), theme::shade(14));
                    }
                    icons::paint(
                        ui.painter(),
                        erect.center(),
                        if form.show_passphrase {
                            regular::EYE_SLASH
                        } else {
                            regular::EYE
                        },
                        15.0,
                        theme::ICON_DARK,
                        IconStyle::Regular,
                    );
                    if eresp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        form.show_passphrase = !form.show_passphrase;
                    }
                });
                ui.checkbox(&mut form.save_passphrase, "Save passphrase");

                if let Some(err) = &form.error {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(err)
                            .size(11.5)
                            .color(Color32::from_rgb(0xC6, 0x28, 0x28)),
                    );
                }

                ui.add_space(10.0);
                // Drag & drop hint box
                Frame::new()
                    .fill(theme::shade(8))
                    .stroke(Stroke::new(1.0_f32, theme::SEPARATOR))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(12, 12))
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("Drag and drop a private key file to import")
                                    .size(11.5)
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                    });

                ui.add_space(12.0);
                let import_btn = egui::Button::new(
                    RichText::new("Import & save")
                        .size(13.0)
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(ACCENT_BLUE)
                .corner_radius(CornerRadius::same(8))
                .min_size(Vec2::new(ui.available_width(), 36.0));
                if ui.add(import_btn).clicked() {
                    let pw = if form.passphrase.trim().is_empty() {
                        None
                    } else {
                        Some(form.passphrase.clone())
                    };
                    *action = KeychainAction::Import {
                        label: form.label.clone(),
                        private_key_pem: form.private_key_pem.clone(),
                        passphrase: pw,
                        save_passphrase: form.save_passphrase,
                    };
                }
            });
        }
        KeychainPanelMode::EditKey(form) => {
            let Some(entry) = keys.iter().find(|k| k.id == form.id) else {
                state.panel_mode = KeychainPanelMode::None;
                return;
            };
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.label(RichText::new("Label *").size(11.5).color(theme::TEXT_MUTED));
                ui.add_space(2.0);
                if ui
                    .add(TextEdit::singleline(&mut form.label).desired_width(f32::INFINITY))
                    .changed()
                {
                    form.dirty = true;
                    form.last_edit = Some(std::time::Instant::now());
                }
                if form.dirty
                    && let Some(t) = form.last_edit
                {
                    let wait = std::time::Duration::from_millis(500);
                    if t.elapsed() >= wait {
                        form.dirty = false;
                        form.last_edit = None;
                        *action = KeychainAction::Rename {
                            id: entry.id,
                            label: form.label.clone(),
                        };
                    } else {
                        ui.ctx().request_repaint_after(wait - t.elapsed());
                    }
                }
                ui.add_space(12.0);

                ui.label(
                    RichText::new("Private key *")
                        .size(11.5)
                        .color(theme::TEXT_MUTED),
                );
                ui.add_space(2.0);
                let mut priv_pem = if ui.available_width() >= 260.0 {
                    entry.private_key_pem.clone()
                } else {
                    String::new()
                };
                egui::ScrollArea::vertical()
                    .id_salt("edit_priv_key_scroll")
                    .max_height(155.0)
                    .show(ui, |ui| {
                        ui.add(
                            TextEdit::multiline(&mut priv_pem)
                                .font(egui::TextStyle::Monospace)
                                .desired_rows(10)
                                .desired_width(f32::INFINITY)
                                .interactive(false),
                        );
                    });
                ui.add_space(12.0);

                ui.label(
                    RichText::new("Public key")
                        .size(11.5)
                        .color(theme::TEXT_MUTED),
                );
                ui.add_space(2.0);
                let mut pk = if ui.available_width() >= 260.0 {
                    entry.public_key.clone()
                } else {
                    String::new()
                };
                egui::ScrollArea::vertical()
                    .id_salt("edit_pub_key_scroll")
                    .max_height(155.0)
                    .show(ui, |ui| {
                        ui.add(
                            TextEdit::multiline(&mut pk)
                                .font(egui::TextStyle::Monospace)
                                .desired_rows(10)
                                .desired_width(f32::INFINITY)
                                .interactive(false),
                        );
                    });
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button("Copy public key").clicked() {
                        *action = KeychainAction::CopyPublicKey(entry.public_key.clone());
                    }
                    if ui.button("Copy private key").clicked() {
                        ui.ctx().copy_text(entry.private_key_pem.clone());
                    }
                });
            });
        }
    }

    if close_panel {
        state.panel_mode = KeychainPanelMode::None;
    }
}
