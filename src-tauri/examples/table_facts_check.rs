//! What the app works out from an attached table for each question.
//! table_facts_check <cases.json> <files dir>
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cases: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(&args[0]).expect("cases")).expect("json");
    let dir = std::path::Path::new(&args[1]);
    for case in &cases {
        let file = case["file"].as_str().unwrap_or("");
        let text = if file.ends_with(".xlsx") {
            app_lib::commands::extract_xlsx(std::fs::read(dir.join(file)).expect("file")).map(|e| e.text).unwrap_or_default()
        } else if file.ends_with(".csv") {
            std::fs::read_to_string(dir.join(file)).unwrap_or_default()
        } else {
            continue;
        };
        let q = case["q"].as_str().unwrap_or("");
        let fact = app_lib::table_facts::summary(q, &[(file.to_string(), text)]);
        println!("{} | {q}\n   expect: {}\n   app: {}\n", case["id"].as_str().unwrap_or(""), case["expect"].as_str().unwrap_or(""), fact.unwrap_or_else(|| "-".into()));
    }
}
