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
/// While not guessing the silent guesses tell how the text is doing; this one only
/// notices a computer that has become faster.
const LOOK_FROM_REST: u32 = 96;
/// While not guessing: silent guesses in a row when an answer starts, then one step in
/// this many.
const FIRST_SILENT: u32 = 6;
const SILENT_EVERY: u32 = 8;
/// Timed before anything is preferred. Deeper ones only when they promise more.
const FIRST_DEPTHS: usize = 2;
/// Before any guess was timed: what one costs, as a share of a step without.
const UNTRIED_COST: f32 = 0.05;
/// What an answer starts from, worth `USUAL_WEIGHT` guesses already seen.
const USUAL_CHANCE: f32 = 0.6;
/// The same for words copied from the text so far: they follow a long exact match.
const USUAL_CHANCE_COPIED: f32 = 0.9;
const USUAL_WEIGHT: f32 = 4.0;
const USUAL_WEIGHT_COPIED: f32 = 16.0;
/// Copying with no helper beside it starts after shorter matches, so it starts from the
/// helper's chance: over 287 answers the worst one lost 3% with it, 21% without learning.
const USUAL_WEIGHT_COPIED_ALONE: f32 = 8.0;
/// Guessing must promise this much more than not guessing, or a lucky streak in a chat
/// would start it.
const WORTH_IT: f32 = 1.05;
/// The least a new guess counts, so a change inside an answer is noticed.
const SLOWEST_LEARNING: f32 = 0.06;

#[derive(Debug, Clone)]
pub struct DraftDepth {
    /// How often a guess is right when every guess before it was. One number for
    /// all depths: measured, it hardly changes from one guess to the next.
    chance: f32,
    usual_chance: f32,
    usual_weight: f32,
    /// Guesses put to the test in this answer.
    tested: u32,
    /// At `[n]`: seconds for a step with `n` guesses, and how many were timed.
    seconds: Vec<(f32, u32)>,
    /// Steps since the last look beside the best depth, and how many to wait for the next.
    since_look: u32,
    wait: u32,
    looking: bool,
    look_deeper: bool,
    /// Steps without guesses in this answer.
    resting: u32,
    /// Times in a row the other way of guessing was faster.
    passed_over: u32,
    /// The last look past the best depth went well: look once more right away.
    promising: bool,
}

impl DraftDepth {
    pub fn new(deepest: usize) -> Self {
        Self::starting_from(USUAL_CHANCE, USUAL_WEIGHT, deepest)
    }

    /// For guesses copied from the text so far instead of the helper's.
    pub fn copied(deepest: usize) -> Self {
        Self::starting_from(USUAL_CHANCE_COPIED, USUAL_WEIGHT_COPIED, deepest)
    }

    /// For copied words of an engine without a helper; ask `copy_now`.
    pub fn copied_alone(deepest: usize) -> Self {
        Self::starting_from(USUAL_CHANCE, USUAL_WEIGHT_COPIED_ALONE, deepest)
    }

    fn starting_from(usual_chance: f32, usual_weight: f32, deepest: usize) -> Self {
        Self {
            chance: usual_chance,
            usual_chance,
            usual_weight,
            tested: 0,
            seconds: vec![(0.0, 0); deepest + 1],
            since_look: 0,
            wait: LOOK_AGAIN,
            looking: false,
            look_deeper: false,
            resting: 0,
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
        self.resting = 0;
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
        if best == self.known() && deeper > best && self.promise(deeper) > self.speed(best) {
            return deeper;
        }
        if self.promising {
            return self.next_worthwhile(best);
        }
        self.since_look += 1;
        if self.since_look < if best == 0 { LOOK_FROM_REST } else { self.wait } {
            return best;
        }
        self.since_look = 0;
        self.looking = true;
        self.look_deeper = best == 0 || !self.look_deeper;
        match (best, self.look_deeper) {
            (0, _) => self.next_worthwhile(0),
            (_, true) => deeper,
            _ => best - 1,
        }
    }

    /// Asked on a step without guesses: should the helper make one all the same, that the
    /// engine does not check? The next word shows whether it was right (`learn_silent`),
    /// for a small part of what a checked guess costs.
    pub fn wants_silent_guess(&mut self) -> bool {
        self.resting += 1;
        self.resting <= FIRST_SILENT || self.resting % SILENT_EVERY == 0
    }

    pub fn learn_silent(&mut self, right: bool) {
        self.count(right);
    }

    fn count(&mut self, right: bool) {
        self.tested += 1;
        let counts = (1.0 / (self.tested as f32 + self.usual_weight)).max(SLOWEST_LEARNING);
        self.chance += counts * (if right { 1.0 } else { 0.0 } - self.chance);
    }

    /// Whether copied words should go before the helper's guesses now: the faster one of
    /// the two, with a try now and then for the slower one.
    pub fn preferred_to(&mut self, other: &DraftDepth) -> bool {
        let slower = other.known() > 0 && self.timed(0) && self.promise(self.next_copied()) < other.speed(other.best());
        self.passed_over = if slower { self.passed_over + 1 } else { 0 };
        !slower || self.passed_over % LOOK_AGAIN == 0
    }

    /// How many words to copy. Copying costs nothing, only the check does, and that is
    /// close to a straight line this far: no need to feel the way there one by one.
    pub fn next_copied(&self) -> usize {
        (1..=self.deepest()).max_by(|&a, &b| self.promise(a).total_cmp(&self.promise(b))).unwrap_or(0)
    }

    /// Copying with no helper beside it: how many of the `offered` words to check, 0 when
    /// checking them would only slow this text down. A word left unchecked still shows
    /// whether it was right (`learn_silent`), so copying comes back when the text repeats.
    pub fn copy_now(&self, offered: usize) -> usize {
        let best = (1..=offered.min(self.deepest())).max_by(|&a, &b| self.promise(a).total_cmp(&self.promise(b))).unwrap_or(0);
        if self.promise(best) > WORTH_IT * self.promise(0) { best } else { 0 }
    }

    fn timed(&self, depth: usize) -> bool {
        self.seconds[depth].1 >= FIRST_LOOKS
    }

    /// Words per second at a depth, tried or not.
    fn promise(&self, depth: usize) -> f32 {
        self.words(depth) / self.expected_seconds(depth)
    }

    /// The depth past `best` that adds guesses for the least time each. Not always the next
    /// one: a processor checks four words at once as fast as three.
    fn next_worthwhile(&self, best: usize) -> usize {
        let each = |depth: usize| (self.seconds[depth].0 - self.seconds[best].0) / (depth - best) as f32;
        (best + 1..=self.known())
            .min_by(|&a, &b| each(a).total_cmp(&each(b)))
            .unwrap_or((best + 1).min(self.deepest()))
    }

    /// The deepest depth whose time, and that of all before it, is trusted.
    fn known(&self) -> usize {
        (0..self.seconds.len()).take_while(|&depth| self.timed(depth)).count().saturating_sub(1)
    }

    /// Words a step brings: the one the engine writes itself, and each guess that gets through.
    fn words(&self, depth: usize) -> f32 {
        (0..=depth as i32).map(|guess| self.chance.powi(guess)).sum()
    }

    fn speed(&self, depth: usize) -> f32 {
        self.words(depth) / self.seconds[depth].0.max(1e-6)
    }

    /// The time of a depth; when not tried yet, one more guess costs what the others did.
    fn expected_seconds(&self, depth: usize) -> f32 {
        if self.timed(depth) {
            return self.seconds[depth].0.max(1e-6);
        }
        let alone = self.seconds[0].0;
        let each = (1..self.seconds.len())
            .rev()
            .find(|&tried| self.timed(tried))
            .map_or(alone * UNTRIED_COST, |tried| (self.seconds[tried].0 - alone) / tried as f32);
        (alone + each.max(0.0) * depth as f32).max(1e-6)
    }

    /// The depth that writes the most words per second.
    pub fn best(&self) -> usize {
        let best = (0..=self.known()).max_by(|&a, &b| self.speed(a).total_cmp(&self.speed(b))).unwrap_or(0);
        if self.speed(best) > WORTH_IT * self.speed(0) { best } else { 0 }
    }

    /// What a finished step showed: `guessed` words, the first `right` of them
    /// kept. `seconds` is None when the time says nothing about the depth.
    pub fn learn(&mut self, guessed: usize, right: usize, seconds: Option<f32>) {
        let guessed = guessed.min(self.deepest());
        // Guesses after the first wrong one were never put to the test.
        for guess in 0..guessed.min(right + 1) {
            self.count(guess < right);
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

    /// Milliseconds a step takes with 0, 1, 2... guesses (0: not tried), for the log.
    pub fn milliseconds(&self) -> Vec<u32> {
        let tried = self.seconds.iter().rposition(|(_, timed)| *timed > 0).map_or(0, |last| last + 1);
        self.seconds[..tried].iter().map(|(took, _)| (took * 1000.0).round() as u32).collect()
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

    // Step times measured on a laptop (Core Ultra 5 125U), in seconds.
    fn processor(n: usize, _: usize) -> f32 {
        *[0.072, 0.128, 0.175, 0.173, 0.227, 0.284].get(n).unwrap_or(&(0.030 * n as f32 + 0.150))
    }

    #[test]
    fn a_processor_skips_the_depth_that_brings_nothing() {
        let mut depth = DraftDepth::new(32);
        assert_eq!(settle(&mut depth, 300, 0.95, processor).0, 3);
    }

    #[test]
    fn silent_guesses_wake_it_up() {
        let mut depth = DraftDepth::new(32);
        settle(&mut depth, 200, 0.1, processor);
        depth.begin_answer();
        while depth.best() != 0 { depth.learn(1, 0, None); }
        let silent = (0..40).filter(|_| depth.wants_silent_guess()).count();
        assert!((8..=12).contains(&silent), "{silent}");
        for _ in 0..30 { depth.learn_silent(true); }
        assert!(depth.best() > 0);
        assert_eq!(settle(&mut depth, 60, 0.95, processor).0, 3);
    }

    #[test]
    fn copies_far_at_once_when_copying_is_right() {
        let mut copied = DraftDepth::copied(6);
        for _ in 0..3 { copied.learn(0, 0, Some(0.061)); copied.learn(6, 6, Some(0.100)); }
        assert_eq!(copied.next_copied(), 6);
        for _ in 0..30 { copied.learn(6, 0, Some(0.100)); }
        assert!(copied.next_copied() <= 2);
    }

    #[test]
    fn copying_alone_stops_where_it_does_not_pay_and_comes_back() {
        let mut copied = DraftDepth::copied_alone(6);
        assert_eq!(copied.copy_now(6), 6);
        assert_eq!(copied.copy_now(0), 0);
        let slow = |n: usize| 0.080 + 0.031 * n as f32;
        let mut checked = 0;
        for _ in 0..60 {
            copied.learn(0, 0, Some(slow(0)));
            let words = copied.copy_now(6);
            checked += words;
            if words > 0 { copied.learn(words, 0, Some(slow(words))) } else { copied.learn_silent(false) }
        }
        assert_eq!(copied.copy_now(6), 0);
        assert!(checked <= 24, "{checked}");
        for _ in 0..40 { copied.learn_silent(true); }
        assert!(copied.copy_now(6) >= 3);
    }
}
