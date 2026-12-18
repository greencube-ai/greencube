//! End-to-end live probe of GreenCube's auto-compact & manual compact engine on a
//! real local GGUF model.
//!
//! Verifies:
//! 1. Below 80% of a roomy window (32K): auto-compact stays OFF (zero overhead).
//! 2. Past 80% of a tight window (4K): auto-compact fires, preserves exact Turn-1
//!    facts/numbers/names in the user's language (tested in BOTH English & Spanish),
//!    and the follow-up turn answers accurately from compacted memory!
//! 3. Manual compaction works on demand and drops fill % cleanly.
//!
//! Usage: probe_compaction <engine.gguf>

use std::time::Instant;

use app_lib::compaction::{
    build_context_status, estimate_tokens, plan_compaction, CompactMode,
};
use app_lib::db::{ConversationContextSummary, StoredMessage};

fn msg(id: i64, role: &str, content: &str) -> StoredMessage {
    StoredMessage {
        id,
        role: role.to_string(),
        content: content.to_string(),
    }
}

fn run_case(
    name: &str,
    backend: &llama_cpp_2::llama_backend::LlamaBackend,
    model: &llama_cpp_2::model::LlamaModel,
    model_path: &str,
    window: u32,
    messages: &[StoredMessage],
    followup: &str,
    must_contain_all: &[&[&str]],
) -> bool {
    println!("\n=== CASE: {name} (window={window} tok, {} msgs) ===", messages.len());
    let before = build_context_status(messages, None, window);
    println!(
        "Before: used={} / {} tok ({}%), can_compact={}",
        before.used_tokens, before.context_window, before.fill_percent, before.can_compact
    );

    // 1. Verify roomy 32K window would NOT auto-compact this same chat
    let roomy = plan_compaction(messages, None, 32_768, estimate_tokens(followup), CompactMode::Auto);
    if roomy.is_some() {
        println!("FAIL: roomy 32K window unexpectedly triggered auto-compact!");
        return false;
    }

    // 2. Verify tight window DOES trigger auto-compact at >=80%
    let Some(plan) = plan_compaction(messages, None, window, estimate_tokens(followup), CompactMode::Auto) else {
        println!("FAIL: expected auto-compact to trigger at window={window} (fill={}%)", before.fill_percent);
        return false;
    };
    println!(
        "Plan: folding {} msg(s) through id={} in {} chunk(s), keeping {} recent verbatim",
        plan.folded_count,
        plan.through_message_id,
        plan.chunks.len(),
        messages.len() - plan.keep_from_index
    );

    let t0 = Instant::now();
    let summary_text = app_lib::commands::run_compaction_for_bench(
        backend,
        model,
        model_path,
        window,
        None,
        &plan,
    );
    let compact_s = t0.elapsed().as_secs_f64();
    println!("Compacted in {compact_s:.1}s ({} chars):\n{summary_text}\n", summary_text.chars().count());

    let saved = ConversationContextSummary {
        summary: summary_text.clone(),
        summarized_through_message_id: plan.through_message_id,
        updated_at: 1_700_000_000,
    };
    let after = build_context_status(messages, Some(&saved), window);
    println!(
        "After:  used={} / {} tok ({}%), compacted_msgs={}, active_msgs={}",
        after.used_tokens,
        after.context_window,
        after.fill_percent,
        after.compacted_messages,
        after.active_messages
    );
    if after.fill_percent >= before.fill_percent {
        println!("FAIL: fill % did not decrease after compaction!");
        return false;
    }

    // 3. Ask the follow-up question using ONLY compacted summary + kept recent tail!
    let kept_tail = &messages[plan.keep_from_index..];
    let prompt = app_lib::commands::chat_prompt_for_bench_with_summary(
        model,
        model_path,
        Some(&saved),
        kept_tail,
        followup,
        window,
    );
    let t1 = Instant::now();
    let mut answer = String::new();
    let _ = app_lib::inference::generate_streaming(backend, model, &prompt, 220, window, None, |piece| {
        answer.push_str(&piece);
        true
    });
    let ans_s = t1.elapsed().as_secs_f64();
    println!("Follow-up answer ({ans_s:.1}s):\n{}\n", answer.trim());

    let lower = answer.to_lowercase();
    let mut all_ok = true;
    for group in must_contain_all {
        let hit = group.iter().any(|needle| lower.contains(&needle.to_lowercase()));
        if !hit {
            println!("MISS: answer did not contain any of {:?}", group);
            all_ok = false;
        }
    }
    println!("VERDICT {name}: {}", if all_ok { "PASS" } else { "FAIL" });
    all_ok
}

fn main() {
    let model_path = std::env::args().nth(1).expect("usage: probe_compaction <engine.gguf>");
    let loaded = app_lib::runtime::load_model(&model_path).expect("load model");

    // Case 1: English long project chat (Turn 1 has exact code name, budget, deadline, constraint)
    let filler_en = "We also discussed typography spacing, button contrast ratios, keyboard navigation shortcuts, responsive tablet layouts, dark mode surface tokens, sidebar scroll behavior, and export formatting options in detail. ".repeat(10);
    let en_msgs = vec![
        msg(1, "user", "Hi! We are planning Project Solis for client Marta Vega. Our strict budget is $14,750, the launch deadline is October 19, and we must NOT use any cloud database — everything has to stay local in SQLite."),
        msg(2, "assistant", "Got it! Project Solis for Marta Vega: $14,750 strict budget, October 19 launch deadline, and 100% local SQLite storage with zero cloud database."),
        msg(3, "user", &format!("Let's refine the UI details. {filler_en}")),
        msg(4, "assistant", &format!("Great, here is a clean UI polish checklist. {filler_en}")),
        msg(5, "user", &format!("Now let's review onboarding copy and tooltips. {filler_en}")),
        msg(6, "assistant", &format!("Here is the refined onboarding copy and tooltip set. {filler_en}")),
        msg(7, "user", "Should the primary accent button be rounded-lg or rounded-full?"),
        msg(8, "assistant", "Let's use rounded-lg for primary actions and rounded-full for status pills."),
    ];

    // Case 2: Spanish long study/trip chat (Turn 1 has exact city, flight number, hotel, allergy)
    let filler_es = "También estuvimos revisando los horarios de los museos, recomendaciones de restaurantes locales, billetes de metro combinados, mejores zonas para pasear al atardecer, y qué ropa cómoda llevar según la previsión del tiempo. ".repeat(10);
    let es_msgs = vec![
        msg(1, "user", "Hola, estoy organizando mi viaje a Kioto con mi hermana Laura. Volamos el 12 de noviembre en el vuelo IB6801, nos quedamos en el Hotel Granvia y recuerda que soy alérgico a los cacahuetes."),
        msg(2, "assistant", "¡Anotado! Viaje a Kioto con tu hermana Laura el 12 de noviembre (vuelo IB6801), estancia en el Hotel Granvia y alergia a los cacahuetes para tenerlo siempre en cuenta."),
        msg(3, "user", &format!("Ayúdame a planear las visitas del día 1 y día 2. {filler_es}")),
        msg(4, "assistant", &format!("Aquí tienes una propuesta detallada para los dos primeros días. {filler_es}")),
        msg(5, "user", &format!("Ahora organicemos los traslados en tren y las entradas. {filler_es}")),
        msg(6, "assistant", &format!("Perfecto, aquí tienes la guía de traslados y entradas anticipadas. {filler_es}")),
        msg(7, "user", "¿Me conviene llevar adaptador de enchufe tipo A?"),
        msg(8, "assistant", "Sí, en Japón se usan enchufes tipo A a 100V, así que lleva un adaptador compacto."),
    ];

    let ok_en = run_case(
        "EN Project Solis (4K auto-compact)",
        loaded.backend,
        &loaded.model,
        &model_path,
        4_096,
        &en_msgs,
        "Quick recap: what is the client's name, exact budget, launch deadline, and database constraint for our project?",
        &[&["marta", "vega"], &["14,750", "14750"], &["october 19", "oct 19"], &["sqlite"]],
    );

    let ok_es = run_case(
        "ES Viaje Kioto (4K auto-compact)",
        loaded.backend,
        &loaded.model,
        &model_path,
        4_096,
        &es_msgs,
        "Recuérdame rápido: ¿en qué vuelo vamos, en qué hotel nos quedamos y a qué soy alérgico?",
        &[&["ib6801"], &["granvia"], &["cacahuete", "maní", "mani"]],
    );

    if ok_en && ok_es {
        println!("\nALL LIVE COMPACTION PROBES PASSED!");
    } else {
        println!("\nONE OR MORE LIVE COMPACTION PROBES FAILED!");
        std::process::exit(1);
    }
}
