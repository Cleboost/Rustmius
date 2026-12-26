//! Termius left navigation rail.

use crate::i18n::Language;
use crate::ui::media::icons::{self, IconStyle, bold, fill, regular};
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

const ITEMS: [(NavSection, &str, &str, IconStyle); 6] = [
    (
        NavSection::Hosts,
        "Hosts",
        fill::HARD_DRIVES,
        IconStyle::Fill,
    ),
    (
        NavSection::Keychain,
        "Keychain",
        regular::KEY,
        IconStyle::Regular,
    ),
    (
        NavSection::PortForwarding,
        "Port Forwarding",
        fill::SHARE_FAT,
        IconStyle::Fill,
    ),
    (
        NavSection::Snippets,
        "Snippets",
        bold::BRACKETS_CURLY,
        IconStyle::Bold,
    ),
    (
        NavSection::KnownHosts,
        "Known Hosts",
        fill::GLOBE,
        IconStyle::Fill,
    ),
    (NavSection::Logs, "Logs", fill::CLOCK, IconStyle::Fill),
];

pub fn render_sidebar(ui: &mut Ui, active: &mut NavSection, _lang: Language) {
    let rect = ui.max_rect();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, theme::light(22));

    for (i, (section, _, glyph, style)) in ITEMS.iter().enumerate() {
        let label = match section {
            NavSection::Hosts => &*t!("nav_hosts"),
            NavSection::Keychain => &*t!("nav_keychain"),
            NavSection::PortForwarding => &*t!("nav_port_forwarding"),
            NavSection::Snippets => &*t!("nav_snippets"),
            NavSection::KnownHosts => &*t!("nav_known_hosts"),
            NavSection::Logs => &*t!("nav_logs"),
        };
        let item = Rect::from_min_size(
            pos2(rect.left() + 6.0, rect.top() + 12.0 + 45.0 * i as f32),
            vec2(rect.width() - 12.0, 34.0),
        );
        let resp = ui
            .interact(item, ui.scope_id().with(("nav", i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let selected = *active == *section;
        if selected {
            painter.rect_filled(item, CornerRadius::same(theme::RADIUS_SM), theme::shade(16));
        } else if resp.hovered() {
            painter.rect_filled(item, CornerRadius::same(theme::RADIUS_SM), theme::shade(9));
        }
        let cy = item.center().y;
        icons::paint(
            &painter,
            pos2(rect.left() + 24.0, cy),
            glyph,
            16.0,
            if selected {
                theme::accent()
            } else {
                theme::icon()
            },
            *style,
        );
        painter.text(
            pos2(rect.left() + 45.0, cy),
            Align2::LEFT_CENTER,
            label,
            theme::medium(13.0),
            theme::text_sidebar(),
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
