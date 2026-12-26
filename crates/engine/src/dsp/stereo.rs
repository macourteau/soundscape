use std::f32::consts::FRAC_PI_4;

/// Well below this frequency both sides are the same, as they are for any distant sound.
const COMMON: f32 = 250.0;

/// Level of the side tone against the centre tone, at width 1 and far above [`COMMON`].
///
/// More is wider, but a single high note then wanders further. At 1 its upper partials would leave
/// one ear altogether from time to time. At this level that ear keeps an eighth of what the other
/// one gets.
const SIDE: f32 = 0.78;

/// The width of a sound at one of its frequencies. It gets narrower towards the bass.
pub(crate) fn width_at(hertz: f32, width: f32) -> f32 {
    width * hertz / (hertz + COMMON)
}

/// Turns two independent signals into the two sides of a sound of some width.
///
/// Returns the shares of the near and the far signal on each side. At width 0 both sides are the
/// same, at 1 they are independent, and the power is the same at any width.
pub(crate) fn spread(width: f32) -> [f32; 2] {
    let (far, near) = (FRAC_PI_4 * (1.0 - width)).sin_cos();
    [near, far]
}

/// The level of the side tone of a partial of some width, next to its centre tone.
pub(crate) fn side(width: f32) -> f32 {
    SIDE * width
}

/// The gains of the two tones that make up a partial of some width: one in the centre, the same on
/// both sides, and one added on the left and taken away on the right.
///
/// On a single speaker the side tone vanishes and the centre tone stays, so that nothing can cancel
/// there, whatever the frequencies of the two. The power is the same at any width.
pub(crate) fn centre_and_side(width: f32) -> [f32; 2] {
    let side = side(width);
    let centre = (1.0 + side * side).sqrt().recip();
    [centre, side * centre]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_goes_from_the_same_on_both_sides_to_separate() {
        let [near, far] = spread(0.0);
        assert!((near - far).abs() < 1e-6);
        assert_eq!(spread(1.0), [1.0, 0.0]);
        let [near, far] = spread(0.4);
        assert!((near * near + far * far - 1.0).abs() < 1e-6);
    }
}
