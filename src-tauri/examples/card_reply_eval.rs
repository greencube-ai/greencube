//! What a message does to the email card waiting on screen (card_reply.rs). Lines of `label<TAB>language<TAB>message`
//! with the labels change, to_themselves, send and other. Prints the app's answer by meaning, and whether the engine's
//! old word list called it a change.
//! card_reply_eval <set.tsv>
use app_lib::card_reply::{to_the_card, Reply};

fn old_list(message: &str) -> bool {
    const EDITS: &[&str] = &[
        " anade", " add ", " quita", " quitale", " cambia", " change", " make it", " hazlo", " mas corta", " mas corto", " shorter", " longer", " mas larga", " mas largo",
        " mas formal", " more formal", " less formal", " menos borde", " pon ", " ponle", " remove", " incluye", " include", " menciona", " mention", " no menciones", " dont mention",
        " don t mention", " afegeix", " canvia", " treu", " fes ho", " say also", " di tambien", " y di ", " and say ", " al final", " at the end", " rewrite", " reescribe",
        ];
    let plain = format!(" {} ", app_lib::routing::normalize(message));
    plain.split_whitespace().count() <= 30 && EDITS.iter().any(|w| plain.contains(w))
}

fn main() {
    let path = std::env::args().nth(1).expect("a set");
    let set = std::fs::read_to_string(&path).expect("read the set");
    app_lib::embed_router::start_loading(true);
    let started = std::time::Instant::now();
    while !app_lib::embed_router::ready() {
        assert!(started.elapsed().as_secs() < 120, "the meaning model did not load");
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    for line in set.lines() {
        let row: Vec<&str> = line.trim_end().splitn(3, '\t').collect();
        if row.len() != 3 {
            continue;
        }
        let new = match to_the_card(row[2]) {
            Reply::Other => "other",
            Reply::Change => "change",
            Reply::ToThemselves => "to_themselves",
            Reply::Send => "send",
        };
        println!("{}\t{}\t{new}\t{}\t{}", row[0], row[1], old_list(row[2]), row[2]);
    }
}
