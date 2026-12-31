//! The room around the instruments.

/// Lengths of the echoes in seconds. They have no common rhythm, so that no
/// single echo stands out.
const ECHOES: [f32; 8] = [
    0.0297, 0.0371, 0.0411, 0.0437, 0.0533, 0.0617, 0.0683, 0.0797,
];
/// Lengths of the loops that smear each sound before it echoes.
const SMEAR: [f32; 4] = [0.0047, 0.0036, 0.0127, 0.0093];
/// Time from the instrument to the first wall.
const FIRST: f32 = 0.018;
/// Seconds until an echo is a thousand times weaker, as in a small hall.
const TIME: f32 = 1.7;
/// How much of the high frequencies each echo loses.
const DAMPING: f32 = 0.35;

pub(crate) struct Reverb {
    first: Line,
    smear: [Line; 4],
    echoes: [Echo; 8],
}

struct Echo {
    line: Line,
    gain: f32,
    /// What is left after the walls take the high frequencies.
    soft: f32,
}

/// Remembers sound for a fixed time.
struct Line {
    memory: Vec<f32>,
    at: usize,
}

impl Line {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a short time, never negative"
    )]
    fn new(seconds: f32, rate: f32) -> Self {
        Self {
            memory: vec![0.0; ((seconds * rate) as usize).max(1)],
            at: 0,
        }
    }

    fn read(&self) -> f32 {
        self.memory[self.at]
    }

    fn write(&mut self, value: f32) {
        self.memory[self.at] = value;
        self.at += 1;
        if self.at == self.memory.len() {
            self.at = 0;
        }
    }
}

impl Reverb {
    pub(crate) fn new(rate: f32) -> Self {
        Self {
            first: Line::new(FIRST, rate),
            smear: SMEAR.map(|time| Line::new(time, rate)),
            echoes: ECHOES.map(|time| Echo {
                line: Line::new(time, rate),
                gain: 0.001_f32.powf(time / TIME),
                soft: 0.0,
            }),
        }
    }

    /// Adds the echo of `input` to both sides.
    pub(crate) fn render(&mut self, input: &[f32], left: &mut [f32], right: &mut [f32]) {
        for ((input, left), right) in input.iter().zip(left).zip(right) {
            let mut value = self.first.read();
            // Keeps numbers from becoming so small that they are slow.
            self.first.write(input + 1e-20);
            for line in &mut self.smear {
                let old = line.read();
                let new = value + 0.6 * old;
                line.write(new);
                value = old - 0.6 * new;
            }
            let mut heard = [0.0; 8];
            for (heard, echo) in heard.iter_mut().zip(&mut self.echoes) {
                echo.soft += (echo.line.read() - echo.soft) * (1.0 - DAMPING);
                *heard = echo.soft * echo.gain;
            }
            // Each echo feeds all the others, without losing or adding energy.
            let shared = heard.iter().sum::<f32>() / 4.0;
            for (echo, heard) in self.echoes.iter_mut().zip(heard) {
                echo.line.write(value + heard - shared);
            }
            *left += heard[0] - heard[2] + heard[4] - heard[6];
            *right += heard[1] - heard[3] + heard[5] - heard[7];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_echo_dies_away() {
        let mut reverb = Reverb::new(48_000.0);
        let mut loudness = Vec::new();
        let mut input = [0.0; 4800];
        input[0] = 1.0;
        for _ in 0..40 {
            let (mut left, mut right) = ([0.0; 4800], [0.0; 4800]);
            reverb.render(&input, &mut left, &mut right);
            input[0] = 0.0;
            loudness.push(
                left.iter()
                    .chain(&right)
                    .map(|value| value * value)
                    .sum::<f32>(),
            );
        }
        assert!(loudness[0] > 0.1);
        assert!(loudness[10] < 0.1 * loudness[1]);
        assert!(loudness[39] < 1e-6 * loudness[1]);
    }
}
