//! The few tokens that can win a pick, found in one pass over the engine's scores.
//!
//! An engine scores every token it knows (262,144 for Gemma) and llama.cpp's
//! samplers walk that whole list at every step: the repeat rule alone looks each
//! one up in a hash map. With a helper model there are up to five picks per
//! pass, all on the processor while a fast graphics card waits.

use llama_cpp_2::token::{data::LlamaTokenData, LlamaToken};

/// The `n` highest scores in token order, plus any that tie with the last one.
pub fn shortlist(scores: &[f32], n: usize) -> Vec<LlamaTokenData> {
    const BLOCK: usize = 64;
    // A client can ask for a `top_k` far beyond what the engine knows.
    let n = n.clamp(1, scores.len().max(1));
    let mut room = 4 * n;
    let mut kept: Vec<(u32, f32)> = Vec::with_capacity(room.min(scores.len()) + BLOCK);
    let mut floor = f32::NEG_INFINITY;
    for (block, start) in scores.chunks(BLOCK).zip((0u32..).step_by(BLOCK)) {
        // Nearly every block ends here, in a loop the compiler can vectorise.
        if !block.iter().fold(false, |any, &score| any | (score >= floor)) {
            continue;
        }
        kept.extend((start..).zip(block.iter().copied()).filter(|&(_, score)| score >= floor));
        if kept.len() >= room {
            floor = keep_highest(&mut kept, n);
            room = room.max(2 * kept.len());
        }
    }
    keep_highest(&mut kept, n);
    kept.into_iter().map(|(id, score)| LlamaTokenData::new(LlamaToken(id as i32), score, 0.0)).collect()
}

/// Drop everything below the `n`th highest score, and return that score.
fn keep_highest(kept: &mut Vec<(u32, f32)>, n: usize) -> f32 {
    if kept.len() <= n {
        return f32::NEG_INFINITY;
    }
    let mut scores: Vec<f32> = kept.iter().map(|&(_, score)| score).collect();
    let (_, &mut floor, _) = scores.select_nth_unstable_by(n - 1, |a, b| b.total_cmp(a));
    kept.retain(|&(_, score)| score >= floor);
    floor
}

#[cfg(test)]
mod tests {
    use super::*;
    use llama_cpp_2::{sampling::LlamaSampler, token::data_array::LlamaTokenDataArray, token::logit_bias::LlamaLogitBias};

    /// Small, repeatable pseudo-random numbers (xorshift).
    struct Dice(u64);
    impl Dice {
        fn roll(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 40) as f32 / (1u64 << 24) as f32
        }
    }

    #[test]
    fn keeps_the_highest_scores_in_token_order() {
        let mut dice = Dice(7);
        for (size, n) in [(1, 1), (63, 5), (64, 64), (65, 200), (65, usize::MAX), (10_000, 1), (10_000, 129)] {
            let scores: Vec<f32> = (0..size).map(|_| dice.roll() * 40.0 - 20.0).collect();
            let mut by_score: Vec<usize> = (0..size).collect();
            by_score.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
            let mut expected: Vec<i32> = by_score.into_iter().take(n).map(|id| id as i32).collect();
            expected.sort_unstable();
            let got: Vec<i32> = shortlist(&scores, n).iter().map(|token| token.id().0).collect();
            assert_eq!(got, expected, "{size} scores, {n} kept");
        }
    }

    #[test]
    fn ties_and_broken_scores_are_safe() {
        assert_eq!(shortlist(&vec![1.5; 5_000], 3).len(), 5_000);
        assert_eq!(shortlist(&[f32::NAN, 2.0, f32::NEG_INFINITY, 1.0], 2).len(), 2);
        assert!(shortlist(&[], 4).is_empty());
    }

    /// The point of the shortlist: the same chain picks the same token from it
    /// as from the full list, step after step, with the repeat rule and a ban on.
    #[test]
    fn a_full_chain_picks_the_same_token_from_the_shortlist() {
        const VOCAB: usize = 20_000;
        let chain = || {
            LlamaSampler::chain_simple([
                LlamaSampler::logit_bias(VOCAB as i32, &[LlamaLogitBias::new(LlamaToken(11), f32::NEG_INFINITY)]),
                LlamaSampler::penalties(VOCAB as i32, 64, 1.2, 0.0, 0.4),
                LlamaSampler::top_k(40),
                LlamaSampler::top_p(0.95, 1),
                LlamaSampler::min_p(0.02, 1),
                LlamaSampler::temp(0.9),
                LlamaSampler::dist(1234),
            ])
        };
        let (mut all, mut few) = (chain(), chain());
        let mut dice = Dice(99);
        let mut picked = std::collections::HashSet::new();
        for step in 0..600 {
            // A small pool of likely tokens, so recent ones keep coming back.
            let scores: Vec<f32> = (0..VOCAB)
                .map(|id| if id % 200 == 11 { 12.0 + dice.roll() * 6.0 } else { dice.roll() * 14.0 - 4.0 })
                .collect();
            let pick = |chain: &mut LlamaSampler, list: Vec<LlamaTokenData>| {
                let mut list = LlamaTokenDataArray::new(list, false);
                list.apply_sampler(chain);
                let token = list.selected_token().expect("a token");
                chain.accept(token);
                token
            };
            let everything = scores.iter().enumerate().map(|(id, &s)| LlamaTokenData::new(LlamaToken(id as i32), s, 0.0)).collect();
            let expected = pick(&mut all, everything);
            assert_eq!(pick(&mut few, shortlist(&scores, 40 + 64 + 1)), expected, "step {step}");
            picked.insert(expected.0);
        }
        assert!(picked.len() > 20, "the test must see real variety, saw {}", picked.len());
    }
}
