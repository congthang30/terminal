use std::io::{BufRead, Write};

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_MCP_FRAME_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    #[serde(default)]
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: &'static str,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

#[derive(Debug, Clone, Serialize)]
pub struct JsonRpcError {
    pub code: i32,
    pub message: String,
}

impl JsonRpcResponse {
    pub fn ok(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: Value, code: i32, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(JsonRpcError {
                code,
                message: message.into(),
            }),
        }
    }
}

#[derive(Debug)]
pub enum FrameRead {
    Line(String),
    Oversized,
    Eof,
}

pub fn read_bounded_frame<R: BufRead>(reader: &mut R) -> std::io::Result<FrameRead> {
    let mut buf = Vec::new();
    let mut oversized = false;
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            if buf.is_empty() && !oversized {
                return Ok(FrameRead::Eof);
            }
            break;
        }
        if let Some(nl) = available.iter().position(|&b| b == b'\n') {
            if !oversized && buf.len() + nl <= MAX_MCP_FRAME_BYTES {
                buf.extend_from_slice(&available[..nl]);
            } else {
                oversized = true;
            }
            reader.consume(nl + 1);
            break;
        }
        let len = available.len();
        if !oversized && buf.len() + len <= MAX_MCP_FRAME_BYTES {
            buf.extend_from_slice(available);
        } else {
            oversized = true;
        }
        reader.consume(len);
    }
    if oversized {
        return Ok(FrameRead::Oversized);
    }
    if buf.ends_with(b"\r") {
        buf.pop();
    }
    let line = String::from_utf8(buf)
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "non-utf8 frame"))?;
    Ok(FrameRead::Line(line))
}

pub fn write_frame<W: Write>(writer: &mut W, resp: &JsonRpcResponse) -> std::io::Result<()> {
    let mut bytes = serde_json::to_vec(resp)
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "json encode failed"))?;
    bytes.push(b'\n');
    writer.write_all(&bytes)?;
    writer.flush()
}
