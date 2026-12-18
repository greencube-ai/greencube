// Dev probe: what does our PPTX extractor actually hand the model?
// Run: GC_PPTX="C:\path\deck.pptx" cargo test --test pptx_probe -- --ignored --nocapture
#[test]
#[ignore]
fn probe_real_pptx() {
    let path = std::env::var("GC_PPTX").expect("set GC_PPTX");
    let bytes = std::fs::read(&path).expect("read pptx");
    match app_lib::commands::extract_pptx(bytes) {
        Ok(res) => {
            println!("unsupported={} reason={}", res.unsupported, res.reason);
            println!("--- {} chars ---", res.text.chars().count());
            println!("{}", res.text.chars().take(1400).collect::<String>());
        }
        Err(e) => println!("ERR {e}"),
    }
}
