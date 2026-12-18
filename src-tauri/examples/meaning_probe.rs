//! meaning_probe <lang code> <topic> <message>: which meaning of a listed name the message points to.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let lang = app_lib::app_lang::of(&args[3]);
    println!("{:?}", app_lib::deck_facts::meaning_of(&args[2], &args[3], lang));
}
