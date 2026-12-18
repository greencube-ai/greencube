//! Can meaning tell a slide point that says its fact (shortened) from filler beside it?
//! deck_filler_eval <pairs.tsv>   (label \t fact \t point; label is "good" or "filler")
//! Prints the cosine similarity of each point to its fact, then, for each threshold, how
//! many filler points it would drop and how many good ones it would wrongly drop.
fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let na: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let nb: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    dot / (na * nb).max(1e-9)
}

fn main() {
    let path = std::env::args().nth(1).expect("pairs.tsv");
    app_lib::embed_router::start_loading(true);
    let started = std::time::Instant::now();
    while !app_lib::embed_router::ready() {
        if started.elapsed().as_secs() > 120 {
            panic!("embedding model did not load");
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let mut rows: Vec<(String, f32, String)> = Vec::new();
    for line in std::fs::read_to_string(path).expect("read").lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() != 3 {
            continue;
        }
        let fact = app_lib::embed_router::meaning(parts[1]).expect("embed");
        let point = app_lib::embed_router::meaning(parts[2]).expect("embed");
        let sim = cosine(&fact, &point);
        println!("{:.3}\t{}\t{}", sim, parts[0], parts[2]);
        rows.push((parts[0].to_string(), sim, parts[2].to_string()));
    }
    let fillers = rows.iter().filter(|r| r.0 == "filler").count();
    let goods = rows.iter().filter(|r| r.0 == "good").count();
    for t in [0.30, 0.35, 0.40, 0.45, 0.50, 0.55, 0.60, 0.65] {
        let caught = rows.iter().filter(|r| r.0 == "filler" && r.1 < t).count();
        let lost = rows.iter().filter(|r| r.0 == "good" && r.1 < t).count();
        println!("THRESHOLD {t:.2}: filler dropped {caught}/{fillers}, good dropped {lost}/{goods}");
    }
}
