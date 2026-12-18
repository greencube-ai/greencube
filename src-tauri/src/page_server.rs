//! A web page built in the Code tab, served to the browser from this computer.
//!
//! "Open" used to hand the browser the page as a file (`file://`). Browsers
//! refuse a page's own module scripts from a file, so a project whose scripts
//! import each other showed a blank page or buttons that did nothing: E2B wrote
//! every calendar app that way, 3 of 3 (2026-10-23). Served over
//! `http://127.0.0.1`, the same files load the way they would from any website.
//!
//! Deliberately small: GET and HEAD only, files only, nothing outside the
//! project folder, reachable only from this computer, and each folder behind
//! an unguessable name so another page in the browser cannot read it.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

struct Server {
    port: u16,
    /// Name in the address -> the project folder it serves.
    folders: Mutex<HashMap<String, PathBuf>>,
}

static SERVER: OnceLock<Result<Server, String>> = OnceLock::new();

fn server() -> Result<&'static Server, String> {
    SERVER
        .get_or_init(|| {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|error| error.to_string())?;
            let port = listener.local_addr().map_err(|error| error.to_string())?.port();
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    std::thread::spawn(move || {
                        let _ = answer(stream);
                    });
                }
            });
            log::info!("Code tab pages are served on 127.0.0.1:{port}");
            Ok(Server { port, folders: Mutex::new(HashMap::new()) })
        })
        .as_ref()
        .map_err(|error| format!("Could not start the page server: {error}"))
}

/// The address `page` is served at. `folder` is the project folder it belongs
/// to; only files inside it can be fetched through this address.
pub fn url_for(folder: &Path, page: &Path) -> Result<String, String> {
    let folder = folder.canonicalize().map_err(|_| "This project's folder is no longer available.".to_string())?;
    let page = page.canonicalize().map_err(|_| "This project's page is no longer available.".to_string())?;
    let relative = page.strip_prefix(&folder).map_err(|_| "That page is outside this project.".to_string())?;
    let server = server()?;
    let name = {
        let mut folders = server.folders.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match folders.iter().find(|(_, served)| **served == folder) {
            Some((name, _)) => name.clone(),
            None => {
                let name = uuid::Uuid::new_v4().simple().to_string();
                folders.insert(name.clone(), folder.clone());
                name
            }
        }
    };
    let path = relative
        .components()
        .filter_map(|part| match part {
            Component::Normal(text) => Some(percent_encode(&text.to_string_lossy())),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/");
    Ok(format!("http://127.0.0.1:{}/{name}/{path}", server.port))
}

fn answer(stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    // Read the headers; only Host matters (a page elsewhere that points a name
    // it controls at 127.0.0.1 must not be able to read the files).
    let mut host = String::new();
    let mut header_bytes = 0usize;
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line)?;
        header_bytes += read;
        if read == 0 || line == "\r\n" || line == "\n" || header_bytes > 16 * 1024 {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("host") {
                host = value.trim().to_string();
            }
        }
    }
    let mut stream = stream;
    let mut parts = request_line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let Ok(server) = server() else { return respond(&mut stream, 500, "text/plain", b"", false) };
    let host_ok = host == format!("127.0.0.1:{}", server.port) || host == format!("localhost:{}", server.port);
    if !host_ok {
        return respond(&mut stream, 403, "text/plain", b"Not allowed", true);
    }
    if method != "GET" && method != "HEAD" {
        return respond(&mut stream, 405, "text/plain", b"Not allowed", true);
    }
    match file_for(server, target) {
        Some(file) => match std::fs::read(&file) {
            Ok(bytes) => respond(&mut stream, 200, content_type(&file), &bytes, method == "GET"),
            Err(_) => respond(&mut stream, 404, "text/plain", b"Not found", true),
        },
        None => respond(&mut stream, 404, "text/plain", b"Not found", true),
    }
}

/// The file a request asks for, or None when it is not one this server gives.
fn file_for(server: &Server, target: &str) -> Option<PathBuf> {
    let path = target.split(['?', '#']).next()?.trim_start_matches('/');
    let (name, rest) = path.split_once('/').unwrap_or((path, ""));
    let folder = server.folders.lock().ok()?.get(name)?.clone();
    resolve_inside(&folder, &percent_decode(rest)?)
}

/// `relative` inside `folder`, or None if it leaves it. A folder means its
/// index.html.
fn resolve_inside(folder: &Path, relative: &str) -> Option<PathBuf> {
    let mut path = folder.to_path_buf();
    for part in relative.split('/').filter(|part| !part.is_empty()) {
        if part == "." {
            continue;
        }
        if part == ".." || part.contains(['\\', ':']) {
            return None;
        }
        path.push(part);
    }
    if path.is_dir() {
        path.push("index.html");
    }
    let real = path.canonicalize().ok()?;
    (real.starts_with(folder) && real.is_file()).then_some(real)
}

fn respond(stream: &mut TcpStream, status: u16, kind: &str, body: &[u8], send_body: bool) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Internal Server Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    if send_body {
        stream.write_all(body)?;
    }
    stream.flush()
}

fn content_type(file: &Path) -> &'static str {
    let extension = file.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match extension.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "webmanifest" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn read_all(mut stream: TcpStream) -> Vec<u8> {
        let mut body = Vec::new();
        let _ = stream.read_to_end(&mut body);
        body
    }

    fn get(url: &str, host: Option<&str>) -> (u16, Vec<u8>) {
        let rest = url.strip_prefix("http://127.0.0.1:").unwrap();
        let (port, path) = rest.split_once('/').unwrap();
        let mut stream = TcpStream::connect(("127.0.0.1", port.parse::<u16>().unwrap())).unwrap();
        let host = host.map(str::to_string).unwrap_or(format!("127.0.0.1:{port}"));
        write!(stream, "GET /{path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let reply = read_all(stream);
        let text = String::from_utf8_lossy(&reply).to_string();
        let status = text.split_whitespace().nth(1).unwrap().parse().unwrap();
        let body = text.split_once("\r\n\r\n").map(|(_, b)| b.as_bytes().to_vec()).unwrap_or_default();
        (status, body)
    }

    #[test]
    fn serves_the_page_and_its_scripts_and_nothing_outside_the_folder() {
        let outer = std::env::temp_dir().join(format!("gc-page-server-{}", uuid::Uuid::new_v4().simple()));
        let folder = outer.join("My Site");
        std::fs::create_dir_all(folder.join("src")).unwrap();
        std::fs::write(folder.join("index.html"), "<script type=\"module\" src=\"src/app.js\"></script>").unwrap();
        std::fs::write(folder.join("src").join("app.js"), "import './util.js';").unwrap();
        std::fs::write(outer.join("secret.txt"), "private").unwrap();

        let url = url_for(&folder, &folder.join("index.html")).unwrap();
        assert!(url.starts_with("http://127.0.0.1:") && url.ends_with("/index.html"));
        let (status, body) = get(&url, None);
        assert_eq!(status, 200);
        assert!(String::from_utf8_lossy(&body).contains("src/app.js"));

        let script = url.replace("index.html", "src/app.js");
        assert_eq!(get(&script, None).0, 200);
        assert_eq!(get(&url.replace("index.html", "../secret.txt"), None).0, 404);
        assert_eq!(get(&url.replace("index.html", "%2E%2E/secret.txt"), None).0, 404);
        assert_eq!(get(&url.replace("index.html", "missing.js"), None).0, 404);
        // Another folder name, or none: nothing.
        let (base, _) = url.rsplit_once('/').unwrap();
        let (root, _) = base.rsplit_once('/').unwrap();
        assert_eq!(get(&format!("{root}/notaname/index.html"), None).0, 404);
        // A page elsewhere pointing its own name at this computer is refused.
        assert_eq!(get(&url, Some("evil.example:80")).0, 403);
        // The same folder keeps its address.
        assert_eq!(url_for(&folder, &folder.join("index.html")).unwrap(), url);
        let _ = std::fs::remove_dir_all(&outer);
    }

    #[test]
    fn names_with_spaces_and_accents_survive_the_address() {
        assert_eq!(percent_decode(&percent_encode("mi página 1.html")).unwrap(), "mi página 1.html");
        assert_eq!(percent_decode("%zz"), None);
    }
}
