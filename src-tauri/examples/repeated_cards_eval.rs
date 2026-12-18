//! Repeated flashcards: what the deck clean-up would merge (2026-10-19).
//!
//! Reads every flashcard deck in the app's database (read-only) plus any deck
//! files given, and prints each pair of cards the rule calls the same, so a
//! person can read them. A merge that is not a real repeat is a lost card.
//!
//! run-example.cmd repeated_cards_eval [deck.md ...]

fn cards_in(json: &serde_json::Value) -> Vec<serde_json::Value> {
    json.get("cards")
        .and_then(|c| c.as_array())
        .map(|cards| cards.iter().filter(|c| c["front"].is_string() && c["back"].is_string()).cloned().collect())
        .unwrap_or_default()
}

fn report(name: &str, cards: &[serde_json::Value]) -> usize {
    let mut merged = 0;
    for i in 0..cards.len() {
        for j in i + 1..cards.len() {
            if app_lib::commands::same_card_for_bench(&cards[i], &cards[j]) {
                merged += 1;
                println!("{name} cards {}-{}", i + 1, j + 1);
                for card in [&cards[i], &cards[j]] {
                    let short = |s: &str| s.chars().take(100).collect::<String>();
                    println!("   {} => {}", short(card["front"].as_str().unwrap()), short(card["back"].as_str().unwrap()));
                }
            }
        }
    }
    merged
}

fn main() {
    let mut seen = std::collections::HashSet::new();
    let (mut decks, mut merged) = (0, 0);
    for path in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&path).expect("deck file");
        let Some(body) = text.split("<greencube_artifact>").nth(1).and_then(|s| s.split("</greencube_artifact>").next()) else { continue };
        let cards = cards_in(&serde_json::from_str(body).expect("deck json"));
        decks += 1;
        merged += report(&path, &cards);
    }
    let db = std::path::PathBuf::from(std::env::var("APPDATA").unwrap()).join("com.greencube.desktop").join("conversations.db");
    let conn = rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).expect("database");
    let mut stmt = conn.prepare("select id, content from artifacts where kind = 'flashcards'").unwrap();
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).unwrap();
    for (id, content) in rows.flatten() {
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) else { continue };
        let cards = cards_in(&json);
        let key = serde_json::to_string(&cards).unwrap();
        if cards.len() < 2 || !seen.insert(key) {
            continue;
        }
        decks += 1;
        merged += report(&format!("deck {id}"), &cards);
    }
    println!("SUMMARY: {decks} decks, {merged} pairs would merge");
}
