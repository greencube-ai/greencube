// HTML-artifact feasibility benchmark: can Gemma 4 E4B (local 4B) reliably
// produce clean, self-contained, working HTML? This decides whether the
// "Claude-style mini-website" artifact is buildable on-device or needs a
// document fallback.
//
// Run (writes rendered .html files you can open in a browser):
//   cargo test --test html_bench -- --ignored --nocapture
//
// Requires gemma4-e4b present in the models dir.

use std::io::Write;

struct Case {
    name: &'static str,
    interactive: bool,
    instruction: &'static str,
}

const CASES: &[Case] = &[
    // The real-world failure case: the first water-cycle attempt scattered
    // absolutely-positioned labels with no arrows or order. The layout-discipline
    // rule must produce an ordered, connected flow.
    Case {
        name: "water-cycle-poster",
        interactive: true,
        instruction: "an interactive revision poster for the water cycle: the four stages (evaporation, \
            condensation, precipitation, collection) IN ORDER as a connected flow with arrows between them, a one-line \
            explanation on each stage, and clicking a stage reveals a longer description.",
    },
];

fn build_prompt(c: &Case) -> String {
    let interactivity = if c.interactive {
        "Include any needed JavaScript inline in a <script> tag."
    } else {
        "No JavaScript is needed."
    };
    // Gemma chat format.
    format!(
        "<start_of_turn>user\nYou are an expert front-end developer. Output ONE complete, self-contained HTML \
         document and NOTHING else — no explanation, no markdown fences. Requirements:\n\
         - Start with <!DOCTYPE html>.\n\
         - Put ALL CSS inline in a single <style> tag in the <head>.\n\
         - {interactivity}\n\
         - Do NOT link or import any external file, font, image URL, script, or stylesheet — everything must be inline so it works fully offline.\n\
         - Make it genuinely nice-looking (spacing, colors, rounded corners, a readable font stack).\n\
         - LAYOUT DISCIPLINE: build the page from stacked sections with flexbox/grid — NEVER scatter boxes \
           around the page with position:absolute. For any process, cycle, or sequence, lay the stages out IN \
           THEIR REAL ORDER as connected cards — a row or column with a visible arrow between each stage and a \
           one-line explanation inside each card — so the flow reads at a glance. Decorations only INSIDE cards, never floating.\n\n\
         Build this: {instruction}<end_of_turn>\n<start_of_turn>model\n",
        interactivity = interactivity,
        instruction = c.instruction,
    )
}

fn extract_html(raw: &str) -> String {
    // Strip accidental ```html fences and any prose before <!DOCTYPE/<html.
    let mut s = raw.trim().to_string();
    if let Some(i) = s.find("```") {
        // take content of the first fenced block if present
        let after = &s[i + 3..];
        let after = after.strip_prefix("html").unwrap_or(after);
        if let Some(end) = after.find("```") {
            s = after[..end].trim().to_string();
        } else {
            s = after.trim().to_string();
        }
    }
    let lower = s.to_lowercase();
    if let Some(i) = lower.find("<!doctype").or_else(|| lower.find("<html")) {
        s = s[i..].to_string();
    }
    s
}

fn score(html: &str, c: &Case) -> (u32, u32, String) {
    let l = html.to_lowercase();
    let mut passed = 0u32;
    let mut total = 0u32;
    let mut notes = Vec::new();
    let mut check = |cond: bool, label: &str| {
        total += 1;
        if cond {
            passed += 1;
        } else {
            notes.push(format!("FAIL {label}"));
        }
    };
    check(
        l.contains("<!doctype") || l.contains("<html"),
        "has_html_root",
    );
    check(l.contains("</html>"), "complete_closing");
    check(l.contains("<style"), "has_inline_css");
    // Self-contained: no external http(s) resources (data: URIs are fine).
    let external = l.matches("http://").count() + l.matches("https://").count();
    check(external == 0, "no_external_urls");
    check(
        !l.contains("src=\"http") && !l.contains("href=\"http") && !l.contains("@import"),
        "no_remote_assets",
    );
    if c.interactive {
        check(l.contains("<script"), "has_script");
    }
    // Rough tag balance for the main container.
    let opens = l.matches("<div").count();
    let closes = l.matches("</div>").count();
    check(
        opens > 0 && (opens as i64 - closes as i64).abs() <= 1,
        "div_balance",
    );
    (passed, total, notes.join("; "))
}

#[test]
#[ignore]
fn benchmark_gemma_html_artifacts() {
    let entry = app_lib::models::MODELS
        .iter()
        .find(|m| m.id == "gemma4-e4b")
        .expect("gemma4-e4b in registry");
    let path = app_lib::models::installed_path(entry).expect("gemma4-e4b installed");
    let loaded = app_lib::runtime::load_model(&path.to_string_lossy()).expect("load model");

    let out_dir = std::path::Path::new("html_bench_out");
    let _ = std::fs::create_dir_all(out_dir);

    let mut grand_pass = 0u32;
    let mut grand_total = 0u32;
    for c in CASES {
        let prompt = build_prompt(c);
        let started = std::time::Instant::now();
        let raw =
            app_lib::inference::generate_with(loaded.backend, &loaded.model, &prompt, 2200, 4096)
                .expect("generate");
        let secs = started.elapsed().as_secs();
        let html = extract_html(&raw);
        let (pass, total, notes) = score(&html, c);
        grand_pass += pass;
        grand_total += total;

        let file = out_dir.join(format!("{}.html", c.name));
        let mut f = std::fs::File::create(&file).unwrap();
        f.write_all(html.as_bytes()).unwrap();

        println!("\n===== {} ({}s, {} chars) =====", c.name, secs, html.len());
        println!("SCORE {pass}/{total}   {notes}");
        println!("saved -> {}", file.display());
        let head: String = html.chars().take(200).collect();
        println!("head: {head}");
    }
    println!("\n######## OVERALL: {grand_pass}/{grand_total} checks passed ########");
    println!("Open src-tauri/html_bench_out/*.html in a browser to eyeball quality.");
}
