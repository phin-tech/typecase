//! How a tour looks: the dimming, the ring round what a step points at, the card, and its type. A colour left
//! unset is the theme's, so a tour follows light and dark as the rest of the window does.

use gpui_kit::*;

/// The way the ring, the card's edge and its buttons are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    /// Straight lines, gpui-kit's buttons.
    #[default]
    Plain,
    /// Drawn by hand with a marker: a wobbly box round the target and the card, an arrow from one to the other,
    /// and buttons boxed the same way.
    HandDrawn,
    /// A highlighter pen: a see-through swipe of colour over what a step points at (round a tall one, a thick
    /// line), with the hand-drawn card, its Next swiped the same way, and an arrow in ink.
    Highlighter,
}

/// How a [`Tour`](super::Tour) looks. `TourStyle::default()` is plain and takes its colours from the theme;
/// [`TourStyle::hand_drawn`] is the hand-drawn look. Each setting can be changed from either.
#[derive(Clone, Debug, PartialEq)]
pub struct TourStyle {
    pub(super) look: Look,
    pub(super) dim: Hsla,
    pub(super) ring: Option<Hsla>,
    pub(super) ring_width: Pixels,
    pub(super) ring_radius: Pixels,
    pub(super) gap: Pixels,
    pub(super) arrow: bool,
    pub(super) card_width: Pixels,
    pub(super) card_background: Option<Hsla>,
    pub(super) card_foreground: Option<Hsla>,
    pub(super) card_muted: Option<Hsla>,
    pub(super) card_border: Option<Hsla>,
    pub(super) card_radius: Pixels,
    pub(super) accent: Option<Hsla>,
    pub(super) highlight: Hsla,
    pub(super) font: Option<SharedString>,
    pub(super) aside_inset: Point<Pixels>,
}

impl Default for TourStyle {
    fn default() -> Self {
        Self {
            look: Look::Plain,
            dim: hsla(0., 0., 0., 0.55),
            ring: None,
            ring_width: px(2.),
            ring_radius: px(6.),
            gap: px(10.),
            arrow: false,
            card_width: px(320.),
            card_background: None,
            card_foreground: None,
            card_muted: None,
            card_border: None,
            card_radius: px(8.),
            accent: None,
            highlight: hsla(54. / 360., 1., 0.55, 1.),
            font: None,
            aside_inset: point(px(24.), px(24.)),
        }
    }
}

impl TourStyle {
    /// Drawn by hand: a marker's orange-red, an arrow from the card to what it's about, and Noteworthy, a
    /// handwriting face macOS has. Elsewhere, or with [`TourStyle::font`] naming another, it's that face.
    pub fn hand_drawn() -> Self {
        Self {
            look: Look::HandDrawn,
            dim: hsla(30. / 360., 0.15, 0.08, 0.5),
            ring: Some(hsla(12. / 360., 0.85, 0.52, 1.)),
            ring_width: px(2.5),
            gap: px(44.),
            arrow: true,
            card_radius: px(2.),
            font: Some("Noteworthy".into()),
            ..Self::default()
        }
    }

    /// A highlighter pen in yellow, with the hand-drawn card and Noteworthy. [`TourStyle::highlight`] chooses the
    /// pen's colour.
    pub fn highlighter() -> Self {
        Self {
            look: Look::Highlighter,
            dim: hsla(30. / 360., 0.15, 0.08, 0.4),
            ..Self::hand_drawn()
        }
    }

    /// The highlighter's colour, yellow unless this says otherwise. A solid colour is made see-through, as a
    /// pen's ink is; one with its own alpha keeps it.
    pub fn highlight(mut self, color: impl Into<Hsla>) -> Self {
        self.highlight = color.into();
        self
    }

    /// The highlighter's colour as it's drawn: see-through.
    pub(super) fn highlight_ink(&self) -> Hsla {
        let color = self.highlight;
        if color.a >= 1. {
            color.opacity(0.42)
        } else {
            color
        }
    }

    pub fn look(mut self, look: Look) -> Self {
        self.look = look;
        self
    }

    /// What covers the rest of the window: black at 55% unless this says otherwise.
    pub fn dim(mut self, color: impl Into<Hsla>) -> Self {
        self.dim = color.into();
        self
    }

    /// The ring round what a step points at, and in the hand-drawn look, the arrow and the Next button: the
    /// theme's ring colour unless this says otherwise.
    pub fn ring(mut self, color: impl Into<Hsla>) -> Self {
        self.ring = Some(color.into());
        self
    }

    pub fn ring_width(mut self, width: Pixels) -> Self {
        self.ring_width = width;
        self
    }

    /// How round the plain ring's corners are.
    pub fn ring_radius(mut self, radius: Pixels) -> Self {
        self.ring_radius = radius;
        self
    }

    /// How far the card is from what it's about: room for the arrow in the hand-drawn look.
    pub fn gap(mut self, gap: Pixels) -> Self {
        self.gap = gap;
        self
    }

    /// Whether an arrow is drawn from the card to what it's about. On in the hand-drawn look.
    pub fn arrow(mut self, arrow: bool) -> Self {
        self.arrow = arrow;
        self
    }

    pub fn card_width(mut self, width: Pixels) -> Self {
        self.card_width = width;
        self
    }

    /// The card's colour: the theme's popover colour unless this says otherwise.
    pub fn card_background(mut self, color: impl Into<Hsla>) -> Self {
        self.card_background = Some(color.into());
        self
    }

    /// The card's text: the theme's popover text colour unless this says otherwise.
    pub fn card_foreground(mut self, color: impl Into<Hsla>) -> Self {
        self.card_foreground = Some(color.into());
        self
    }

    /// The card's quieter text, `2 of 5`: the theme's muted text colour unless this says otherwise.
    pub fn card_muted(mut self, color: impl Into<Hsla>) -> Self {
        self.card_muted = Some(color.into());
        self
    }

    /// The card's edge: the theme's border colour unless this says otherwise.
    pub fn card_border(mut self, color: impl Into<Hsla>) -> Self {
        self.card_border = Some(color.into());
        self
    }

    pub fn card_radius(mut self, radius: Pixels) -> Self {
        self.card_radius = radius;
        self
    }

    /// The plain card's Next button, with its label in the card's colour: the theme's primary colour, with its
    /// own text colour, unless this says otherwise. The hand-drawn Next is in the ring's colour.
    pub fn accent(mut self, color: impl Into<Hsla>) -> Self {
        self.accent = Some(color.into());
        self
    }

    /// The card's type face: the window's unless this says otherwise.
    pub fn font(mut self, family: impl Into<SharedString>) -> Self {
        self.font = Some(family.into());
        self
    }

    /// How far a step aside's card is from the window's bottom right corner, across and up: 24px each unless this
    /// says otherwise. Raise it over a form's buttons, so the card doesn't hide them.
    pub fn aside_inset(mut self, right: Pixels, bottom: Pixels) -> Self {
        self.aside_inset = point(right, bottom);
        self
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::hsla;

    use super::TourStyle;

    #[test]
    fn a_solid_highlight_is_made_see_through_and_one_with_alpha_keeps_it() {
        let solid = TourStyle::highlighter().highlight(hsla(0.9, 0.8, 0.6, 1.));
        assert!((solid.highlight_ink().a - 0.42).abs() < 0.001);
        let own = TourStyle::highlighter().highlight(hsla(0.9, 0.8, 0.6, 0.2));
        assert_eq!(own.highlight_ink().a, 0.2);
    }
}
