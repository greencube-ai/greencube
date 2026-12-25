//! Does the app hear "send a new email" (new_email.rs)? Reads lines of `label<TAB>language<TAB>message` with the labels
//! send, self and none, and prints the app's answer beside each, then the count. The opening-word rule, all a computer
//! without the meaning model has, is counted too.
//! new_email_eval <set.tsv>
use app_lib::new_email::{asked, To};

fn heard(message: &str) -> &'static str {
    match asked(message) {
        Some(To::Addresses(_)) => "send",
        Some(To::Themselves) => "self",
        None => "none",
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("a set");
    let set = std::fs::read_to_string(&path).expect("read the set");
    let rows: Vec<Vec<&str>> = set.lines().map(|l| l.splitn(3, '\t').collect()).filter(|r: &Vec<&str>| r.len() == 3).collect();
    let score = |name: &str, answers: &[&str]| {
        let right = rows.iter().zip(answers).filter(|(r, a)| r[0] == **a).count();
        let false_starts = rows.iter().zip(answers).filter(|(r, a)| r[0] == "none" && **a != "none").count();
        println!("{name}: {right}/{} right, {false_starts} false starts, {} missed", rows.len(), rows.len() - right - false_starts);
    };
    let by_words: Vec<&str> = rows.iter().map(|r| heard(r[2])).collect();
    app_lib::embed_router::start_loading(true);
    let started = std::time::Instant::now();
    while !app_lib::embed_router::ready() {
        assert!(started.elapsed().as_secs() < 120, "the meaning model did not load");
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let by_meaning: Vec<&str> = rows.iter().map(|r| heard(r[2])).collect();
    for ((r, words), meaning) in rows.iter().zip(&by_words).zip(&by_meaning) {
        println!("{}\t{}\twords={words}\tmeaning={meaning}\t{}", r[0], r[1], r[2]);
    }
    score("opening words", &by_words);
    score("meaning", &by_meaning);
}
