//! Card or processor: the app's daily test, old rule and new rule, against
//! the same engine on this machine (2026-10-19).
//!
//! Each round times both sides the app's way (reading a fixed ~590-token
//! prompt, then writing), in alternating order. The old rule picks whichever
//! side wrote faster; the new one compares a typical message (reading and
//! writing) and leaves the card only for a processor at least 15% quicker.
//! Check the verdicts against the real app (robot speed scenario).
//!
//! run-example.cmd card_or_processor <engine.gguf> [rounds]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("usage: card_or_processor <engine.gguf> [rounds]");
    let rounds: usize = args.get(2).and_then(|n| n.parse().ok()).unwrap_or(4);
    let name = std::path::Path::new(path).file_name().unwrap().to_string_lossy().to_string();
    println!("engine {name}, {rounds} rounds");
    println!("round | side | read | write");
    let (mut old_card, mut new_card) = (0, 0);
    for round in 1..=rounds {
        // Alternate which side goes first, so heat and memory don't favour one.
        let order = if round % 2 == 1 { [false, true] } else { [true, false] };
        let mut card = None;
        let mut cpu = None;
        for processor_only in order {
            let side = if processor_only { "processor" } else { "card" };
            match app_lib::benchmark::rates_for_bench(path, processor_only) {
                Some(rates @ (read, write)) => {
                    println!("{round} | {side} | {read:.0} | {write:.1}");
                    if processor_only { cpu = Some(rates) } else { card = Some(rates) }
                }
                None => println!("{round} | {side} | FAILED"),
            }
        }
        if let (Some(c), Some(p)) = (card, cpu) {
            let old = if p.1 > c.1 { "processor" } else { "graphics card" };
            let new = app_lib::benchmark::verdict_for_bench(c, p).unwrap_or("?");
            old_card += usize::from(old == "graphics card");
            new_card += usize::from(new == "graphics card");
            println!("{round} | verdict | old rule: {old} | new rule: {new}");
        }
    }
    println!("SUMMARY {name}: old rule chose the card {old_card}/{rounds}, new rule {new_card}/{rounds}");
}
