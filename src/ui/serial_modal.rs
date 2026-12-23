//! Right-hand side drawer for selecting and opening a local USB/Serial port.

use crate::core::serial::{
    COMMON_BAUD_RATES, SerialConfig, SerialDataBits, SerialFlowControl, SerialParity,
    SerialPortInfo, SerialStopBits, list_serial_ports,
};
use crate::ui::icons::{self, IconStyle, regular};
use crate::ui::side_panel::render_side_panel;
use crate::ui::theme;
use egui::{CornerRadius, RichText, Sense, Stroke, Ui, vec2};
use rust_i18n::t;

pub struct SerialModalState {
    pub ports: Vec<SerialPortInfo>,
    pub selected_port: String,
    pub baud_rate: u32,
    pub custom_baud: String,
    pub use_custom_baud: bool,
    pub data_bits: SerialDataBits,
    pub parity: SerialParity,
    pub stop_bits: SerialStopBits,
    pub flow_control: SerialFlowControl,
    pub advanced_open: bool,
    pub error: Option<String>,
}

impl SerialModalState {
    pub fn open_with_scan() -> Self {
        let mut state = Self {
            ports: Vec::new(),
            selected_port: String::new(),
            baud_rate: 115_200,
            custom_baud: "115200".to_string(),
            use_custom_baud: false,
            data_bits: SerialDataBits::Eight,
            parity: SerialParity::None,
            stop_bits: SerialStopBits::One,
            flow_control: SerialFlowControl::None,
            advanced_open: false,
            error: None,
        };
        state.refresh_ports();
        state
    }

    pub fn refresh_ports(&mut self) {
        self.ports = list_serial_ports();
        if self.selected_port.is_empty()
            && let Some(first) = self.ports.first()
        {
            self.selected_port = first.port_name.clone();
        }
        self.error = None;
    }

    fn build_config(&self) -> Result<SerialConfig, String> {
        let port = self.selected_port.trim().to_string();
        if port.is_empty() {
            return Err(t!("serial_error_no_port").to_string());
        }
        let baud_rate = if self.use_custom_baud {
            self.custom_baud
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|&b| b > 0)
                .ok_or_else(|| t!("serial_error_baud").to_string())?
        } else {
            self.baud_rate
        };
        Ok(SerialConfig {
            port,
            baud_rate,
            data_bits: self.data_bits,
            parity: self.parity,
            stop_bits: self.stop_bits,
            flow_control: self.flow_control,
        })
    }
}

pub enum SerialModalAction {
    None,
    Close,
    Connect(SerialConfig),
}

pub fn render_serial_panel(ui: &mut Ui, state: &mut SerialModalState) -> SerialModalAction {
    let mut action = SerialModalAction::None;

    let title = t!("serial");
    let subtitle = t!("serial_subtitle");
    let closed = render_side_panel(ui, &title, Some(&subtitle), |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;

                // --- Port & Baud rate card
                section_card(ui, &t!("serial_port"), |ui| {
                    ui.horizontal(|ui| {
                        let available = (ui.available_width() - 36.0).max(100.0);
                        egui::ComboBox::from_id_salt("serial_port_combo")
                            .width(available)
                            .selected_text(if state.selected_port.is_empty() {
                                t!("serial_select_port").to_string()
                            } else {
                                state.selected_port.clone()
                            })
                            .show_ui(ui, |ui| {
                                if state.ports.is_empty() {
                                    ui.label(
                                        RichText::new(t!("serial_no_ports"))
                                            .font(theme::regular(12.0))
                                            .color(theme::TEXT_MUTED),
                                    );
                                }
                                for p in &state.ports {
                                    ui.selectable_value(
                                        &mut state.selected_port,
                                        p.port_name.clone(),
                                        &p.label,
                                    );
                                }
                            });

                        let (rrect, rresp) =
                            ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                        let rresp = rresp
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(t!("serial_refresh"));
                        if rresp.hovered() {
                            ui.painter().rect_filled(
                                rrect,
                                CornerRadius::same(6),
                                theme::shade(16),
                            );
                        }
                        icons::paint(
                            ui.painter(),
                            rrect.center(),
                            regular::REFRESH,
                            15.0,
                            theme::ICON_DARK,
                            IconStyle::Regular,
                        );
                        if rresp.clicked() {
                            state.refresh_ports();
                        }
                    });

                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(t!("serial_baud_rate"))
                            .font(theme::semibold(12.0))
                            .color(theme::TEXT_MUTED),
                    );
                    let selected_label = if state.use_custom_baud {
                        t!("serial_custom_baud").to_string()
                    } else {
                        format!("{}", state.baud_rate)
                    };
                    egui::ComboBox::from_id_salt("serial_baud_combo")
                        .width(ui.available_width())
                        .selected_text(selected_label)
                        .show_ui(ui, |ui| {
                            for &rate in COMMON_BAUD_RATES {
                                if ui
                                    .selectable_label(
                                        !state.use_custom_baud && state.baud_rate == rate,
                                        format!("{rate}"),
                                    )
                                    .clicked()
                                {
                                    state.baud_rate = rate;
                                    state.use_custom_baud = false;
                                }
                            }
                            if ui
                                .selectable_label(state.use_custom_baud, t!("serial_custom_baud"))
                                .clicked()
                            {
                                state.use_custom_baud = true;
                            }
                        });

                    if state.use_custom_baud {
                        ui.add_space(4.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut state.custom_baud)
                                .desired_width(f32::INFINITY)
                                .hint_text("115200")
                                .font(theme::regular(12.5)),
                        );
                    }
                });

                // --- Collapsible advanced settings (8N1 defaults)
                let adv_label = if state.advanced_open {
                    format!("- {}", t!("serial_advanced"))
                } else {
                    format!("+ {}", t!("serial_advanced"))
                };
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(adv_label)
                                .font(theme::medium(12.5))
                                .color(theme::TEXT_MUTED),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    state.advanced_open = !state.advanced_open;
                }

                if state.advanced_open {
                    section_card(ui, &t!("serial_line_settings"), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(t!("serial_data_bits"))
                                    .font(theme::regular(12.0))
                                    .color(theme::TEXT_MUTED),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    egui::ComboBox::from_id_salt("serial_databits")
                                        .width(96.0)
                                        .selected_text(state.data_bits.as_str())
                                        .show_ui(ui, |ui| {
                                            for db in [
                                                SerialDataBits::Five,
                                                SerialDataBits::Six,
                                                SerialDataBits::Seven,
                                                SerialDataBits::Eight,
                                            ] {
                                                ui.selectable_value(
                                                    &mut state.data_bits,
                                                    db,
                                                    db.as_str(),
                                                );
                                            }
                                        });
                                },
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(t!("serial_parity"))
                                    .font(theme::regular(12.0))
                                    .color(theme::TEXT_MUTED),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    egui::ComboBox::from_id_salt("serial_parity")
                                        .width(96.0)
                                        .selected_text(state.parity.as_str())
                                        .show_ui(ui, |ui| {
                                            for p in [
                                                SerialParity::None,
                                                SerialParity::Odd,
                                                SerialParity::Even,
                                            ] {
                                                ui.selectable_value(
                                                    &mut state.parity,
                                                    p,
                                                    p.as_str(),
                                                );
                                            }
                                        });
                                },
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(t!("serial_stop_bits"))
                                    .font(theme::regular(12.0))
                                    .color(theme::TEXT_MUTED),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    egui::ComboBox::from_id_salt("serial_stopbits")
                                        .width(96.0)
                                        .selected_text(state.stop_bits.as_str())
                                        .show_ui(ui, |ui| {
                                            for sb in [SerialStopBits::One, SerialStopBits::Two] {
                                                ui.selectable_value(
                                                    &mut state.stop_bits,
                                                    sb,
                                                    sb.as_str(),
                                                );
                                            }
                                        });
                                },
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(t!("serial_flow_control"))
                                    .font(theme::regular(12.0))
                                    .color(theme::TEXT_MUTED),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    egui::ComboBox::from_id_salt("serial_flow")
                                        .width(96.0)
                                        .selected_text(state.flow_control.as_str())
                                        .show_ui(ui, |ui| {
                                            for fc in [
                                                SerialFlowControl::None,
                                                SerialFlowControl::Software,
                                                SerialFlowControl::Hardware,
                                            ] {
                                                ui.selectable_value(
                                                    &mut state.flow_control,
                                                    fc,
                                                    fc.as_str(),
                                                );
                                            }
                                        });
                                },
                            );
                        });
                    });
                }

                if let Some(ref err) = state.error {
                    ui.label(
                        RichText::new(err)
                            .font(theme::regular(12.0))
                            .color(egui::Color32::from_rgb(200, 50, 50)),
                    );
                }

                ui.add_space(6.0);
                let btn = egui::Button::new(
                    RichText::new(t!("connect"))
                        .font(theme::semibold(13.0))
                        .color(egui::Color32::WHITE),
                )
                .fill(theme::ACCENT_BLUE)
                .corner_radius(CornerRadius::same(6))
                .min_size(vec2(ui.available_width(), 34.0));
                if ui
                    .add(btn)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    match state.build_config() {
                        Ok(cfg) => action = SerialModalAction::Connect(cfg),
                        Err(e) => state.error = Some(e),
                    }
                }
            });
    });

    if closed {
        SerialModalAction::Close
    } else {
        action
    }
}

fn section_card(ui: &mut Ui, label: &str, content: impl FnOnce(&mut Ui)) {
    egui::Frame::NONE
        .fill(theme::light(90))
        .stroke(Stroke::new(1.0_f32, theme::SEPARATOR))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(label)
                    .font(theme::semibold(12.0))
                    .color(theme::TEXT_MUTED),
            );
            ui.add_space(4.0);
            content(ui);
        });
}
