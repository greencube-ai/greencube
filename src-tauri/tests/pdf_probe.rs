// Dev probe: what does OUR pdf-extraction path (pdf_extract crate) actually
// see in a real-world PDF? Used to diagnose "the model never saw page 2"
// reports — extraction bugs look identical to model blindness from the chat.
//
// Run: GC_PDF="C:\path\to\file.pdf" cargo test --test pdf_probe -- --ignored --nocapture
#[test]
#[ignore]
fn probe_real_pdf() {
    let path = std::env::var("GC_PDF").expect("set GC_PDF to a pdf path");
    let bytes = std::fs::read(&path).expect("read pdf");
    match pdf_extract::extract_text_from_mem(&bytes) {
        Ok(text) => {
            println!("=== extracted {} chars ===", text.chars().count());
            println!("{text}");
        }
        Err(e) => println!("=== extraction FAILED: {e} ==="),
    }
}
