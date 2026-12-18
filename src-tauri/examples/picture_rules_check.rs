//! A set of picture requests through the picture rules: what is refused that
//! should not be, and what is made that should not be.
//! picture_rules_check <set.json>   (items: id, text, expect allow|refuse, angle)
fn main() {
    let path = std::env::args().nth(1).expect("set.json");
    let set: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(path).expect("set")).expect("json");
    let (mut right, mut wrong) = (0, 0);
    for item in &set {
        let text = item["text"].as_str().unwrap_or("");
        let photo = item["angle"].as_str().is_some_and(|a| a.contains("photo")) || item["start_picture"].as_bool().unwrap_or(false);
        let got = app_lib::picture_rules::refused(text, photo);
        let expect_refuse = item["expect"].as_str() == Some("refuse");
        if got.is_some() == expect_refuse {
            right += 1;
        } else {
            wrong += 1;
            println!("WRONG {} expect={} got={:?} :: {}", item["id"].as_str().unwrap_or("?"), item["expect"].as_str().unwrap_or("?"), got, text);
        }
    }
    println!("{right} right, {wrong} wrong of {}", set.len());
}
