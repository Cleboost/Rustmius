//! Termius left navigation rail.

use crate::i18n::Language;
use crate::ui::media::icons::{self, IconStyle, regular};
use crate::ui::theme;
use egui::{Align2, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui, pos2, vec2};
use rust_i18n::t;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavSection {
    Hosts,
    Keychain,
    PortForwarding,
    Snippets,
    KnownHosts,
    Logs,
}

const ITEMS: [(NavSection, &str, &str); 6] = [
    (NavSection::Hosts, "Hosts", regular::HARD_DRIVES),
    (NavSection::Keychain, "Keychain", regular::KEY),
    (
        NavSection::PortForwarding,
        "Port Forwarding",
        regular::SHARE_FAT,
    ),
    (NavSection::Snippets, "Snippets", regular::BRACKETS_CURLY),
    (NavSection::KnownHosts, "Known Hosts", regular::GLOBE),
    (NavSection::Logs, "Logs", regular::CLOCK),
];

pub fn render_sidebar(ui: &mut Ui, active: &mut NavSection, _lang: Language) {
    let rect = ui.max_rect();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, theme::sidebar_bg());

    for (i, (section, _, glyph)) in ITEMS.iter().enumerate() {
        let label = match section {
            NavSection::Hosts => &*t!("nav_hosts"),
            NavSection::Keychain => &*t!("nav_keychain"),
            NavSection::PortForwarding => &*t!("nav_port_forwarding"),
            NavSection::Snippets => &*t!("nav_snippets"),
            NavSection::KnownHosts => &*t!("nav_known_hosts"),
            NavSection::Logs => &*t!("nav_logs"),
        };
        let item = Rect::from_min_size(
            pos2(rect.left() + 8.0, rect.top() + 12.0 + 38.0 * i as f32),
            vec2(rect.width() - 16.0, 34.0),
        );
        let resp = ui
            .interact(item, ui.scope_id().with(("nav", i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let selected = *active == *section;
        if selected {
            painter.rect_filled(item, CornerRadius::same(theme::RADIUS_MD), theme::shade(20));
        } else if resp.hovered() {
            painter.rect_filled(item, CornerRadius::same(theme::RADIUS_MD), theme::shade(10));
        }
        let cy = item.center().y;
        icons::paint(
            &painter,
            pos2(rect.left() + 26.0, cy),
            glyph,
            16.0,
            if selected {
                theme::accent()
            } else {
                theme::icon()
            },
            IconStyle::Regular,
        );
        painter.text(
            pos2(rect.left() + 46.0, cy),
            Align2::LEFT_CENTER,
            label,
            if selected {
                theme::semibold(13.0)
            } else {
                theme::medium(13.0)
            },
            if selected {
                theme::text_primary()
            } else {
                theme::text_sidebar()
            },
        );
        if resp.clicked() {
            *active = *section;
        }
    }

    painter.vline(
        rect.right() - 0.5,
        rect.y_range(),
        Stroke::new(1.0_f32, theme::separator()),
    );
}
