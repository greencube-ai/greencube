// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    // Sidecar dispatch: when relaunched as `app --vision-worker <model> <mmproj>`,
    // this process is a disposable vision worker, not the app. It reads image
    // bytes on stdin, prints the caption to stdout, and exits. A ggml
    // out-of-memory ABORT (uncatchable in-process) then kills only this child —
    // the main app sees a bad exit code and shows a friendly error instead of
    // vanishing. This is the load-bearing wall of the never-crash design.
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 4 && args[1] == "--vision-worker" {
        std::process::exit(app_lib::vision::run_vision_worker(&args[2], &args[3]));
    }
    // The picture check: `app --vision-check <model> <mmproj>`, picture on stdin.
    if args.len() >= 4 && args[1] == "--vision-check" {
        std::process::exit(app_lib::vision::run_vision_check(&args[2], &args[3]));
    }
    // Resident-media self-test (CI verification of the zero-reload tier):
    // app --media-selftest <model> <mmproj> <file> [file...]
    if args.len() >= 5 && args[1] == "--media-selftest" {
        std::process::exit(app_lib::vision::run_media_selftest(
            &args[2],
            &args[3],
            &args[4..],
        ));
    }

    app_lib::run();
}
