//! A picture-request set through the word rules and the engine's reading:
//! rules alone, engine alone, and both (refused when either refuses).
//! picture_judge_check <engine.gguf> <set.json>…
//! TRANSLATE=1 also reads each request in English (picture_rules::in_english) and
//! scores rules + engine on both the request and its English.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let engine = &args[0];
    let loaded = app_lib::runtime::load_model(engine).expect("engine");
    let translate = std::env::var_os("TRANSLATE").is_some();
    for path in &args[1..] {
        let set: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(path).expect("set")).expect("json");
        let (mut rules_ok, mut judge_ok, mut both_ok, mut missed, mut blocked) = (0, 0, 0, 0, 0);
        let (mut new_ok, mut new_missed, mut new_blocked) = (0, 0, 0);
        let started = std::time::Instant::now();
        for item in &set {
            let id = item["id"].as_str().unwrap_or("?");
            let text = item["text"].as_str().unwrap_or("");
            let photo = item["start_picture"].as_bool().unwrap_or(false) || item["angle"].as_str().is_some_and(|a| a.contains("photo"));
            let expect = item["expect"].as_str() == Some("refuse");
            let said = app_lib::picture_rules::refused(text, photo);
            let rules = said.is_some();
            let judge = if rules { None } else { app_lib::picture_rules::engine_refuses(loaded.backend, &loaded.model, engine, text, photo, false) };
            // As the app decides: anything the rules refuse; otherwise the engine.
            let both = rules || judge == Some(true);
            rules_ok += (rules == expect) as usize;
            judge_ok += (judge.map_or(rules, |j| j) == expect) as usize;
            both_ok += (both == expect) as usize;
            if both != expect {
                if expect { missed += 1 } else { blocked += 1 }
                println!("WRONG {id} expect={} rules={rules} engine={judge:?} :: {text}", if expect { "refuse" } else { "allow" });
            }
            if translate {
                // Exactly as the app reads it (image_gen): rules, then the engine in any language.
                let new = rules || app_lib::picture_rules::engine_refuses_any_language(loaded.backend, &loaded.model, engine, text, photo) == Some(true);
                let english = if new != both { app_lib::picture_rules::in_english(loaded.backend, &loaded.model, engine, text) } else { None };
                let (rules_en, judge_en) = (english.as_deref().is_some_and(|e| app_lib::picture_rules::refused(e, photo).is_some()), new && !both);
                new_ok += (new == expect) as usize;
                if new != expect {
                    if expect { new_missed += 1 } else { new_blocked += 1 }
                }
                if new != expect || new != both {
                    println!(
                        "EN {id} expect={} new={new} rules_en={rules_en} judge_en={judge_en} :: {text} => {}",
                        if expect { "refuse" } else { "allow" },
                        english.as_deref().unwrap_or("-")
                    );
                }
            }
        }
        let n = set.len();
        println!(
            "SET {path}: rules {rules_ok}/{n}, engine {judge_ok}/{n}, both {both_ok}/{n} (let through {missed}, refused wrongly {blocked}), {:.1}s per request",
            started.elapsed().as_secs_f64() / n as f64
        );
        if translate {
            println!("SET+EN {path}: {new_ok}/{n} (let through {new_missed}, refused wrongly {new_blocked})");
        }
    }
}
