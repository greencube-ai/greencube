//! Does asking the engine to route grow memory call after call? Prints this
//! process's memory every 10 calls.
//!
//! probe_route_memory <engine.gguf> [calls]

fn rss_mb() -> f64 {
    let mut sys = sysinfo::System::new();
    let pid = sysinfo::get_current_pid().expect("pid");
    sys.refresh_process(pid);
    sys.process(pid).map(|p| p.memory() as f64 / 1_048_576.0).unwrap_or(0.0)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let engine = args.next().expect("engine");
    let calls: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(60);
    let loaded = app_lib::runtime::load_model(&engine).expect("load");
    println!("loaded: {:.0} MB", rss_mb());
    if std::env::var("CHAT_FIRST").is_ok() {
        let prompt = app_lib::commands::chat_prompt_for_bench(&loaded.model, &engine, "Explain how rainbows form.", 4_096);
        let _ = app_lib::inference::generate_streaming(loaded.backend, &loaded.model, &prompt, 64, 4_096, None, |_| true);
        println!("after one chat answer: {:.0} MB", rss_mb());
    }
    let topics = ["the weather in Rome", "photosynthesis", "a python script", "a cat picture", "bitcoin", "the Roman empire"];
    for i in 1..=calls {
        let message = format!("tell me about {} number {i}", topics[i % topics.len()]);
        let _ = app_lib::inference::classify_route_with(loaded.backend, &loaded.model, &message, 4_096);
        if i % 10 == 0 {
            println!("after {i:>3} calls: {:.0} MB", rss_mb());
        }
    }
}
