//! The keys a recording presses, shown as they're pressed: a dark pill at the foot of each frame, as KeyCastr shows
//! them on a screencast, so a viewer sees `⌘K` and not only the palette opening.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use ab_glyph::{Font as _, FontVec, PxScale, ScaleFont as _};
use image::RgbaImage;

/// How long the keys stay after the last one, before they fade.
const LINGER: Duration = Duration::from_millis(1400);
/// How long they take to fade.
const FADE: Duration = Duration::from_millis(300);

/// What the pill shows, and when it last changed.
#[derive(Default)]
pub(super) struct Caption {
    text: String,
    last: Option<Instant>,
    /// Whether the last thing added was typed text, which runs on without a space.
    typing: bool,
}

impl Caption {
    /// Adds a keystroke written as GPUI writes them, `cmd-k`, as macOS shows it, `⌘K`.
    pub(super) fn key(&mut self, keystroke: &str) {
        self.add(&label(keystroke), false);
    }

    /// Adds a character typed.
    pub(super) fn typed(&mut self, character: char) {
        self.add(&character.to_string(), true);
    }

    fn add(&mut self, text: &str, typing: bool) {
        let now = Instant::now();
        let fresh = self.last.is_some_and(|last| now - last < LINGER);
        if !fresh {
            self.text.clear();
        } else if !(typing && self.typing) {
            self.text.push_str("  ");
        }
        self.text.push_str(text);
        self.last = Some(now);
        self.typing = typing;
    }

    /// The text to show now and how opaque it is, or nothing once it has faded.
    fn showing(&self, now: Instant) -> Option<(&str, f32)> {
        let age = now.checked_duration_since(self.last?)?;
        let opacity = if age < LINGER {
            1.
        } else if age < LINGER + FADE {
            1. - (age - LINGER).as_secs_f32() / FADE.as_secs_f32()
        } else {
            return None;
        };
        (!self.text.trim().is_empty()).then_some((self.text.as_str(), opacity))
    }

    /// Draws the pill onto a frame of a window `width` by `height` points, at `scale` pixels a point.
    pub(super) fn draw(&self, image: &mut RgbaImage, width: f32, height: f32, scale: f32) {
        let Some((text, opacity)) = self.showing(Instant::now()) else {
            return;
        };
        let Some(fonts) = fonts() else { return };
        draw(image, fonts, text, opacity, width, height, scale);
    }
}

/// How macOS writes a keystroke: its modifiers as symbols, in the order the menus put them, then the key.
pub(super) fn label(keystroke: &str) -> String {
    let mut parts: Vec<&str> = keystroke.split('-').collect();
    // `cmd--` is Command and the minus key.
    let key = if keystroke.ends_with("--") {
        parts.truncate(parts.len().saturating_sub(2));
        "-"
    } else {
        parts.pop().unwrap_or_default()
    };
    let has = |names: &[&str]| parts.iter().any(|part| names.contains(part));
    let mut label = String::new();
    for (names, symbol) in [
        (&["ctrl", "control"][..], '⌃'),
        (&["alt", "option"], '⌥'),
        (&["shift"], '⇧'),
        (&["cmd", "super", "win", "platform"], '⌘'),
    ] {
        if has(names) {
            label.push(symbol);
        }
    }
    let modified = !label.is_empty();
    label.push_str(&match key {
        "enter" => "↩".into(),
        "escape" => "esc".into(),
        "tab" => "⇥".into(),
        "backspace" => "⌫".into(),
        "delete" => "⌦".into(),
        "space" => if modified { "Space" } else { "␣" }.into(),
        "up" => "↑".into(),
        "down" => "↓".into(),
        "left" => "←".into(),
        "right" => "→".into(),
        "home" => "↖".into(),
        "end" => "↘".into(),
        "pageup" => "⇞".into(),
        "pagedown" => "⇟".into(),
        key if key.len() > 1 && key.starts_with('f') && key[1..].parse::<u8>().is_ok() => {
            key.to_uppercase()
        }
        // Held with a modifier, a letter is shown as it's printed on the key, as the menus show it.
        key if modified => key.to_uppercase(),
        key => key.into(),
    });
    label
}

struct Fonts {
    text: FontVec,
    /// For the symbols San Francisco hasn't got, such as ↩ and ⇥.
    symbols: Option<FontVec>,
}

/// macOS's own fonts, read once: San Francisco, and Apple Symbols beside it.
fn fonts() -> Option<&'static Fonts> {
    static FONTS: OnceLock<Option<Fonts>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            let read = |path: &str| {
                std::fs::read(path)
                    .ok()
                    .and_then(|bytes| FontVec::try_from_vec(bytes).ok())
            };
            let text = read("/System/Library/Fonts/SFNS.ttf")
                .or_else(|| read("/System/Library/Fonts/Helvetica.ttc"));
            if text.is_none() {
                tracing::warn!("driver: no font to show the keys in, so recordings won't");
            }
            Some(Fonts {
                text: text?,
                symbols: read("/System/Library/Fonts/Apple Symbols.ttf"),
            })
        })
        .as_ref()
}

fn draw(
    image: &mut RgbaImage,
    fonts: &Fonts,
    text: &str,
    opacity: f32,
    width: f32,
    height: f32,
    scale: f32,
) {
    // A size that suits the window, larger in a larger one.
    let size = (height * 0.04).clamp(13., 22.);
    let (pad_x, pad_y, radius) = (size * 0.75, size * 0.45, size * 0.6);
    let px_scale = PxScale::from(size * scale);
    let font_for = |c: char| {
        if fonts.text.glyph_id(c).0 != 0 {
            &fonts.text
        } else {
            fonts
                .symbols
                .as_ref()
                .filter(|symbols| symbols.glyph_id(c).0 != 0)
                .unwrap_or(&fonts.text)
        }
    };
    let advance = |c: char| {
        let font = font_for(c).as_scaled(px_scale);
        font.h_advance(font.glyph_id(c))
    };
    // When there's more than fits, the oldest keys go first.
    let room = (width * 0.9 - pad_x * 2.) * scale;
    let mut chars: Vec<char> = text.chars().collect();
    let mut wide: f32 = chars.iter().map(|&c| advance(c)).sum();
    if wide > room {
        let ellipsis = advance('…');
        while wide + ellipsis > room && !chars.is_empty() {
            wide -= advance(chars.remove(0));
        }
        chars.insert(0, '…');
        wide += ellipsis;
    }
    let pill_w = wide + pad_x * 2. * scale;
    let pill_h = (size * 1.25 + pad_y * 2.) * scale;
    let left = (width * scale - pill_w) / 2.;
    let top = (height - size * 1.4) * scale - pill_h;
    fill_rounded(
        image,
        (left, top, pill_w, pill_h),
        radius * scale,
        [24, 24, 24],
        0.82 * opacity,
    );
    let text_font = fonts.text.as_scaled(px_scale);
    let baseline = top + pill_h / 2. + (text_font.ascent() + text_font.descent()) / 2.;
    let mut x = left + pad_x * scale;
    for c in chars {
        let font = font_for(c);
        let scaled = font.as_scaled(px_scale);
        let glyph = scaled
            .glyph_id(c)
            .with_scale_and_position(px_scale, ab_glyph::point(x, baseline));
        x += scaled.h_advance(scaled.glyph_id(c));
        let Some(outline) = font.outline_glyph(glyph) else {
            continue;
        };
        let bounds = outline.px_bounds();
        outline.draw(|gx, gy, coverage| {
            let (px, py) = (
                bounds.min.x as i64 + gx as i64,
                bounds.min.y as i64 + gy as i64,
            );
            blend(image, px, py, [255, 255, 255], coverage * opacity);
        });
    }
}

/// Fills a rectangle with rounded corners, smoothing its edge.
fn fill_rounded(
    image: &mut RgbaImage,
    (left, top, width, height): (f32, f32, f32, f32),
    radius: f32,
    color: [u8; 3],
    opacity: f32,
) {
    let (cx, cy) = (left + width / 2., top + height / 2.);
    let (half_w, half_h) = (width / 2. - radius, height / 2. - radius);
    for py in top.floor() as i64..(top + height).ceil() as i64 {
        for px in left.floor() as i64..(left + width).ceil() as i64 {
            // How far the pixel's centre is outside the shape: negative inside.
            let dx = ((px as f32 + 0.5 - cx).abs() - half_w).max(0.);
            let dy = ((py as f32 + 0.5 - cy).abs() - half_h).max(0.);
            let outside = (dx * dx + dy * dy).sqrt() - radius;
            let coverage = (0.5 - outside).clamp(0., 1.);
            if coverage > 0. {
                blend(image, px, py, color, coverage * opacity);
            }
        }
    }
}

fn blend(image: &mut RgbaImage, x: i64, y: i64, color: [u8; 3], alpha: f32) {
    if x < 0 || y < 0 || x >= image.width() as i64 || y >= image.height() as i64 || alpha <= 0. {
        return;
    }
    let pixel = image.get_pixel_mut(x as u32, y as u32);
    let alpha = alpha.min(1.);
    for channel in 0..3 {
        let under = pixel[channel] as f32;
        pixel[channel] = (under + (color[channel] as f32 - under) * alpha).round() as u8;
    }
    pixel[3] = 255;
}

#[cfg(test)]
mod tests {
    use super::{Caption, RgbaImage, label};

    #[test]
    fn a_keystroke_is_written_as_macos_writes_it() {
        assert_eq!(label("cmd-k"), "⌘K");
        assert_eq!(label("cmd-shift-p"), "⇧⌘P");
        assert_eq!(label("ctrl-alt-cmd-f"), "⌃⌥⌘F");
        assert_eq!(label("enter"), "↩");
        assert_eq!(label("j"), "j");
        assert_eq!(label("cmd--"), "⌘-");
        assert_eq!(label("f5"), "F5");
        assert_eq!(label("cmd-space"), "⌘Space");
    }

    #[test]
    fn typed_text_runs_on_and_keys_are_spaced() {
        let mut caption = Caption::default();
        caption.key("cmd-k");
        for c in "inbox".chars() {
            caption.typed(c);
        }
        caption.key("enter");
        assert_eq!(caption.text, "⌘K  inbox  ↩");
    }

    #[test]
    fn the_pill_is_drawn_at_the_foot_of_the_frame() {
        let mut image = RgbaImage::from_pixel(840, 520, image::Rgba([240, 240, 240, 255]));
        let mut caption = Caption::default();
        caption.key("cmd-k");
        caption.draw(&mut image, 420., 260., 2.);
        // The middle of the foot is dark, and the top of the frame is left alone.
        let foot = image.get_pixel(420, 432)[0];
        assert!(foot < 100, "{foot}");
        assert_eq!(image.get_pixel(420, 20)[0], 240);
    }

    #[test]
    fn a_long_run_of_keys_keeps_the_newest() {
        let mut image = RgbaImage::from_pixel(400, 200, image::Rgba([240, 240, 240, 255]));
        let mut caption = Caption::default();
        for c in "a long sentence typed into a very small window".chars() {
            caption.typed(c);
        }
        caption.draw(&mut image, 200., 100., 2.);
    }
}
