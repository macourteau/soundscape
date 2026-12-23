use crate::chance::mix;

/// Two independent samples of white noise, evenly distributed from -1 to 1.
///
/// They depend only on the source and the time in samples, so noise has no state and replays
/// exactly. Sounds should use different sources, because the same noise twice is only louder.
pub(crate) fn white(source: u8, time: u64) -> [f32; 2] {
    let bits = mix(u64::from(source) << 56 ^ time);
    [bits as i32, (bits >> 32) as i32].map(|half| half as f32 / 2_147_483_648.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_even_and_independent() {
        const COUNT: u64 = 100_000;
        let mean = |product: &dyn Fn(u64) -> f32| {
            let sum: f64 = (0..COUNT).map(|time| f64::from(product(time))).sum();
            sum / COUNT as f64
        };
        let first = |time| white(1, time)[0];
        assert!(mean(&first).abs() < 0.01);
        assert!((mean(&|time| first(time).powi(2)) - 1.0 / 3.0).abs() < 0.01);
        assert!(mean(&|time| first(time) * first(time + 1)).abs() < 0.01);
        assert!(mean(&|time| first(time) * white(1, time)[1]).abs() < 0.01);
        assert!(mean(&|time| first(time) * white(2, time)[0]).abs() < 0.01);
    }
}
