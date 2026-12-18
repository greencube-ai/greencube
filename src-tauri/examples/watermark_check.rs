//! watermark_check mark <in.png> <out.png>  |  watermark_check read <file.png>…
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("mark") => {
            std::fs::copy(&args[1], &args[2]).expect("copy");
            app_lib::watermark::mark_png(std::path::Path::new(&args[2])).expect("mark");
            println!("marked {}", args[2]);
        }
        Some("read") => {
            for path in &args[1..] {
                println!("{path}: {:?}", app_lib::watermark::png_is_marked(std::path::Path::new(path)));
            }
        }
        _ => eprintln!("watermark_check mark <in> <out> | read <files>"),
    }
}
