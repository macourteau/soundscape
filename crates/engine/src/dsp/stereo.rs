use std::f32::consts::FRAC_PI_4;

/// Turns two independent signals into the two sides of a sound of some width.
///
/// Returns the shares of the near and the far signal on each side. At width 0 both sides are the
/// same, at 1 they are independent, and the power is the same at any width.
pub(crate) fn spread(width: f32) -> [f32; 2] {
    let (far, near) = (FRAC_PI_4 * (1.0 - width)).sin_cos();
    [near, far]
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
