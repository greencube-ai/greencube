//! Can a small classifier on the embedding model catch the agent asks the word rules miss,
//! without starting agents it should not? Trains on some sets, tests on another it never saw.
//! agent_intent_eval <train.json>... -- <test.json>
const LABELS: [&str; 5] = ["none", "tidy", "files", "mail_read", "mail_reply"];

fn rules(text: &str, home: &std::path::Path) -> &'static str {
    if app_lib::mail_agent::reply_asked(text).is_some() { "mail_reply" }
    else if app_lib::mail_agent::asked(text).is_some() { "mail_read" }
    else if app_lib::folder_tidy::folder_asked(text, home).is_some() { "tidy" }
    else if app_lib::files_agent::asked(text).is_some() { "files" }
    else { "none" }
}

fn load(path: &str) -> Vec<(String, usize)> {
    let set: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(path).expect("read")).expect("json");
    set.iter().map(|i| (i["text"].as_str().unwrap_or("").to_string(), LABELS.iter().position(|l| *l == i["expect"].as_str().unwrap_or("none")).unwrap_or(0))).collect()
}

fn softmax(z: &[f32]) -> Vec<f32> {
    let m = z.iter().cloned().fold(f32::MIN, f32::max);
    let e: Vec<f32> = z.iter().map(|v| (v - m).exp()).collect();
    let s: f32 = e.iter().sum();
    e.iter().map(|v| v / s).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let split = args.iter().position(|a| a == "--").expect("-- before the test set");
    let train: Vec<(String, usize)> = args[..split].iter().flat_map(|p| load(p)).collect();
    let test: Vec<(String, usize)> = load(&args[split + 1]);
    app_lib::embed_router::start_loading(true);
    let t0 = std::time::Instant::now();
    while !app_lib::embed_router::ready() { if t0.elapsed().as_secs() > 120 { panic!("no embedder") } std::thread::sleep(std::time::Duration::from_millis(200)); }
    let embed = |t: &str| app_lib::embed_router::for_classifier(t).expect("embed");
    let xtr: Vec<Vec<f32>> = train.iter().map(|(t, _)| embed(t)).collect();
    let xte: Vec<Vec<f32>> = test.iter().map(|(t, _)| embed(t)).collect();
    let d = xtr[0].len();
    let k = LABELS.len();
    let mut w = vec![vec![0f32; d]; k];
    let mut b = vec![0f32; k];
    for _epoch in 0..400 {
        for (x, &(_, y)) in xtr.iter().zip(&train) {
            let z: Vec<f32> = (0..k).map(|c| b[c] + w[c].iter().zip(x).map(|(a, v)| a * v).sum::<f32>()).collect();
            let p = softmax(&z);
            for c in 0..k {
                let g = p[c] - if c == y { 1.0 } else { 0.0 };
                for j in 0..d { w[c][j] -= 0.05 * (g * x[j] + 1e-4 * w[c][j]); }
                b[c] -= 0.05 * g;
            }
        }
    }
    // WRITE_WEIGHTS=<path.rs>: the classifier just trained, as the app's agent_intent_weights.rs.
    if let Some(out) = std::env::var_os("WRITE_WEIGHTS") {
        let mut text = String::from("//! Written by examples/agent_intent_eval (WRITE_WEIGHTS): which agent a message asks for,
//! a softmax over EmbeddingGemma classification vectors. Labels: none, tidy, files, mail_read, mail_reply.
");
        text.push_str(&format!("pub const DIM: usize = {d};
pub const BIAS: [f32; 5] = {:?};
pub const WEIGHTS: [[f32; DIM]; 5] = [
", b));
        for row in &w { text.push_str(&format!("    {:?},
", row)); }
        text.push_str("];
");
        std::fs::write(out, text).expect("write weights");
    }
    let home = std::env::temp_dir().join("gc-triggers-home");
    for n in ["Downloads", "Desktop", "Documents"] { std::fs::create_dir_all(home.join(n)).unwrap(); }
    for floor in [0.5f32, 0.6, 0.7, 0.8, 0.9] {
        let (mut right_c, mut fs_c, mut miss_c, mut right_both, mut fs_both, mut miss_both) = (0, 0, 0, 0, 0, 0);
        for (x, (text, y)) in xte.iter().zip(&test) {
            let z: Vec<f32> = (0..k).map(|c| b[c] + w[c].iter().zip(x).map(|(a, v)| a * v).sum::<f32>()).collect();
            let p = softmax(&z);
            let (best, pbest) = p.iter().enumerate().fold((0, 0f32), |acc, (i, v)| if *v > acc.1 { (i, *v) } else { acc });
            let clf = if best != 0 && pbest >= floor { best } else { 0 };
            let r = rules(text, &home);
            let both = if r != "none" { LABELS.iter().position(|l| *l == r).unwrap() } else { clf };
            for (got, right, fs, miss) in [(clf, &mut right_c, &mut fs_c, &mut miss_c), (both, &mut right_both, &mut fs_both, &mut miss_both)] {
                if got == *y { *right += 1 } else if *y == 0 { *fs += 1 } else { *miss += 1 }
            }
            if floor == 0.7 && both != *y { println!("WRONG both expect={} got={} p={pbest:.2} :: {}", LABELS[*y], LABELS[both], text.chars().take(110).collect::<String>().replace('\n', " ")); }
        }
        println!("FLOOR {floor:.1}: classifier {right_c}/{} (false starts {fs_c}, missed {miss_c}) | rules+classifier {right_both}/{} (false starts {fs_both}, missed {miss_both})", test.len(), test.len());
    }
    let (mut r_right, mut r_fs, mut r_miss) = (0, 0, 0);
    for (text, y) in &test { let r = LABELS.iter().position(|l| *l == rules(text, &home)).unwrap(); if r == *y { r_right += 1 } else if *y == 0 { r_fs += 1 } else { r_miss += 1 } }
    println!("RULES ALONE: {r_right}/{} (false starts {r_fs}, missed {r_miss})", test.len());
}
