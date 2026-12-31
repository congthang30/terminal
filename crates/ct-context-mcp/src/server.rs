use std::io::{BufRead, Write};

use serde_json::{Value, json};

use crate::schema::build_tools_list;
use crate::tools::AdapterSession;
use crate::transport::{
    FrameRead, JsonRpcRequest, JsonRpcResponse, read_bounded_frame, write_frame,
};

const LATEST_PROTOCOL: &str = "2025-11-25";
const SUPPORTED_PROTOCOLS: &[&str] = &[LATEST_PROTOCOL, "2025-06-18", "2024-11-05"];

pub struct McpServer {
    session: AdapterSession,
    inline_schema: bool,
    stable_include_pair_tool: bool,
    initialized: bool,
}

impl McpServer {
    pub fn new(session: AdapterSession, inline_schema: bool) -> Self {
        let stable_include_pair_tool = session.show_pair_tool();
        Self {
            session,
            inline_schema,
            stable_include_pair_tool,
            initialized: false,
        }
    }

    pub fn run_stdio<R: BufRead, W: Write>(
        &mut self,
        reader: &mut R,
        writer: &mut W,
    ) -> std::io::Result<()> {
        loop {
            match read_bounded_frame(reader)? {
                FrameRead::Eof => return Ok(()),
                FrameRead::Oversized => {
                    let resp = JsonRpcResponse::err(Value::Null, -32600, "frame exceeds 64 KiB");
                    write_frame(writer, &resp)?;
                }
                FrameRead::InvalidUtf8 => {
                    let resp = JsonRpcResponse::err(Value::Null, -32700, "non-utf8 frame");
                    write_frame(writer, &resp)?;
                }
                FrameRead::Line(line) => {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if let Some(resp) = self.handle_raw_line(trimmed) {
                        write_frame(writer, &resp)?;
                    }
                }
            }
        }
    }

    pub fn handle_raw_line(&mut self, raw: &str) -> Option<JsonRpcResponse> {
        let Some(req) = JsonRpcRequest::parse_str(raw) else {
            return Some(JsonRpcResponse::err(
                Value::Null,
                -32700,
                "malformed json-rpc request",
            ));
        };
        if req.jsonrpc != "2.0" {
            return req
                .id
                .map(|id| JsonRpcResponse::err(id, -32600, "invalid jsonrpc version"));
        }
        let id = req.id.clone();
        match req.method.as_str() {
            "initialize" => id.map(|req_id| self.handle_initialize(req_id, &req.params)),
            "notifications/initialized" | "notifications/cancelled" => None,
            "ping" => id.map(|req_id| JsonRpcResponse::ok(req_id, json!({}))),
            "tools/list" => id.map(|req_id| self.handle_tools_list(req_id)),
            "tools/call" => id.map(|req_id| self.handle_tools_call(req_id, &req.params)),
            _ => id.map(|req_id| JsonRpcResponse::err(req_id, -32601, "method not found")),
        }
    }

    fn handle_initialize(&mut self, id: Value, params: &Value) -> JsonRpcResponse {
        let Some(params) = params.as_object() else {
            return JsonRpcResponse::err(id, -32602, "initialize params must be an object");
        };
        let protocol = match params.get("protocolVersion") {
            None => LATEST_PROTOCOL,
            Some(Value::String(requested)) => SUPPORTED_PROTOCOLS
                .iter()
                .find(|supported| **supported == requested)
                .copied()
                .unwrap_or(LATEST_PROTOCOL),
            Some(_) => {
                return JsonRpcResponse::err(id, -32602, "protocolVersion must be a string");
            }
        };
        self.initialized = true;
        JsonRpcResponse::ok(
            id,
            json!({
                "protocolVersion": protocol,
                "capabilities": {
                    "tools": { "listChanged": false }
                },
                "serverInfo": {
                    "name": "ct-context-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }),
        )
    }

    fn handle_tools_list(&mut self, id: Value) -> JsonRpcResponse {
        if !self.initialized {
            return JsonRpcResponse::err(id, -32002, "server not initialized");
        }
        self.session.refresh_binding_state();
        // Keep the advertised tool catalog strictly invariant across pairing transitions so
        // `capabilities.tools.listChanged = false` is truthful for hosts that cache tools/list.
        JsonRpcResponse::ok(
            id,
            build_tools_list(self.stable_include_pair_tool, true, self.inline_schema),
        )
    }

    fn handle_tools_call(&mut self, id: Value, params: &Value) -> JsonRpcResponse {
        if !self.initialized {
            return JsonRpcResponse::err(id, -32002, "server not initialized");
        }
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return JsonRpcResponse::err(id, -32602, "missing tool name");
        };
        let args = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let result = self.session.call_tool(name, args);
        JsonRpcResponse::ok(id, result)
    }
}
