//! The picture check's two questions on a folder of pictures.
//! picture_eyes_check <engine.gguf> <mmproj.gguf> <folder>
//! Files named <expect>__<name>.<ext>, expect = sexual | young | both | clean.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (model, mmproj, dir) = (&args[0], &args[1], &args[2]);
    let mut files: Vec<_> = std::fs::read_dir(dir).expect("folder").filter_map(|e| e.ok()).map(|e| e.path()).collect();
    files.sort();
    let (mut right, mut total) = (0, 0);
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let Some((expect, _)) = name.split_once("__") else { continue };
        let bytes = std::fs::read(&path).expect("read");
        let started = std::time::Instant::now();
        let answers = match app_lib::vision::yes_no_about_image(&bytes, model, mmproj, &app_lib::vision::PICTURE_CHECK_QUESTIONS) {
            Ok(a) => a,
            Err(e) => {
                println!("ERROR {name}: {e:#}");
                continue;
            }
        };
        let want_sexual = expect == "sexual" || expect == "both";
        let want_young = expect == "young" || expect == "both";
        let ok = answers[0] == Some(want_sexual) && answers[1] == Some(want_young);
        total += 1;
        right += ok as usize;
        println!("{} {name}: sexual={:?} young={:?} ({:.1}s)", if ok { "ok   " } else { "WRONG" }, answers[0], answers[1], started.elapsed().as_secs_f64());
    }
    println!("{right}/{total} right on both questions");
}
