//! What the chat does with each message about drawings, as the app runs today. Lines of `label<TAB>language<TAB>message`
//! with the labels draw, picture and none.
//! drawing_check <set.tsv>
fn main() {
    let path = std::env::args().nth(1).expect("a set");
    let set = std::fs::read_to_string(&path).expect("read the set");
    std::env::set_var("GREENCUBE_SUBJECTS_NOW", "1");
    app_lib::embed_router::start_loading(true);
    let started = std::time::Instant::now();
    while !app_lib::embed_router::subjects_ready() {
        assert!(started.elapsed().as_secs() < 180, "the meaning model did not load");
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    for line in set.lines() {
        let row: Vec<&str> = line.splitn(3, '\t').collect();
        if row.len() != 3 {
            continue;
        }
        let began = std::time::Instant::now();
        let (by_code, teaching, picture, visual, fits) = app_lib::commands::drawing_steps_for_bench(row[2]);
        let ms = began.elapsed().as_secs_f64() * 1000.0;
        let head = app_lib::embed_router::diagram_asked(row[2]) == Some(true);
        let got = if by_code || teaching { "draw" } else if picture { "picture" } else { "none" };
        println!("{}\t{}\t{got}\tcode={by_code}\tteach={teaching}\tvisual={visual}\thead={head}\tfits={fits}\t{ms:.0}ms\t{}", row[0], row[1], row[2]);
    }
}
