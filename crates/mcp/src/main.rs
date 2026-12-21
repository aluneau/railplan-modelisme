//! `railplan-mcp`: the railplan MCP server over stdio.

fn main() {
    eprintln!("railplan-mcp {} ready (MCP over stdio)", env!("CARGO_PKG_VERSION"));
    if let Err(e) = railplan_mcp::Server::new().run_stdio() {
        eprintln!("railplan-mcp: {e}");
        std::process::exit(1);
    }
}
