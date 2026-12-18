//! Print the chat prompt GreenCube builds for one message, to see exactly
//! what an engine is told. `cargo run --release --example print_chat_prompt
//! -- <engine.gguf> "<message>"`

fn main() {
    let mut args = std::env::args().skip(1);
    let model_path = args.next().expect("usage: print_chat_prompt <engine.gguf> <message>");
    let message = args.next().expect("message");
    let loaded = app_lib::runtime::load_model(&model_path).expect("load");
    let prompt = app_lib::commands::chat_prompt_for_bench(&loaded.model, &model_path, &message, 4_096);
    println!("{prompt}");
}
