/// The loudest a sample may be.
const CEILING: f32 = 0.97;
/// Seconds until the volume is nearly back after a loud moment.
const RECOVERY: f32 = 0.3;

/// Turns loud moments down a little, where the sound card would distort them.
pub(crate) struct Limiter {
    gain: f32,
    /// How much of the way back to full volume each frame goes.
    step: f32,
}

impl Limiter {
    #[expect(clippy::cast_precision_loss, reason = "sample rates are small")]
    pub(crate) fn new(rate: u32) -> Self {
        Self {
            gain: 1.0,
            step: 1.0 - (-3.0 / (RECOVERY * rate as f32)).exp(),
        }
    }

    pub(crate) fn apply(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (left, right) in left.iter_mut().zip(right) {
            let peak = left.abs().max(right.abs());
            self.gain += (1.0 - self.gain) * self.step;
            if peak * self.gain > CEILING {
                self.gain = CEILING / peak;
            }
            *left *= self.gain;
            *right *= self.gain;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_loud_moments_change() {
        let mut limiter = Limiter::new(48_000);
        let mut left = [0.5, 0.5, 2.0, 1.9];
        let mut right = [-0.5, 0.1, -4.0, 0.0];
        limiter.apply(&mut left, &mut right);
        assert!((left[0] - 0.5).abs() < 1e-6 && (right[1] - 0.1).abs() < 1e-6);
        assert!((right[2] + CEILING).abs() < 1e-6);
        // Both sides turn down together, so the sound stays where it was.
        assert!((left[2] - CEILING / 2.0).abs() < 1e-6);
    }
}
