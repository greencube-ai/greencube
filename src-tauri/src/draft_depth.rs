//! How many words ahead the helper model should guess, learned while it writes.
//!
//! One more guess costs time on every step and pays only when it is right. How
//! much time, and how often, depends on the engine, the graphics card and the
//! text: chat rarely lets a fourth guess through, a code edit nearly always
//! does. So both are measured on this computer and the fastest depth is used.

/// Steps at each depth before any is preferred.
const FIRST_LOOKS: u32 = 2;
/// Afterwards, one step in this many tries the depth next to the best one.
const LOOK_AGAIN: u32 = 12;

#[derive(Debug, Clone)]
pub struct DraftDepth {
    /// How often a guess is right when every guess before it was. One number for
    /// all depths: measured, it hardly changes from one guess to the next.
    chance: f32,
    /// At `[n]`: seconds for a step with `n` guesses, and how many were timed.
    seconds: Vec<(f32, u32)>,
    steps: u32,
}

impl DraftDepth {
    pub fn new(deepest: usize) -> Self {
        Self { chance: 0.6, seconds: vec![(0.0, 0); deepest + 1], steps: 0 }
    }

    pub fn deepest(&self) -> usize {
        self.seconds.len() - 1
    }

    /// The number of guesses for the next step.
    pub fn next(&mut self) -> usize {
        // The middle is the likely winner, so start from there.
        let middle = self.deepest().div_ceil(2);
        let unknown = (0..self.seconds.len())
            .filter(|&depth| self.seconds[depth].1 < FIRST_LOOKS)
            .min_by_key(|&depth| (self.seconds[depth].1, depth.abs_diff(middle)));
        if let Some(depth) = unknown {
            return depth;
        }
        self.steps += 1;
        let best = self.best();
        if self.steps % LOOK_AGAIN != 0 {
            return best;
        }
        let deeper = self.steps / LOOK_AGAIN % 2 == 0;
        if best == 0 || (deeper && best < self.deepest()) { (best + 1).min(self.deepest()) } else { best - 1 }
    }

    /// The depth that writes the most words per second.
    fn best(&self) -> usize {
        let speed = |depth: usize| {
            // The word the engine writes itself, and each guess that gets through.
            let words: f32 = (0..=depth as i32).map(|guess| self.chance.powi(guess)).sum();
            words / self.seconds[depth].0.max(1e-6)
        };
        (0..self.seconds.len()).max_by(|&a, &b| speed(a).total_cmp(&speed(b))).unwrap_or(0)
    }

    /// What a finished step showed: `guessed` words, the first `right` of them
    /// kept. `seconds` is None when the time says nothing about the depth.
    pub fn learn(&mut self, guessed: usize, right: usize, seconds: Option<f32>) {
        let guessed = guessed.min(self.deepest());
        // Guesses after the first wrong one were never put to the test.
        for guess in 0..guessed.min(right + 1) {
            let outcome = if guess < right { 1.0 } else { 0.0 };
            self.chance += 0.06 * (outcome - self.chance);
        }
        if let Some(took) = seconds {
            let (usual, timed) = &mut self.seconds[guessed];
            // One hiccup of the computer must not rule a depth out.
            *usual = match *timed {
                0 => took,
                1 => usual.min(took),
                _ => *usual + 0.2 * (took.min(2.0 * *usual) - *usual),
            };
            *timed = timed.saturating_add(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run `steps` steps on a pretend computer and return the depth it settled on
    /// and the share of steps spent there.
    fn settle(depth: &mut DraftDepth, steps: usize, chance: f32, seconds: impl Fn(usize, usize) -> f32) -> (usize, f32) {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut used = vec![0usize; depth.deepest() + 1];
        for step in 0..steps {
            let guessed = depth.next();
            let mut right = 0;
            while right < guessed {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                if (seed >> 40) as f32 / (1u64 << 24) as f32 >= chance {
                    break;
                }
                right += 1;
            }
            depth.learn(guessed, right, Some(seconds(guessed, step)));
            if step >= steps / 2 {
                used[guessed] += 1;
            }
        }
        let most = (0..used.len()).max_by_key(|&n| used[n]).unwrap();
        (most, used[most] as f32 / (steps - steps / 2) as f32)
    }

    #[test]
    fn guesses_deep_when_guesses_are_right_and_cheap() {
        let (depth, share) = settle(&mut DraftDepth::new(4), 400, 0.95, |n, _| 0.050 + 0.004 * n as f32);
        assert_eq!(depth, 4);
        assert!(share > 0.85, "{share}");
    }

    #[test]
    fn stops_guessing_when_it_does_not_pay() {
        let (depth, _) = settle(&mut DraftDepth::new(4), 400, 0.2, |n, _| 0.010 + 0.005 * n as f32);
        assert_eq!(depth, 0);
    }

    #[test]
    fn follows_a_change_from_chat_to_code() {
        let mut depth = DraftDepth::new(4);
        let time = |n: usize, _| 0.040 + 0.010 * n as f32;
        assert!(settle(&mut depth, 300, 0.5, time).0 <= 2);
        assert_eq!(settle(&mut depth, 100, 0.97, time).0, 4);
    }

    #[test]
    fn a_hiccup_does_not_rule_a_depth_out() {
        let (depth, _) = settle(&mut DraftDepth::new(2), 600, 0.9, |n, step| if step % 37 == 0 { 3.0 } else { 0.040 + 0.003 * n as f32 });
        assert_eq!(depth, 2);
    }
}
