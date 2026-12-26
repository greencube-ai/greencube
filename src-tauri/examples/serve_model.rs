//! GreenCube's model server for coding agents, without the app: the same
//! server code (`model_server::serve`) with a model loaded from a file, and the
//! window the app would give it on this PC. For trying agents against a model
//! end to end and timing them.
//!
//! cargo run --release --example serve_model -- <engine.gguf> [port] [window]

use std::net::{Ipv4Addr, TcpListener};
use std::sync::Arc;

use app_lib::model_server::{self, ModelHost, Served};
use app_lib::runtime::LoadedLlama;

struct FileModel {
    loaded: LoadedLlama,
    path: String,
    n_ctx: u32,
    /// One reply at a time, as in the app.
    turn: std::sync::Mutex<()>,
}

impl ModelHost for FileModel {
    fn lend(&self, reply: &mut dyn FnMut(&Served)) -> Result<(), String> {
        let _turn = self.turn.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        reply(&Served { backend: self.loaded.backend, model: &self.loaded.model, n_ctx: self.n_ctx, file: &self.path });
        Ok(())
    }
}

/// The server's own log lines (prompt size, tokens, finish), on stderr with the time.
struct Stderr;

impl log::Log for Stderr {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }
    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) && record.target().starts_with("app_lib") {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            eprintln!("[{now:.1}] {}", record.args());
        }
    }
    fn flush(&self) {}
}

fn main() {
    let _ = log::set_logger(&Stderr).map(|()| log::set_max_level(log::LevelFilter::Info));
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("usage: serve_model <engine.gguf> [port] [window]");
    let port: u16 = args.next().and_then(|p| p.parse().ok()).unwrap_or(model_server::DEFAULT_PORT);
    let loaded = app_lib::runtime::load_model(&path).expect("model load failed");
    let use_gpu = !matches!(loaded.acceleration, app_lib::runtime::AccelerationMode::Cpu);
    app_lib::inference::load_mtp_companion(loaded.backend, &loaded.model, &path, use_gpu);
    let n_ctx = args.next().and_then(|w| w.parse().ok()).unwrap_or_else(|| app_lib::commands::ctx_size_for(&path));
    let window = app_lib::inference::window_now(&loaded.model, n_ctx);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).expect("port taken");
    println!("serving {path} on http://127.0.0.1:{port}/v1 (window {n_ctx}, usable now {window}, {:?})", loaded.acceleration);
    model_server::serve(listener, Arc::new(FileModel { loaded, path, n_ctx, turn: std::sync::Mutex::new(()) }));
}
