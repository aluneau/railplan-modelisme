//! A Model Context Protocol server for railplan, so that an AI agent can design
//! a layout: pick parts from the catalogues, lay track, check it, list the
//! parts to buy and open the result in the GUI.
//!
//! The transport is JSON-RPC 2.0 over stdio, one message per line. Only stdout
//! carries protocol messages; logs go to stderr.

mod launch;
mod library;
mod shop;
mod tools;

pub use library::describe_fr;
pub use tools::Server;

use serde_json::{Value, json};
use std::io::{BufRead, Write};

/// MCP revision implemented.
pub const PROTOCOL_VERSION: &str = "2025-06-18";

const INSTRUCTIONS: &str = "\
railplan designs model-railway track plans from manufacturer catalogues (default: Trix C-Track, H0). \
Units: millimetres, x to the right, y up, headings in degrees counter-clockwise (0 = +x). \
The server holds one current layout in memory. Typical workflow: \
1) new_layout (table size or shape: rectangle, L, U, walls, modules; catalogue) — or apply_template for a ready-made oval; \
2) search_parts to find article numbers; \
3) add_part for the first piece, then attach_part / extend to lay track from open ends \
(extend takes a sequence such as \"S S C C C C C C\": S straight 188.3 mm, C curve R1 30° turning left, \
C@1 the same curve turning right, G/D left/right turnout, G:2 to continue on the diverging track); \
4) check_layout until the circuit is closed, has no gaps and fits the table (center_layout helps); \
5) get_parts_list / shopping_list for the bill of materials; \
6) save_layout and open_in_railplan to show it to the human. \
Part ids and end numbers come from get_layout and from every editing result.";

/// JSON-RPC error codes.
const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

fn error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message.into()}})
}

fn reply(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

impl Server {
    /// Handle one decoded JSON-RPC message. Returns the response, or `None`
    /// for notifications (and for responses sent by the client).
    pub fn handle(&mut self, msg: &Value) -> Option<Value> {
        let Some(obj) = msg.as_object() else {
            return Some(error(Value::Null, INVALID_REQUEST, "expected a JSON-RPC message object"));
        };
        let id = obj.get("id").cloned();
        let Some(method) = obj.get("method").and_then(Value::as_str) else {
            // a response to a request we never send, or garbage
            return id.map(|id| error(id, INVALID_REQUEST, "missing method"));
        };
        let params = obj.get("params").cloned().unwrap_or(Value::Null);
        let Some(id) = id else {
            // notifications: nothing to answer (`notifications/initialized`, `notifications/cancelled`, …)
            eprintln!("railplan-mcp: notification {method}");
            return None;
        };
        Some(match method {
            "initialize" => reply(
                id,
                json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "railplan", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": INSTRUCTIONS,
                }),
            ),
            "ping" => reply(id, json!({})),
            "tools/list" => reply(id, json!({"tools": tools::definitions()})),
            "tools/call" => {
                let Some(name) = params.get("name").and_then(Value::as_str) else {
                    return Some(error(id, INVALID_PARAMS, "tools/call needs params.name"));
                };
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                match self.call(name, &args) {
                    Some(result) => reply(id, result),
                    None => {
                        let names: Vec<String> =
                            tools::definitions().iter().filter_map(|t| t["name"].as_str().map(str::to_owned)).collect();
                        error(id, INVALID_PARAMS, format!("Unknown tool: {name}. Available: {}", names.join(", ")))
                    }
                }
            }
            _ => error(id, METHOD_NOT_FOUND, format!("Method not found: {method}")),
        })
    }

    /// Handle one line of input; returns the line to write back, if any.
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        if line.trim().is_empty() {
            return None;
        }
        let response = match serde_json::from_str::<Value>(line) {
            Ok(msg) => self.handle(&msg),
            Err(e) => Some(error(Value::Null, PARSE_ERROR, format!("parse error: {e}"))),
        };
        response.map(|r| r.to_string())
    }

    /// Serve until stdin closes.
    pub fn run_stdio(&mut self) -> std::io::Result<()> {
        let stdin = std::io::stdin();
        let mut stdout = std::io::stdout().lock();
        for line in stdin.lock().lines() {
            if let Some(out) = self.handle_line(&line?) {
                stdout.write_all(out.as_bytes())?;
                stdout.write_all(b"\n")?;
                stdout.flush()?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
