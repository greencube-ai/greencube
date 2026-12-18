//! Does a message's prompt start with the instructions snapshot? The snapshot
//! is the shared start of the read-ahead samples; a prompt that does not begin
//! with ALL of its tokens cannot use it and is read from nothing.
//!
//! cargo run --release --example probe_snapshot_match -- <engine.gguf> "<message>"...

use app_lib::llm_text::ModelText;
use app_lib::llm_text::AddBos;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("engine");
    let loaded = app_lib::runtime::load_model(&path).expect("load");
    let samples: Vec<_> = app_lib::commands::chat_instruction_samples(&loaded.model, &path, 4_096)
        .iter()
        .map(|p| loaded.model.str_to_token(p, AddBos::Always).unwrap())
        .collect();
    let first = &samples[0];
    let shared = samples[1..]
        .iter()
        .map(|o| first.iter().zip(o).take_while(|(a, b)| a == b).count())
        .min()
        .unwrap();
    println!("snapshot: {shared} tokens, from {} samples", samples.len());
    for message in args {
        let prompt = app_lib::commands::chat_prompt_for_bench(&loaded.model, &path, &message, 4_096);
        let tokens = loaded.model.str_to_token(&prompt, AddBos::Always).unwrap();
        let same = tokens.iter().zip(&first[..shared]).take_while(|(a, b)| a == b).count();
        let mut decoder = encoding_rs::UTF_8.new_decoder();
        let around: String = tokens[same.saturating_sub(6)..(same + 6).min(tokens.len())]
            .iter()
            .filter_map(|t| loaded.model.token_to_piece(*t, &mut decoder, true, None).ok())
            .collect();
        println!(
            "{} {message:?}: matches {same}/{shared}{}",
            if same == shared { "USES IT " } else { "MISSES  " },
            if same == shared { String::new() } else { format!(" — parts at {around:?}") }
        );
    }
}
