//! Lines that look drawn by hand, for the hand-drawn look: a box gone round twice with a marker, never quite on
//! the same line, and a curved arrow. Each wobbles the same way every frame for the same seed, so a step's drawing
//! holds still while it shows.

use gpui_kit::*;

/// A small, steady source of wobble: the same seed gives the same lines.
struct Wobble(u64);

impl Wobble {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    /// Between -1 and 1.
    fn next(&mut self) -> f32 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let bits = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40;
        (bits as f32 / (1u64 << 24) as f32) * 2. - 1.
    }

    fn by(&mut self, amount: f32) -> Pixels {
        px(self.next() * amount)
    }
}

/// A line from `from` to `to` that bows a little, as a hand's does, ending a little past where it should.
fn stroke(
    path: &mut PathBuilder,
    from: Point<Pixels>,
    to: Point<Pixels>,
    wobble: &mut Wobble,
    amount: f32,
) {
    let start = point(from.x + wobble.by(amount), from.y + wobble.by(amount));
    let end = point(to.x + wobble.by(amount), to.y + wobble.by(amount));
    let along = point(end.x - start.x, end.y - start.y);
    let length = (f32::from(along.x).powi(2) + f32::from(along.y).powi(2))
        .sqrt()
        .max(1.);
    // Square to the line, so the bow is sideways whichever way it runs.
    let across = point(-along.y / length, along.x / length);
    let bow = wobble.next() * amount.max(length * 0.012);
    let control = point(
        (start.x + end.x) / 2. + across.x * bow,
        (start.y + end.y) / 2. + across.y * bow,
    );
    path.move_to(start);
    path.curve_to(end, control);
}

/// `bounds` boxed by hand: each side drawn twice, a little off each time.
pub fn paint_box(
    bounds: Bounds<Pixels>,
    color: Hsla,
    width: Pixels,
    seed: u64,
    window: &mut Window,
) {
    let mut wobble = Wobble::new(seed);
    let mut path = PathBuilder::stroke(width);
    let corners = [
        bounds.origin,
        bounds.top_right(),
        bounds.bottom_right(),
        bounds.bottom_left(),
    ];
    for _ in 0..2 {
        for side in 0..4 {
            stroke(
                &mut path,
                corners[side],
                corners[(side + 1) % 4],
                &mut wobble,
                1.6,
            );
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// An arrow from `from` to `to`, curving to one side, with a head of two strokes.
pub fn paint_arrow(
    from: Point<Pixels>,
    to: Point<Pixels>,
    color: Hsla,
    width: Pixels,
    seed: u64,
    window: &mut Window,
) {
    let mut wobble = Wobble::new(seed);
    let along = point(to.x - from.x, to.y - from.y);
    let length = (f32::from(along.x).powi(2) + f32::from(along.y).powi(2)).sqrt();
    if length < 8. {
        return;
    }
    let across = point(-along.y / length, along.x / length);
    let bend = length * 0.22 * if wobble.next() < 0. { -1. } else { 1. };
    let control = point(
        (from.x + to.x) / 2. + across.x * bend,
        (from.y + to.y) / 2. + across.y * bend,
    );
    let mut path = PathBuilder::stroke(width);
    path.move_to(from);
    path.curve_to(to, control);

    // The head points the way the curve arrives: from its control point to its end.
    let (dx, dy) = (f32::from(to.x - control.x), f32::from(to.y - control.y));
    let angle = dy.atan2(dx);
    let head = 11.;
    for side in [-1., 1.] {
        let spread = angle + std::f32::consts::PI - side * 0.45 + wobble.next() * 0.08;
        let tip = point(
            to.x + px(spread.cos() * head),
            to.y + px(spread.sin() * head),
        );
        stroke(&mut path, to, tip, &mut wobble, 0.6);
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// A highlighter's swipe over `bounds`: a band of see-through colour, a little past each end, its edges not quite
/// straight and its ends cut slanted, as a chisel tip leaves them. Round something taller than a line, the pen goes
/// round it instead, in a thick line, so what's in it can still be read.
pub fn paint_highlight(bounds: Bounds<Pixels>, color: Hsla, seed: u64, window: &mut Window) {
    if bounds.size.height > px(56.) {
        paint_box(bounds.dilate(px(4.)), color, px(10.), seed, window);
        return;
    }
    let mut wobble = Wobble::new(seed);
    let (left, right) = (bounds.left() - px(6.), bounds.right() + px(6.));
    let (top, bottom) = (bounds.top() - px(2.), bounds.bottom() + px(2.));
    // The pen drifts up a little across the line.
    let drift = px(2.5);
    let across = |at: f32| left + (right - left) * at;
    let mut points = vec![point(left + px(4.), top + drift + wobble.by(1.))];
    for at in [0.25, 0.5, 0.75] {
        points.push(point(across(at), top + drift * (1. - at) + wobble.by(1.2)));
    }
    points.push(point(right, top + wobble.by(1.)));
    points.push(point(right - px(4.), bottom + wobble.by(1.)));
    for at in [0.75, 0.5, 0.25] {
        points.push(point(
            across(at),
            bottom + drift * (1. - at) + wobble.by(1.2),
        ));
    }
    points.push(point(left, bottom + drift + wobble.by(1.)));
    let mut path = PathBuilder::fill();
    path.add_polygon(&points, true);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

#[cfg(test)]
mod tests {
    use super::Wobble;

    #[test]
    fn the_same_seed_wobbles_the_same_way() {
        let (mut a, mut b) = (Wobble::new(3), Wobble::new(3));
        let first: Vec<f32> = (0..16).map(|_| a.next()).collect();
        let again: Vec<f32> = (0..16).map(|_| b.next()).collect();
        assert_eq!(first, again);
        assert!(first.iter().all(|n| (-1. ..=1.).contains(n)));
        assert_ne!(
            first,
            (0..16).map(|_| Wobble::new(4).next()).collect::<Vec<_>>()
        );
    }
}
