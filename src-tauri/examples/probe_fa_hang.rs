//! One trial of the flash-attention hang check: load an engine the way the app
//! does, then three workloads through the app's own chat prompt and generation
//! (a short question with a long answer, a long report with a one-line answer,
//! the same report with a long answer). Prints one line per workload and a
//! total. A hang inside the graphics driver cannot be stopped from inside, so
//! the driver script (night-1019-fa.ps1) gives each trial a time limit.
//!
//! GREENCUBE_KV=f16 (the 16-bit path for every engine) and GREENCUBE_FA=on|off
//! choose the setting; unset is what the app does today.
//!
//! cargo run --release --example probe_fa_hang -- <engine.gguf>

use std::time::Instant;

const REPORT_PARAGRAPH: &str = "In the third quarter the regional cooperative expanded its delivery network to four new towns, \
hired eleven drivers, and replaced two refrigerated vans that had failed inspection. Sales of fresh produce rose by \
nine percent while dairy sales fell slightly because a supplier changed its packaging and stores reduced their orders \
for two weeks. The board approved a pilot programme with three local schools, delivering fruit boxes twice a week, \
and asked the operations team to report on fuel costs, which rose faster than expected after the summer. ";

fn main() {
    let model_path = std::env::args().nth(1).expect("engine");
    let started = Instant::now();
    let loaded = app_lib::runtime::load_model(&model_path).expect("load");
    println!("load {:.1}s", started.elapsed().as_secs_f64());
    let report = REPORT_PARAGRAPH.repeat(14);
    let workloads = [
        ("short-long", "Explain in detail how the water cycle works, step by step.".to_string(), 400u32),
        ("long-short", format!("{report}\n\nSummarise this report in one sentence."), 60),
        ("long-long", format!("{report}\n\nWrite a detailed analysis of this report: what went well, what went badly, and what the board should do next."), 400),
    ];
    let mut total = 0.0;
    for (name, message, max_tokens) in workloads {
        let prompt = app_lib::commands::chat_prompt_for_bench(&loaded.model, &model_path, &message, 4_096);
        let t = Instant::now();
        let mut written = 0usize;
        let result = app_lib::inference::generate_streaming(loaded.backend, &loaded.model, &prompt, max_tokens, 4_096, None, |_| {
            written += 1;
            true
        });
        let secs = t.elapsed().as_secs_f64();
        total += secs;
        println!("{name} {secs:.1}s pieces {written} {}", if result.is_ok() { "ok" } else { "ERROR" });
    }
    println!("TOTAL {total:.1}s");
}
