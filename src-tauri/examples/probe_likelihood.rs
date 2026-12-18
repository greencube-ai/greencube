//! How likely an engine finds each line, token by token: a check on the
//! spelling repair's scoring. One line per argument after the engine.
//!
//! cargo run --release --example probe_likelihood -- <engine.gguf> "line one" "line two"

fn main() {
    let mut args = std::env::args().skip(1);
    let model_path = args.next().expect("engine");
    let loaded = app_lib::runtime::load_model(&model_path).expect("load");
    for line in args {
        let (total, pieces) = app_lib::spelling::likelihood_for_probe(loaded.backend, &loaded.model, &model_path, &line);
        println!("{total:>8.2}  {line:?}\n          {pieces}");
    }
}
