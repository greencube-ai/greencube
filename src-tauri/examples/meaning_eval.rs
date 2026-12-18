//! Which Wikipedia article an Online deck reads, before and after `meaning_of`.
//! meaning_eval <engine.gguf> <set.json>   (items {id, ask, want})
//! Network: Wikipedia only. Prints id, the looked-up topic, the article today and with meanings.

fn main() {
    let model_path = std::env::args().nth(1).expect("engine");
    let path = std::env::args().nth(2).expect("set.json");
    let loaded = app_lib::runtime::load_model(&model_path).expect("model load failed");
    let items: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(path).expect("read")).expect("json");
    for item in items {
        let ask = item["ask"].as_str().or(item["text"].as_str()).unwrap_or_default();
        let lang = app_lib::app_lang::of(ask);
        let topic = app_lib::commands::deck_topic_for_bench(loaded.backend, &loaded.model, &model_path, ask);
        let excluded = app_lib::deck_facts::excluded_words(ask);
        let before_topic = app_lib::deck_facts::with_exclusions(&topic, &excluded);
        let before = app_lib::deck_facts::article_for(&before_topic, lang, 2200).map(|a| a.0).unwrap_or_else(|| "-".into());
        let meaning = app_lib::deck_facts::meaning_of(&topic, ask, lang);
        let after = match &meaning {
            Some(m) => app_lib::deck_facts::article_for(&app_lib::deck_facts::with_exclusions(m, &excluded), lang, 2200).map(|a| a.0).unwrap_or_else(|| "-".into()),
            None => before.clone(),
        };
        println!("{}\t{}\t{}\t{}\t{}\t{}\t{}", item["id"].as_str().unwrap_or_default(), topic, before, after, if before == after { "same" } else { "CHANGED" }, meaning.clone().unwrap_or_default(), item["want"].as_str().or(item["angle"].as_str()).unwrap_or_default());
    }
}
