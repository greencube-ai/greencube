//! Start the MCP servers in an mcp.json, list each one's tools as GreenCube actions, and call
//! one tool: `cargo run --release --example mcp_probe -- <mcp.json> [server tool '{"arg":"value"}']`.

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("mcp.json");
    let text = std::fs::read_to_string(&path).expect("read mcp.json");
    let timeout = std::time::Duration::from_secs(90);
    for (name, config) in app_lib::mcp_client::read_config(&text).expect("config") {
        let started = std::time::Instant::now();
        let mut server = match app_lib::mcp_client::Server::start(&name, &config, timeout) {
            Ok(server) => server,
            Err(error) => {
                println!("{name}: did not start: {error}");
                continue;
            }
        };
        println!("{name}: started in {:.1}s", started.elapsed().as_secs_f64());
        let tools = server.tools(timeout).expect("tools");
        for tool in &tools {
            let action = app_lib::mcp_client::as_action(&name, tool);
            println!("  {} | {:?} | fields: {:?}", action.id, action.risk, action.fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>());
        }
        if let (Some(server_name), Some(tool), Some(arguments)) = (args.next(), args.next(), args.next()) {
            if server_name == name {
                let arguments: serde_json::Value = serde_json::from_str(&arguments).expect("arguments");
                match server.call(&tool, &arguments, timeout) {
                    Ok(text) => println!("CALL {tool}: {}", text.chars().take(400).collect::<String>()),
                    Err(error) => println!("CALL {tool} failed: {error}"),
                }
            }
        }
    }
}
