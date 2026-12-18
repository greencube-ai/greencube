//! Which agent each message would start, in the order the app checks them (email reply,
//! email read, tidy, files), scored against a hand-labelled set.
//! agent_triggers_check <set.json>   (items: id, text, expect tidy|files|mail_read|mail_reply|none)
fn main() {
    let path = std::env::args().nth(1).expect("set.json");
    let set: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(path).expect("read")).expect("json");
    let home = std::env::temp_dir().join("gc-triggers-home");
    for name in ["Downloads", "Desktop", "Documents"] {
        std::fs::create_dir_all(home.join(name)).unwrap();
    }
    // INTENT=1: the app's whole decision, rules then the classifier (needs the embedding model).
    let intent = std::env::var_os("INTENT").is_some();
    if intent {
        app_lib::embed_router::start_loading(true);
        let t0 = std::time::Instant::now();
        while !app_lib::embed_router::ready() {
            assert!(t0.elapsed().as_secs() < 120, "no embedder");
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
    let (mut right, mut false_start, mut missed) = (0, 0, 0);
    for item in &set {
        let text = item["text"].as_str().unwrap_or("");
        // Sets of everyday chat (no "expect" of an agent) count as "none".
        let expect = match item["expect"].as_str().unwrap_or("none") { e @ ("tidy" | "files" | "mail_read" | "mail_reply") => e, _ => "none" };
        let got = if app_lib::mail_agent::reply_asked(text).is_some() {
            "mail_reply"
        } else if app_lib::mail_agent::asked(text).is_some() {
            "mail_read"
        } else if app_lib::folder_tidy::folder_asked(text, &home).is_some() {
            "tidy"
        } else if app_lib::files_agent::asked(text).is_some() {
            "files"
        } else if intent {
            match app_lib::agent_intent::classified(text) {
                Some("tidy") if app_lib::folder_tidy::folder_named(text, &home).is_none() => "none",
                Some("files") if app_lib::files_agent::loose_words(text).is_none() => "none",
                Some(label) => label,
                None => "none",
            }
        } else {
            "none"
        };
        if got == expect {
            right += 1;
        } else {
            if expect == "none" { false_start += 1 } else { missed += 1 }
            println!("WRONG {} [{}] expect={expect} got={got} :: {}", item["id"].as_str().unwrap_or("?"), item["lang"].as_str().unwrap_or("?"), text.chars().take(140).collect::<String>().replace('\n', " / "));
        }
    }
    println!("{right}/{} right; started when it should not: {false_start}; missed: {missed}", set.len());
}
