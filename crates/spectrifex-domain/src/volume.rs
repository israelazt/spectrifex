//! From the volume the user sees to what the device is told.

/// The highest volume the user can choose.
pub const MAX_PERCENT: i32 = 100;

/// The gain, 0.0 to 1.0, for a volume of 0 to 100 (outside of it, the nearest
/// end). The curve is cubic because the ear hears loudness that way.
pub fn gain(percent: i32) -> f32 {
    let level = percent.clamp(0, MAX_PERCENT) as f32 / MAX_PERCENT as f32;
    level.powi(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_volume_curve_is_cubic() {
        assert_eq!(gain(0), 0.0);
        assert_eq!(gain(50), 0.125);
        assert_eq!(gain(100), 1.0);
        assert!((gain(70) - 0.343).abs() < 1e-6);
    }

    #[test]
    fn a_volume_out_of_range_stays_at_its_end() {
        assert_eq!(gain(-20), 0.0);
        assert_eq!(gain(250), 1.0);
    }
}
