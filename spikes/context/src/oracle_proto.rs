use std::io::{self, BufRead};

use serde::{Deserialize, Serialize};

use crate::pairing::BootstrapRedeemRequest;
use crate::store::{
    PublishOutput, PublishRequest, ReadOutput, ReadRequest, SearchOutput, SearchQuery,
};
use crate::types::{ContextKind, ContractError};

pub const MAX_IPC_LINE_BYTES: usize = 65_536;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairInfoReply {
    pub fingerprint: String,
    pub expires_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IssueBootstrapSpec {
    pub app_run_id: String,
    pub workspace_id: String,
    pub thread_id: String,
    pub launch_id: String,
    pub principal: String,
    pub author_label: String,
    pub provider: Option<String>,
    pub instance_id: String,
    pub pane_generation: u64,
    pub conversation_key: Option<String>,
    pub expected_ancestor_pid: u32,
    pub nonce_ttl_ms: u64,
    pub grant_ttl_ms: u64,
    pub writable_kinds: Vec<ContextKind>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum OracleRequest {
    Search {
        connection_id: String,
        query: SearchQuery,
    },
    Read {
        connection_id: String,
        request: ReadRequest,
    },
    Publish {
        connection_id: String,
        namespace: String,
        operation_key: String,
        request: PublishRequest,
    },
    PairInfo {
        connection_id: Option<String>,
    },
    IsPairWindowOpen,
    RedeemBootstrap(BootstrapRedeemRequest),
    IssueBootstrap(IssueBootstrapSpec),
    RevokeConnection {
        connection_id: String,
    },
    SetPaneGeneration {
        instance_id: String,
        generation: u64,
    },
    NotifyConversationChanged {
        instance_id: String,
        conversation_key: String,
    },
    AdvanceClockMs {
        delta_ms: u64,
    },
    OpenPairWindow {
        ttl_ms: u64,
    },
    ClosePairWindow,
    GetStats {
        workspace_id: String,
    },
    Shutdown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum OracleResponse {
    Search(Result<SearchOutput, ContractError>),
    Read(Result<Box<ReadOutput>, ContractError>),
    Publish(Result<PublishOutput, ContractError>),
    PairInfo(Result<PairInfoReply, ContractError>),
    PairWindowOpen(bool),
    BoundConnection(Result<String, ContractError>),
    IssuedNonce(Result<String, ContractError>),
    Stats {
        mutation_count: u64,
        workspace_revision: u64,
    },
    Ack,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoundedLine {
    Eof,
    Line(String),
    TooLarge,
}

pub fn read_bounded_line<R: BufRead>(reader: &mut R, max_bytes: usize) -> io::Result<BoundedLine> {
    let mut buf = Vec::new();
    let mut exceeded = false;
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return finish_bounded_line(buf, exceeded, true);
        }
        let newline_pos = available.iter().position(|&b| b == b'\n');
        let take = newline_pos.map_or(available.len(), |pos| pos + 1);
        if !exceeded {
            if buf.len() + take > max_bytes + 1 {
                exceeded = true;
                buf.clear();
            } else {
                buf.extend_from_slice(&available[..take]);
            }
        }
        reader.consume(take);
        if newline_pos.is_some() {
            return finish_bounded_line(buf, exceeded, false);
        }
    }
}

fn finish_bounded_line(mut buf: Vec<u8>, exceeded: bool, at_eof: bool) -> io::Result<BoundedLine> {
    if exceeded {
        return Ok(BoundedLine::TooLarge);
    }
    if at_eof && buf.is_empty() {
        return Ok(BoundedLine::Eof);
    }
    while matches!(buf.last(), Some(b'\n' | b'\r')) {
        buf.pop();
    }
    let text = String::from_utf8(buf)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid UTF-8 frame"))?;
    Ok(BoundedLine::Line(text))
}
