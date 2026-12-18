//! Standalone probe for the UIA view function.
//!
//! Run with:    cargo run --example uia_probe --release
//!
//! Open Calculator first, then run this. The probe gives you a 5-second
//! window to switch focus to Calculator, then walks the UIA tree of the
//! foreground window twice. Both views are printed; the second is diffed
//! against the first to verify stable id round-trip.

use std::collections::HashSet;
use std::thread;
use std::time::Duration;

use app_lib::uia::{initialize_com, view_active_window, ComInitStatus};

fn main() {
    println!("=== GreenCube UIA probe ===");
    println!();

    // ── COM init on the main thread ─────────────────────────────────────
    println!("[main thread] CoInitializeEx(STA)...");
    match initialize_com() {
        Ok(ComInitStatus::FreshlyInitialized) => {
            println!("    OK — S_OK (apartment was uninitialized, now STA)")
        }
        Ok(ComInitStatus::AlreadyStaThread) => {
            println!("    OK — S_FALSE (this thread was already STA)")
        }
        Err(e) => {
            eprintln!("    FAIL: {e}");
            std::process::exit(1);
        }
    }
    println!();

    // ── Also test from a freshly spawned thread (matches what the agent
    //    loop will do in production via Tauri's worker pool) ─────────────
    println!("[spawned thread] CoInitializeEx(STA)...");
    let spawn_handle =
        thread::spawn(|| -> Result<ComInitStatus, anyhow::Error> { initialize_com() });
    match spawn_handle.join() {
        Ok(Ok(status)) => println!("    OK — {status:?}"),
        Ok(Err(e)) => {
            eprintln!("    FAIL: {e}");
            std::process::exit(1);
        }
        Err(_) => {
            eprintln!("    FAIL: thread panicked");
            std::process::exit(1);
        }
    }
    println!();

    // ── Countdown so the human can focus the target window ──────────────
    println!("Switch focus to the window you want to inspect. Walking in 5s...");
    for n in (1..=5).rev() {
        print!("  {n}...\r");
        use std::io::Write;
        std::io::stdout().flush().ok();
        thread::sleep(Duration::from_secs(1));
    }
    println!("                ");

    // ── Walk #1 ─────────────────────────────────────────────────────────
    println!("=== Walk #1 ===");
    let snap1 = match view_active_window() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("FAIL: {e}");
            std::process::exit(1);
        }
    };
    println!(
        "(elements: {}, truncated: {})",
        snap1.elements.len(),
        snap1.truncated
    );
    println!();
    print!("{}", snap1.text);
    println!();

    // Wait briefly so any animation / event hookups settle, then walk again.
    thread::sleep(Duration::from_millis(500));

    // ── Walk #2 ─────────────────────────────────────────────────────────
    println!("=== Walk #2 (500ms later, same foreground) ===");
    let snap2 = match view_active_window() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("FAIL: {e}");
            std::process::exit(1);
        }
    };
    println!(
        "(elements: {}, truncated: {})",
        snap2.elements.len(),
        snap2.truncated
    );
    println!();

    // ── ID stability diff ───────────────────────────────────────────────
    let ids1: HashSet<&String> = snap1.elements.keys().collect();
    let ids2: HashSet<&String> = snap2.elements.keys().collect();

    let only_in_1: Vec<&&String> = ids1.difference(&ids2).collect();
    let only_in_2: Vec<&&String> = ids2.difference(&ids1).collect();
    let in_both = ids1.intersection(&ids2).count();

    println!("=== ID stability ===");
    println!(
        "  walk1 ids: {}    walk2 ids: {}    intersection: {}",
        ids1.len(),
        ids2.len(),
        in_both
    );
    if only_in_1.is_empty() && only_in_2.is_empty() {
        println!("  STABLE ✓ — every id present in walk #1 was also in walk #2");
    } else {
        println!("  UNSTABLE ✗");
        if !only_in_1.is_empty() {
            println!(
                "    {} ids present in walk #1 but missing from walk #2:",
                only_in_1.len()
            );
            for id in only_in_1.iter().take(20) {
                println!("      {id}");
            }
        }
        if !only_in_2.is_empty() {
            println!(
                "    {} ids present in walk #2 but new (not in walk #1):",
                only_in_2.len()
            );
            for id in only_in_2.iter().take(20) {
                println!("      {id}");
            }
        }
    }
}
