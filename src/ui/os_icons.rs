//! OS & Linux distribution badge colors and vector icons (Termius style).

use crate::storage::{HostSource, OsKind};
use crate::ui::icons::{self, IconStyle, fill};
use crate::ui::theme;
use egui::{Align2, Color32, CornerRadius, Painter, Pos2, Rect, Stroke, pos2, vec2};

pub fn os_badge_color(os: OsKind, source: &HostSource) -> Color32 {
    match os {
        OsKind::Debian => Color32::from_rgb(0xB8, 0x00, 0x4C),
        OsKind::Ubuntu => Color32::from_rgb(0xE9, 0x54, 0x20),
        OsKind::Arch => Color32::from_rgb(0x17, 0x93, 0xD1),
        OsKind::Fedora => Color32::from_rgb(0x3C, 0x6E, 0xB4),
        OsKind::NixOS => Color32::from_rgb(0x52, 0x77, 0xC3),
        OsKind::Alpine => Color32::from_rgb(0x0D, 0x59, 0x7F),
        OsKind::CentOs => Color32::from_rgb(0x93, 0x22, 0x79),
        OsKind::RedHat => Color32::from_rgb(0xEE, 0x00, 0x00),
        OsKind::Rocky => Color32::from_rgb(0x10, 0xB9, 0x81),
        OsKind::Alma => Color32::from_rgb(0x0F, 0x42, 0x66),
        OsKind::Kali => Color32::from_rgb(0x26, 0x8B, 0xEE),
        OsKind::Mint => Color32::from_rgb(0x69, 0xB5, 0x3F),
        OsKind::OpenSuse => Color32::from_rgb(0x73, 0xBA, 0x25),
        OsKind::Gentoo => Color32::from_rgb(0x54, 0x48, 0x7A),
        OsKind::Manjaro => Color32::from_rgb(0x35, 0xBF, 0x5C),
        OsKind::FreeBsd => Color32::from_rgb(0xAB, 0x2B, 0x28),
        OsKind::MacOs => Color32::from_rgb(0x2E, 0x34, 0x40),
        OsKind::Windows => Color32::from_rgb(0x00, 0x78, 0xD4),
        OsKind::Linux => Color32::from_rgb(0x24, 0x34, 0x47),
        OsKind::Unknown => match source {
            HostSource::SshConfig => theme::ACCENT_BLUE,
            HostSource::Manual => theme::ACCENT_ORANGE,
        },
    }
}

pub fn paint_os_tile(painter: &Painter, rect: Rect, os: OsKind, source: &HostSource) {
    if let Some((uri, bytes)) = os_svg(os) {
        paint_svg(painter, rect, CornerRadius::same(8), uri, bytes);
        return;
    }
    let bg = os_badge_color(os, source);
    painter.rect_filled(rect, CornerRadius::same(8), bg);
    paint_os_symbol(painter, rect.center(), os, 1.0);
}

pub fn paint_os_mini_badge(painter: &Painter, center: Pos2, os: OsKind) {
    let rect = Rect::from_center_size(center, vec2(18.0, 18.0));
    if let Some((uri, bytes)) = os_svg(os) {
        paint_svg(painter, rect, CornerRadius::same(4), uri, bytes);
        return;
    }
    let bg = os_badge_color(os, &HostSource::Manual);
    painter.rect_filled(rect, CornerRadius::same(4), bg);
    paint_os_symbol(painter, center, os, 0.52);
}

fn paint_svg(
    painter: &Painter,
    rect: Rect,
    corner_radius: CornerRadius,
    uri: &'static str,
    bytes: &'static [u8],
) {
    let image = egui::Image::from_bytes(uri, bytes);
    let target_size = rect.size() * painter.ctx().pixels_per_point() * 2.0;
    if let Ok(egui::load::TexturePoll::Ready { texture }) =
        image.load_for_size(painter.ctx(), target_size)
    {
        let margin = 36.0 / 512.0;
        let shape = egui::epaint::RectShape::filled(rect, corner_radius, Color32::WHITE)
            .with_texture(
                texture.id,
                Rect::from_min_max(pos2(margin, margin), pos2(1.0 - margin, 1.0 - margin)),
            );
        painter.add(shape);
    }
}

fn os_svg(os: OsKind) -> Option<(&'static str, &'static [u8])> {
    match os {
        OsKind::Alma => Some((
            "bytes://os_alma.svg",
            include_bytes!("../../assets/icons/os/alma.svg"),
        )),
        OsKind::Alpine => Some((
            "bytes://os_alpine.svg",
            include_bytes!("../../assets/icons/os/alpine.svg"),
        )),
        OsKind::Arch => Some((
            "bytes://os_archlinux.svg",
            include_bytes!("../../assets/icons/os/archlinux.svg"),
        )),
        OsKind::CentOs => Some((
            "bytes://os_centos.svg",
            include_bytes!("../../assets/icons/os/centos.svg"),
        )),
        OsKind::Debian => Some((
            "bytes://os_debian.svg",
            include_bytes!("../../assets/icons/os/debian.svg"),
        )),
        OsKind::Fedora => Some((
            "bytes://os_fedora.svg",
            include_bytes!("../../assets/icons/os/fedora.svg"),
        )),
        OsKind::Gentoo => Some((
            "bytes://os_gentoo.svg",
            include_bytes!("../../assets/icons/os/gentoo.svg"),
        )),
        OsKind::Kali => Some((
            "bytes://os_kali.svg",
            include_bytes!("../../assets/icons/os/kali.svg"),
        )),
        OsKind::Manjaro => Some((
            "bytes://os_manjaro.svg",
            include_bytes!("../../assets/icons/os/manjaro.svg"),
        )),
        OsKind::Mint => Some((
            "bytes://os_mint.svg",
            include_bytes!("../../assets/icons/os/mint.svg"),
        )),
        OsKind::NixOS => Some((
            "bytes://os_nixos.svg",
            include_bytes!("../../assets/icons/os/nixos.svg"),
        )),
        OsKind::OpenSuse => Some((
            "bytes://os_opensuse.svg",
            include_bytes!("../../assets/icons/os/opensuse.svg"),
        )),
        OsKind::RedHat => Some((
            "bytes://os_redhat.svg",
            include_bytes!("../../assets/icons/os/redhat.svg"),
        )),
        OsKind::Rocky => Some((
            "bytes://os_rocky.svg",
            include_bytes!("../../assets/icons/os/rocky.svg"),
        )),
        _ => None,
    }
}

fn paint_os_symbol(painter: &Painter, c: Pos2, os: OsKind, scale: f32) {
    if let Some((uri, bytes)) = os_svg(os) {
        let icon_size = vec2(22.0 * scale, 22.0 * scale);
        let rect = Rect::from_center_size(c, icon_size);
        let image = egui::Image::from_bytes(uri, bytes);
        if let Ok(egui::load::TexturePoll::Ready { texture }) =
            image.load_for_size(painter.ctx(), icon_size)
        {
            painter.image(
                texture.id,
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        return;
    }

    let fg = Color32::WHITE;
    match os {
        OsKind::Ubuntu => paint_ubuntu(painter, c, fg, scale),
        OsKind::Windows => paint_windows(painter, c, fg, scale),
        OsKind::FreeBsd => {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                "BSD",
                theme::semibold(11.5 * scale),
                fg,
            );
        }
        OsKind::MacOs => {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                "mac",
                theme::semibold(12.0 * scale),
                fg,
            );
        }
        OsKind::Linux => {
            icons::paint(
                painter,
                c,
                fill::LINUX_LOGO,
                22.0 * scale,
                fg,
                IconStyle::Fill,
            );
        }
        OsKind::Unknown => {
            icons::paint(
                painter,
                c,
                fill::HARD_DRIVES,
                20.0 * scale,
                fg,
                IconStyle::Fill,
            );
        }
        _ => {}
    }
}

fn paint_debian_swirl(painter: &Painter, c: Pos2, fg: Color32, scale: f32) {
    let mut pts = Vec::with_capacity(48);
    let steps = 44;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let angle = -0.4 + t * std::f32::consts::TAU * 1.45;
        let r = (1.5 + t * 9.5) * scale;
        pts.push(pos2(
            c.x + r * angle.cos(),
            c.y + r * angle.sin() - 0.5 * scale,
        ));
    }
    painter.add(egui::Shape::line(
        pts,
        Stroke::new((2.0 * scale).max(1.2), fg),
    ));
}

fn paint_ubuntu(painter: &Painter, c: Pos2, fg: Color32, scale: f32) {
    painter.circle_stroke(c, 7.5 * scale, Stroke::new((2.2 * scale).max(1.2), fg));
    for k in 0..3 {
        let a = (k as f32) * std::f32::consts::TAU / 3.0 - std::f32::consts::FRAC_PI_2;
        let p = c + vec2(a.cos(), a.sin()) * (9.0 * scale);
        painter.circle_filled(p, (2.5 * scale).max(1.3), fg);
    }
}

fn paint_arch(painter: &Painter, c: Pos2, fg: Color32, scale: f32) {
    let s = Stroke::new((2.0 * scale).max(1.2), fg);
    let top = pos2(c.x, c.y - 10.0 * scale);
    let bl = pos2(c.x - 9.0 * scale, c.y + 9.0 * scale);
    let br = pos2(c.x + 9.0 * scale, c.y + 9.0 * scale);
    painter.line_segment([top, bl], s);
    painter.line_segment([top, br], s);
    painter.line_segment(
        [
            pos2(c.x - 5.0 * scale, c.y + 3.0 * scale),
            pos2(c.x + 5.0 * scale, c.y + 3.0 * scale),
        ],
        s,
    );
}

fn paint_nixos(painter: &Painter, c: Pos2, fg: Color32, scale: f32) {
    let s = Stroke::new((1.8 * scale).max(1.1), fg);
    for k in 0..6 {
        let a = (k as f32) * std::f32::consts::FRAC_PI_3;
        let dir = vec2(a.cos(), a.sin());
        painter.line_segment([c + dir * (2.5 * scale), c + dir * (10.0 * scale)], s);
    }
}

fn paint_alpine(painter: &Painter, c: Pos2, fg: Color32, scale: f32) {
    let s = Stroke::new((2.0 * scale).max(1.2), fg);
    painter.line_segment(
        [
            pos2(c.x - 10.0 * scale, c.y + 6.0 * scale),
            pos2(c.x - 2.0 * scale, c.y - 6.0 * scale),
        ],
        s,
    );
    painter.line_segment(
        [
            pos2(c.x - 2.0 * scale, c.y - 6.0 * scale),
            pos2(c.x + 4.0 * scale, c.y + 6.0 * scale),
        ],
        s,
    );
    painter.line_segment(
        [
            pos2(c.x + 1.0 * scale, c.y + 1.0 * scale),
            pos2(c.x + 5.0 * scale, c.y - 4.0 * scale),
        ],
        s,
    );
    painter.line_segment(
        [
            pos2(c.x + 5.0 * scale, c.y - 4.0 * scale),
            pos2(c.x + 10.0 * scale, c.y + 6.0 * scale),
        ],
        s,
    );
}

fn paint_windows(painter: &Painter, c: Pos2, fg: Color32, scale: f32) {
    let gap = 1.5 * scale;
    let sz = 7.0 * scale;
    for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let x0 = if dx < 0.0 { c.x - gap - sz } else { c.x + gap };
        let y0 = if dy < 0.0 { c.y - gap - sz } else { c.y + gap };
        painter.rect_filled(Rect::from_min_size(pos2(x0, y0), vec2(sz, sz)), 1.0, fg);
    }
}
