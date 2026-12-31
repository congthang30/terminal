use std::io::{BufRead, Write};

use serde_json::{Value, json};

use crate::backend::{ContextBackend, LocalOracleBackend};
use crate::digest::generate_nonce_hex;
use crate::oracle_proto::{BoundedLine, read_bounded_line};
use crate::pairing::ManualPairingSession;
use crate::schema::{DescriptionVariant, SchemaMode, tools_list_payload};
use crate::schema_validate::{parse_publish_args, parse_read_args, parse_search_args};
use crate::store::OracleStore;
use crate::types::{ContractError, ErrorCode};

pub const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2024-11-05"];
pub const MAX_FRAME_BYTES: usize = 65_536;

pub struct McpServerConfig {
    pub connection_id: Option<String>,
    pub variant: DescriptionVariant,
    pub schema_mode: SchemaMode,
    pub pairing_window: Option<ManualPairingSession>,
    pub drop_next_publish_ack: bool,
    pub override_op_namespace: Option<String>,
    pub override_op_key: Option<String>,
}

impl Default for McpServerConfig {
    fn default() -> Self {
        Self {
            connection_id: None,
            variant: DescriptionVariant::B,
            schema_mode: SchemaMode::DefsRef,
            pairing_window: None,
            drop_next_publish_ack: false,
            override_op_namespace: None,
            override_op_key: None,
        }
    }
}

pub struct McpSpikeServer<B: ContextBackend = LocalOracleBackend> {
    pub backend: B,
    pub config: McpServerConfig,
    pub negotiated_protocol: Option<String>,
    pub client_initialized: bool,
}

impl McpSpikeServer<LocalOracleBackend> {
    pub fn new(store: OracleStore, mut config: McpServerConfig) -> Self {
        let pairing = config.pairing_window.take();
        Self {
            backend: LocalOracleBackend::new(store, pairing),
            config,
            negotiated_protocol: None,
            client_initialized: false,
        }
    }
}

impl<B: ContextBackend> McpSpikeServer<B> {
    pub fn with_backend(backend: B, config: McpServerConfig) -> Self {
        Self {
            backend,
            config,
            negotiated_protocol: None,
            client_initialized: false,
        }
    }

    pub fn run_stdio<R: BufRead, W: Write>(
        &mut self,
        mut reader: R,
        mut writer: W,
    ) -> Result<(), std::io::Error> {
        loop {
            match read_bounded_line(&mut reader, MAX_FRAME_BYTES)? {
                BoundedLine::Eof => break,
                BoundedLine::TooLarge => {
                    write_json_line(
                        &mut writer,
                        &rpc_error(Value::Null, -32600, "Frame too large"),
                    )?;
                }
                BoundedLine::Line(line) if line.is_empty() => continue,
                BoundedLine::Line(line) => {
                    if let Some(reply) = self.handle_raw_line(&line) {
                        write_json_line(&mut writer, &reply)?;
                    }
                }
            }
        }
        Ok(())
    }

    pub fn handle_raw_line(&mut self, line: &str) -> Option<Value> {
        let msg: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => return Some(rpc_error(Value::Null, -32700, "Parse error")),
        };
        if msg.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            let id = msg.get("id").cloned().unwrap_or(Value::Null);
            return Some(rpc_error(id, -32600, "Invalid Request"));
        }
        let method = match msg.get("method").and_then(Value::as_str) {
            Some(m) => m,
            None => {
                let id = msg.get("id").cloned().unwrap_or(Value::Null);
                return Some(rpc_error(id, -32600, "Missing method"));
            }
        };
        let id = msg.get("id").cloned();
        let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
        match id {
            None => {
                if method == "notifications/initialized" && self.negotiated_protocol.is_some() {
                    self.client_initialized = true;
                }
                None
            }
            Some(req_id) => self.dispatch_request(req_id, method, &params),
        }
    }

    fn dispatch_request(&mut self, id: Value, method: &str, params: &Value) -> Option<Value> {
        match method {
            "initialize" => Some(self.handle_initialize(id, params)),
            "ping" => Some(rpc_result(id, json!({}))),
            "tools/list" => {
                if self.negotiated_protocol.is_none() {
                    return Some(rpc_error(id, -32002, "Server not initialized"));
                }
                let include_pair =
                    self.config.connection_id.is_none() && self.backend.is_pair_window_open();
                let payload =
                    tools_list_payload(self.config.variant, self.config.schema_mode, include_pair);
                Some(rpc_result(id, payload))
            }
            "tools/call" => {
                if self.negotiated_protocol.is_none() {
                    return Some(rpc_error(id, -32002, "Server not initialized"));
                }
                self.handle_tool_call(id, params)
            }
            _ => Some(rpc_error(id, -32601, "Method not found")),
        }
    }

    fn handle_initialize(&mut self, id: Value, params: &Value) -> Value {
        let requested = params
            .get("protocolVersion")
            .and_then(Value::as_str)
            .unwrap_or("");
        if !SUPPORTED_PROTOCOL_VERSIONS.contains(&requested) {
            return rpc_error(id, -32602, "Unsupported protocolVersion");
        }
        self.negotiated_protocol = Some(requested.to_string());
        rpc_result(
            id,
            json!({
                "protocolVersion": requested,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "ct-context-spike-mcp", "version": "0.1.0" }
            }),
        )
    }

    fn handle_tool_call(&mut self, id: Value, params: &Value) -> Option<Value> {
        let name = match params.get("name").and_then(Value::as_str) {
            Some(n) => n,
            None => return Some(rpc_error(id, -32602, "Missing tool name")),
        };
        let args = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        match name {
            "context_pair_info" => Some(self.call_pair_info(id, &args)),
            "context_search" => Some(self.call_search(id, &args)),
            "context_read" => Some(self.call_read(id, &args)),
            "context_publish" => self.call_publish(id, &args),
            _ => Some(rpc_error(id, -32602, "Unknown tool")),
        }
    }

    fn call_pair_info(&mut self, id: Value, args: &Value) -> Value {
        if args.as_object().is_some_and(|m| !m.is_empty()) {
            return tool_error(id, ContractError::fatal(ErrorCode::Invalid));
        }
        match self.backend.pair_info(self.config.connection_id.as_deref()) {
            Ok(info) => tool_ok(
                id,
                json!({ "fingerprint": info.fingerprint, "expires_ms": info.expires_ms }),
            ),
            Err(err) => tool_error(id, err),
        }
    }

    fn call_search(&mut self, id: Value, args: &Value) -> Value {
        let Some(conn_id) = self.config.connection_id.clone() else {
            return tool_error(id, ContractError::fatal(ErrorCode::Unbound));
        };
        let parsed = match parse_search_args(args) {
            Ok(q) => q,
            Err(err) => return tool_error(id, err),
        };
        match self.backend.search(&conn_id, &parsed) {
            Ok(out) => tool_ok(id, serde_json::to_value(out).unwrap_or_else(|_| json!({}))),
            Err(err) => tool_error(id, err),
        }
    }

    fn call_read(&mut self, id: Value, args: &Value) -> Value {
        let Some(conn_id) = self.config.connection_id.clone() else {
            return tool_error(id, ContractError::fatal(ErrorCode::Unbound));
        };
        let parsed = match parse_read_args(args) {
            Ok(r) => r,
            Err(err) => return tool_error(id, err),
        };
        match self.backend.read(&conn_id, &parsed) {
            Ok(out) => tool_ok(id, serde_json::to_value(out).unwrap_or_else(|_| json!({}))),
            Err(err) => tool_error(id, err),
        }
    }

    fn call_publish(&mut self, id: Value, args: &Value) -> Option<Value> {
        let Some(conn_id) = self.config.connection_id.clone() else {
            return Some(tool_error(id, ContractError::fatal(ErrorCode::Unbound)));
        };
        let parsed = match parse_publish_args(args) {
            Ok(p) => p,
            Err(err) => return Some(tool_error(id, err)),
        };
        let ns = self
            .config
            .override_op_namespace
            .clone()
            .unwrap_or_else(|| "adapter_local".to_string());
        let key = match self.config.override_op_key.clone() {
            Some(k) => k,
            None => generate_nonce_hex().unwrap_or_else(|_| "op_fallback".to_string()),
        };
        match self.backend.publish(&conn_id, &ns, &key, &parsed) {
            Ok(out) => {
                if self.config.drop_next_publish_ack {
                    self.config.drop_next_publish_ack = false;
                    return None;
                }
                Some(tool_ok(
                    id,
                    serde_json::to_value(out).unwrap_or_else(|_| json!({})),
                ))
            }
            Err(err) => Some(tool_error(id, err)),
        }
    }
}

fn rpc_result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn rpc_error(id: Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn tool_ok(id: Value, structured: Value) -> Value {
    let text = serde_json::to_string(&structured).unwrap_or_else(|_| "{}".to_string());
    rpc_result(
        id,
        json!({
            "structuredContent": structured,
            "content": [{ "type": "text", "text": text }],
            "isError": false
        }),
    )
}

fn tool_error(id: Value, err: ContractError) -> Value {
    let text = serde_json::to_string(&err)
        .unwrap_or_else(|_| r#"{"code":"INVALID","retryable":false}"#.to_string());
    rpc_result(
        id,
        json!({ "content": [{ "type": "text", "text": text }], "isError": true }),
    )
}

fn write_json_line<W: Write>(writer: &mut W, value: &Value) -> Result<(), std::io::Error> {
    let encoded = serde_json::to_string(value)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    writer.write_all(encoded.as_bytes())?;
    writer.write_all(b"\n")?;
    writer.flush()
}
