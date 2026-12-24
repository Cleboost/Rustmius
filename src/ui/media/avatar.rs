//! Centralized GitHub avatar loader with shared HTTP client, Tokio handle,
//! username validation, response size cap, and retryable error tracking.

use egui::{Align2, Color32, CornerRadius, FontId, Rect, Ui};
use std::sync::OnceLock;
use std::time::Duration;

const AVATAR_TIMEOUT: Duration = Duration::from_secs(5);
const AVATAR_MAX_BYTES: usize = 512 * 1024;
const AVATAR_RETRY_COOLDOWN_SECS: f64 = 30.0;
const MAX_GITHUB_USERNAME_LEN: usize = 39;
const RUNTIME_HANDLE_KEY: &str = "gh_avatar_tokio_handle";
const FALLBACK_BG: Color32 = Color32::from_rgb(0x2E, 0x3A, 0x52);

#[derive(Clone)]
enum AvatarState {
    Loading,
    Ready(egui::TextureHandle),
    Failed(f64),
}

fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(AVATAR_TIMEOUT)
            .build()
            .unwrap_or_else(|err| {
                tracing::warn!("Failed to build GitHub avatar HTTP client: {err}");
                reqwest::Client::new()
            })
    })
}

/// Store the application's shared Tokio runtime handle in egui context data
/// so avatar fetches reuse it instead of spawning a new runtime per fetch.
pub fn store_runtime_handle(ctx: &egui::Context, handle: tokio::runtime::Handle) {
    let key = egui::Id::unique(RUNTIME_HANDLE_KEY);
    ctx.data_mut(|d| d.insert_temp(key, handle));
}

fn get_runtime_handle(ctx: &egui::Context) -> Option<tokio::runtime::Handle> {
    let key = egui::Id::unique(RUNTIME_HANDLE_KEY);
    ctx.data(|d| d.get_temp(key))
}

/// Validate and normalize a GitHub username according to GitHub's rules:
/// `[A-Za-z0-9-]`, max 39 chars, no leading/trailing `-`, no consecutive `--`,
/// after trimming surrounding whitespace and leading `@`.
pub fn sanitize_github_username_str(username: &str) -> Option<&str> {
    let cleaned = username.trim().trim_start_matches('@');
    if cleaned.is_empty() || cleaned.len() > MAX_GITHUB_USERNAME_LEN {
        return None;
    }
    if cleaned.starts_with('-') || cleaned.ends_with('-') || cleaned.contains("--") {
        return None;
    }
    if !cleaned
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return None;
    }
    Some(cleaned)
}

#[cfg(test)]
pub fn sanitize_github_username(username: &str) -> Option<String> {
    sanitize_github_username_str(username).map(str::to_owned)
}

/// Paint the initials fallback badge when an avatar is unavailable or loading.
pub fn paint_avatar_fallback(
    ui: &Ui,
    rect: Rect,
    corner_radius: CornerRadius,
    fallback_label: &str,
    fallback_font: FontId,
) {
    ui.painter().rect_filled(rect, corner_radius, FALLBACK_BG);
    let mut buf = [0u8; 4];
    let initial = fallback_label
        .chars()
        .next()
        .map(|c| c.to_ascii_uppercase().encode_utf8(&mut buf) as &str)
        .unwrap_or("?");
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        initial,
        fallback_font,
        Color32::WHITE,
    );
}

/// Paint either a GitHub avatar (when `github_username` is `Some`) or the initials fallback.
pub fn paint_avatar(
    ui: &Ui,
    rect: Rect,
    corner_radius: CornerRadius,
    github_username: Option<&str>,
    fallback_label: &str,
    fallback_font: FontId,
) {
    if let Some(gh) = github_username {
        paint_github_avatar(ui, rect, corner_radius, gh, fallback_label, fallback_font);
    } else {
        paint_avatar_fallback(ui, rect, corner_radius, fallback_label, fallback_font);
    }
}

/// Paint a GitHub avatar into `rect`, kicking off an async fetch via the shared
/// Tokio handle if needed, or painting the initials fallback while loading,
/// when the username is invalid, or during the post-failure retry cooldown.
pub fn paint_github_avatar(
    ui: &Ui,
    rect: Rect,
    corner_radius: CornerRadius,
    username: &str,
    fallback_label: &str,
    fallback_font: FontId,
) {
    let Some(clean_name) = sanitize_github_username_str(username) else {
        paint_avatar_fallback(ui, rect, corner_radius, fallback_label, fallback_font);
        return;
    };

    let ctx = ui.ctx();
    let avatar_key = egui::Id::unique(("gh_avatar_tex", clean_name));
    let state: Option<AvatarState> = ctx.data(|d| d.get_temp(avatar_key));
    let now = ctx.input(|i| i.time);

    match state {
        Some(AvatarState::Ready(tex)) => {
            egui::Image::new(&tex)
                .fit_to_exact_size(rect.size())
                .corner_radius(corner_radius)
                .paint_at(ui, rect);
        }
        Some(AvatarState::Loading) => {
            paint_avatar_fallback(ui, rect, corner_radius, fallback_label, fallback_font);
        }
        Some(AvatarState::Failed(failed_at)) if now - failed_at < AVATAR_RETRY_COOLDOWN_SECS => {
            paint_avatar_fallback(ui, rect, corner_radius, fallback_label, fallback_font);
        }
        None | Some(AvatarState::Failed(_)) => {
            if let Some(handle) = get_runtime_handle(ctx) {
                ctx.data_mut(|d| {
                    d.insert_temp(avatar_key, AvatarState::Loading);
                });
                let ctx_bg = ctx.clone();
                let clean_owned = clean_name.to_owned();
                handle.spawn(async move {
                    let url = crate::core::multiplayer::github_avatar_url(&clean_owned);
                    let tex = fetch_and_decode_avatar(&url).await.map(|color_img| {
                        ctx_bg.load_texture(
                            format!("gh_avatar_{clean_owned}"),
                            color_img,
                            egui::TextureOptions::LINEAR,
                        )
                    });
                    match tex {
                        Some(tex) => {
                            ctx_bg.data_mut(|d| {
                                d.insert_temp(avatar_key, AvatarState::Ready(tex));
                            });
                        }
                        None => {
                            let failed_at = ctx_bg.input(|i| i.time);
                            ctx_bg.data_mut(|d| {
                                d.insert_temp(avatar_key, AvatarState::Failed(failed_at));
                            });
                        }
                    }
                    ctx_bg.request_repaint();
                });
            }
            paint_avatar_fallback(ui, rect, corner_radius, fallback_label, fallback_font);
        }
    }
}

async fn fetch_avatar_bytes(url: &str) -> Option<Vec<u8>> {
    let mut resp = http_client().get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    if let Some(len) = resp.content_length()
        && len > AVATAR_MAX_BYTES as u64
    {
        return None;
    }
    let initial_cap = resp
        .content_length()
        .map(|l| (l as usize).min(AVATAR_MAX_BYTES))
        .unwrap_or(0);
    let mut buf = Vec::with_capacity(initial_cap);
    while let Some(chunk) = resp.chunk().await.ok()? {
        if buf.len().saturating_add(chunk.len()) > AVATAR_MAX_BYTES {
            return None;
        }
        buf.extend_from_slice(&chunk);
    }
    if buf.is_empty() {
        return None;
    }
    Some(buf)
}

async fn fetch_and_decode_avatar(url: &str) -> Option<egui::ColorImage> {
    let bytes = fetch_avatar_bytes(url).await?;
    tokio::task::spawn_blocking(move || {
        let img = image::load_from_memory(&bytes).ok()?;
        let rgba = img.to_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        Some(egui::ColorImage::from_rgba_unmultiplied(
            size,
            rgba.as_raw(),
        ))
    })
    .await
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::sanitize_github_username;

    #[test]
    fn accepts_valid_usernames_and_strips_prefix_and_whitespace() {
        assert_eq!(sanitize_github_username("octocat"), Some("octocat".into()));
        assert_eq!(
            sanitize_github_username("  @Cleboost-123  "),
            Some("Cleboost-123".into())
        );
        assert_eq!(sanitize_github_username("a"), Some("a".into()));
        assert_eq!(sanitize_github_username("a-b-c"), Some("a-b-c".into()));
        let max = "a".repeat(39);
        assert_eq!(sanitize_github_username(&max), Some(max));
    }

    #[test]
    fn rejects_invalid_usernames() {
        assert_eq!(sanitize_github_username(""), None);
        assert_eq!(sanitize_github_username("   "), None);
        assert_eq!(sanitize_github_username("@"), None);
        assert_eq!(sanitize_github_username("-octocat"), None);
        assert_eq!(sanitize_github_username("octocat-"), None);
        assert_eq!(sanitize_github_username("octo--cat"), None);
        assert_eq!(sanitize_github_username("octo cat"), None);
        assert_eq!(sanitize_github_username("octo/cat"), None);
        assert_eq!(sanitize_github_username("octo.cat"), None);
        assert_eq!(sanitize_github_username("octo?x=1"), None);
        assert_eq!(sanitize_github_username("octo_cat"), None);
        assert_eq!(sanitize_github_username(&"a".repeat(40)), None);
        assert_eq!(sanitize_github_username(" @ octocat"), None);
    }
}
