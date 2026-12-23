//! How many words ahead the helper model should guess, learned while it writes.
//!
//! One more guess costs time on every step and pays only when it is right. How
//! much time depends on the engine and the computer: a big graphics card hardly
//! notices ten, a laptop's processor feels the second. How often depends on the
//! text: chat rarely lets a fourth guess through, a code edit nearly always
//! does. So the times are kept from one answer to the next, the hits are counted
//! afresh for each answer, and nobody has to say what kind of computer this is.

/// Steps at a depth before its time is trusted.
const FIRST_LOOKS: u32 = 2;
/// Afterwards, one step in this many tries the depth next to the best one. Twice as
/// rarely after each look that brought nothing, up to `RAREST_LOOK`.
const LOOK_AGAIN: u32 = 12;
const RAREST_LOOK: u32 = 48;
/// Timed before anything is preferred. Deeper ones only when they promise more.
const FIRST_DEPTHS: usize = 2;
/// What an answer starts from, worth this many guesses already seen.
const USUAL_CHANCE: f32 = 0.6;
/// The same for words copied from the text so far: they follow a long exact match.
const USUAL_CHANCE_COPIED: f32 = 0.8;
const USUAL_WEIGHT: f32 = 4.0;
/// The least a new guess counts, so a change inside an answer is noticed.
const SLOWEST_LEARNING: f32 = 0.06;

#[derive(Debug, Clone)]
pub struct DraftDepth {
    /// How often a guess is right when every guess before it was. One number for
    /// all depths: measured, it hardly changes from one guess to the next.
    chance: f32,
    usual_chance: f32,
    /// Guesses put to the test in this answer.
    tested: u32,
    /// At `[n]`: seconds for a step with `n` guesses, and how many were timed.
    seconds: Vec<(f32, u32)>,
    /// Steps since the last look beside the best depth, and how many to wait for the next.
    since_look: u32,
    wait: u32,
    looking: bool,
    look_deeper: bool,
    /// Times in a row the other way of guessing was faster.
    passed_over: u32,
    /// The last look past the best depth went well: look once more right away.
    promising: bool,
}

impl DraftDepth {
    pub fn new(deepest: usize) -> Self {
        Self::starting_from(USUAL_CHANCE, deepest)
    }

    /// For guesses copied from the text so far instead of the helper's.
    pub fn copied(deepest: usize) -> Self {
        Self::starting_from(USUAL_CHANCE_COPIED, deepest)
    }

    fn starting_from(usual_chance: f32, deepest: usize) -> Self {
        Self {
            chance: usual_chance,
            usual_chance,
            tested: 0,
            seconds: vec![(0.0, 0); deepest + 1],
            since_look: 0,
            wait: LOOK_AGAIN,
            looking: false,
            look_deeper: false,
            passed_over: 0,
            promising: false,
        }
    }

    pub fn deepest(&self) -> usize {
        self.seconds.len() - 1
    }

    /// A new answer is a new text; the computer is still the same.
    pub fn begin_answer(&mut self) {
        self.chance = self.usual_chance;
        self.tested = 0;
        self.since_look = 0;
        self.wait = LOOK_AGAIN;
        self.looking = false;
        self.promising = false;
    }

    /// The number of guesses for the next step.
    pub fn next(&mut self) -> usize {
        // One guess is the likely winner on most computers, so start there.
        let first = FIRST_DEPTHS.min(self.deepest());
        let unknown = (0..=first)
            .filter(|&depth| self.seconds[depth].1 < FIRST_LOOKS)
            .min_by_key(|&depth| (self.seconds[depth].1, depth.abs_diff(1)));
        if let Some(depth) = unknown {
            return depth;
        }
        let best = self.best();
        let deeper = (best + 1).min(self.deepest());
        if best == self.known() && deeper > best && self.words(deeper) / self.expected_seconds(deeper) > self.speed(best) {
            return deeper;
        }
        if self.promising {
            return deeper;
        }
        self.since_look += 1;
        if self.since_look < self.wait {
            return best;
        }
        self.since_look = 0;
        self.looking = true;
        self.look_deeper = best == 0 || !self.look_deeper;
        if self.look_deeper { deeper } else { best - 1 }
    }

    /// Whether to guess this way now rather than the other: the faster one of the two,
    /// with a try now and then for the slower one.
    pub fn preferred_to(&mut self, other: &DraftDepth) -> bool {
        let slower = self.known() > 0 && other.known() > 0 && self.speed(self.best()) < other.speed(other.best());
        self.passed_over = if slower { self.passed_over + 1 } else { 0 };
        !slower || self.passed_over % LOOK_AGAIN == 0
    }

    /// The deepest depth whose time, and that of all before it, is trusted.
    fn known(&self) -> usize {
        self.seconds.iter().take_while(|(_, timed)| *timed >= FIRST_LOOKS).count().saturating_sub(1)
    }

    /// Words a step brings: the one the engine writes itself, and each guess that gets through.
    fn words(&self, depth: usize) -> f32 {
        (0..=depth as i32).map(|guess| self.chance.powi(guess)).sum()
    }

    fn speed(&self, depth: usize) -> f32 {
        self.words(depth) / self.seconds[depth].0.max(1e-6)
    }

    /// The time of a depth not tried yet: one more guess costs what the others did.
    fn expected_seconds(&self, depth: usize) -> f32 {
        let known = self.known().max(1);
        let each = ((self.seconds[known].0 - self.seconds[0].0) / known as f32).max(0.0);
        (self.seconds[known].0 + each * depth.saturating_sub(known) as f32).max(1e-6)
    }

    /// The depth that writes the most words per second.
    pub fn best(&self) -> usize {
        (0..=self.known()).max_by(|&a, &b| self.speed(a).total_cmp(&self.speed(b))).unwrap_or(0)
    }

    /// What a finished step showed: `guessed` words, the first `right` of them
    /// kept. `seconds` is None when the time says nothing about the depth.
    pub fn learn(&mut self, guessed: usize, right: usize, seconds: Option<f32>) {
        let guessed = guessed.min(self.deepest());
        // Guesses after the first wrong one were never put to the test.
        for guess in 0..guessed.min(right + 1) {
            let outcome = if guess < right { 1.0 } else { 0.0 };
            self.tested += 1;
            let counts = (1.0 / (self.tested as f32 + USUAL_WEIGHT)).max(SLOWEST_LEARNING);
            self.chance += counts * (outcome - self.chance);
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
        let best = self.best();
        self.promising = guessed > best && right >= guessed;
        if self.looking {
            self.looking = false;
            self.wait = if self.promising || guessed == best { LOOK_AGAIN } else { (self.wait * 2).min(RAREST_LOOK) };
        }
    }

    /// Milliseconds a step takes with 0, 1, 2... guesses, for the log.
    pub fn milliseconds(&self) -> Vec<u32> {
        self.seconds.iter().take_while(|(_, timed)| *timed > 0).map(|(took, _)| (took * 1000.0).round() as u32).collect()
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

    #[test]
    fn a_big_card_goes_as_deep_as_the_text_allows() {
        let card = |n: usize, _| 0.010 + 0.0003 * n as f32;
        let mut depth = DraftDepth::new(10);
        assert!(settle(&mut depth, 400, 0.97, card).0 >= 9);
        depth.begin_answer();
        assert!((1..=5).contains(&settle(&mut depth, 400, 0.5, card).0));
    }

    #[test]
    fn a_processor_never_pays_for_the_deep_ones() {
        // Steps measured on a laptop: 80 ms alone, about 31 ms more for each guess.
        let mut depth = DraftDepth::new(10);
        let mut deepest = 0;
        for _ in 0..300 {
            let guessed = depth.next();
            deepest = deepest.max(guessed);
            depth.learn(guessed, 0, Some(0.080 + 0.031 * guessed as f32));
        }
        assert_eq!(depth.best(), 0);
        assert!(deepest <= 2, "{deepest}");
    }

    #[test]
    fn a_new_answer_forgets_the_text_but_not_the_computer() {
        let time = |n: usize, _| 0.080 + 0.031 * n as f32;
        let mut depth = DraftDepth::new(10);
        settle(&mut depth, 200, 0.2, time);
        assert_eq!(depth.best(), 0);
        let timed = depth.seconds.clone();
        depth.begin_answer();
        assert_eq!(depth.seconds, timed);
        assert!(settle(&mut depth, 60, 0.97, time).0 >= 3);
    }

    #[test]
    fn a_ceiling_of_one_or_none_is_fine() {
        assert!(settle(&mut DraftDepth::new(1), 50, 0.9, |_, _| 0.05).0 <= 1);
        assert_eq!(settle(&mut DraftDepth::new(0), 50, 0.9, |_, _| 0.05).0, 0);
    }

    #[test]
    fn the_fastest_computers_are_not_held_back() {
        let time = |n: usize, _| 0.010 + 0.0001 * n as f32;
        assert!(settle(&mut DraftDepth::new(32), 1500, 0.99, time).0 > 10);
        // The same computer writing chat gains nothing from going that deep.
        assert!(settle(&mut DraftDepth::new(32), 1500, 0.4, time).0 <= 6);
    }

    #[test]
    fn room_for_more_changes_nothing_on_a_slow_computer() {
        let time = |n: usize, _| 0.080 + 0.031 * n as f32;
        for chance in [0.2, 0.5, 0.9] {
            assert_eq!(settle(&mut DraftDepth::new(10), 400, chance, time).0, settle(&mut DraftDepth::new(32), 400, chance, time).0);
        }
    }

    #[test]
    fn chat_on_a_slow_computer_is_left_alone() {
        let mut depth = DraftDepth::new(32);
        settle(&mut depth, 60, 0.5, |n, _| 0.080 + 0.031 * n as f32);
        depth.begin_answer();
        let mut guesses = 0;
        for _ in 0..200 {
            let guessed = depth.next();
            guesses += guessed;
            depth.learn(guessed, 0, Some(0.080 + 0.031 * guessed as f32));
        }
        assert!(guesses <= 10, "{guesses}");
    }

    #[test]
    fn the_better_way_of_guessing_goes_first() {
        let mut helper = DraftDepth::new(32);
        let mut copied = DraftDepth::copied(6);
        assert!(copied.preferred_to(&helper));
        settle(&mut helper, 100, 0.95, |n, _| 0.080 + 0.031 * n as f32);
        settle(&mut copied, 100, 0.5, |n, _| 0.080 + 0.025 * n as f32);
        let chosen = (0..120).filter(|_| copied.preferred_to(&helper)).count();
        assert_eq!(chosen, 10);
        settle(&mut copied, 100, 0.98, |n, _| 0.080 + 0.025 * n as f32);
        assert!((0..120).all(|_| copied.preferred_to(&helper)));
    }
}
