use std::io::{self, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use crate::backend::ContextBackend;
use crate::oracle_proto::{
    BoundedLine, IssueBootstrapSpec, MAX_IPC_LINE_BYTES, OracleRequest, OracleResponse,
    PairInfoReply, read_bounded_line,
};
use crate::pairing::BootstrapRedeemRequest;
use crate::store::{
    PublishOutput, PublishRequest, ReadOutput, ReadRequest, SearchOutput, SearchQuery,
};
use crate::types::{ContractError, ErrorCode};

pub struct IpcOracleClient {
    socket_path: PathBuf,
    stream: Option<UnixStream>,
}

impl IpcOracleClient {
    pub fn connect(socket_path: &Path) -> io::Result<Self> {
        let stream = UnixStream::connect(socket_path)?;
        Ok(Self {
            socket_path: socket_path.to_path_buf(),
            stream: Some(stream),
        })
    }

    pub fn send(&mut self, req: &OracleRequest) -> Result<OracleResponse, ContractError> {
        if self.stream.is_none() {
            let reconnected = UnixStream::connect(&self.socket_path)
                .map_err(|_| ContractError::retryable(ErrorCode::Busy))?;
            self.stream = Some(reconnected);
        }
        let Some(stream) = self.stream.as_mut() else {
            return Err(ContractError::retryable(ErrorCode::Busy));
        };
        let encoded =
            serde_json::to_string(req).map_err(|_| ContractError::fatal(ErrorCode::Invalid))?;
        if stream.write_all(encoded.as_bytes()).is_err()
            || stream.write_all(b"\n").is_err()
            || stream.flush().is_err()
        {
            self.stream = None;
            return Err(ContractError::retryable(ErrorCode::Busy));
        }
        let cloned = stream
            .try_clone()
            .map_err(|_| ContractError::retryable(ErrorCode::Busy))?;
        let mut reader = BufReader::new(cloned);
        match read_bounded_line(&mut reader, MAX_IPC_LINE_BYTES) {
            Ok(BoundedLine::Line(line)) => {
                serde_json::from_str(&line).map_err(|_| ContractError::fatal(ErrorCode::Invalid))
            }
            _ => {
                self.stream = None;
                Err(ContractError::retryable(ErrorCode::Busy))
            }
        }
    }

    pub fn issue_bootstrap(&mut self, spec: IssueBootstrapSpec) -> Result<String, ContractError> {
        match self.send(&OracleRequest::IssueBootstrap(spec))? {
            OracleResponse::IssuedNonce(res) => res,
            _ => Err(ContractError::fatal(ErrorCode::Invalid)),
        }
    }

    pub fn revoke_connection(&mut self, connection_id: &str) -> Result<(), ContractError> {
        let _ = self.send(&OracleRequest::RevokeConnection {
            connection_id: connection_id.into(),
        })?;
        Ok(())
    }

    pub fn set_pane_generation(
        &mut self,
        instance_id: &str,
        generation: u64,
    ) -> Result<(), ContractError> {
        let _ = self.send(&OracleRequest::SetPaneGeneration {
            instance_id: instance_id.into(),
            generation,
        })?;
        Ok(())
    }

    pub fn notify_conversation_changed(
        &mut self,
        instance_id: &str,
        conversation_key: &str,
    ) -> Result<(), ContractError> {
        let _ = self.send(&OracleRequest::NotifyConversationChanged {
            instance_id: instance_id.into(),
            conversation_key: conversation_key.into(),
        })?;
        Ok(())
    }

    pub fn advance_clock_ms(&mut self, delta_ms: u64) -> Result<(), ContractError> {
        let _ = self.send(&OracleRequest::AdvanceClockMs { delta_ms })?;
        Ok(())
    }

    pub fn get_stats(&mut self, workspace_id: &str) -> Result<(u64, u64), ContractError> {
        match self.send(&OracleRequest::GetStats {
            workspace_id: workspace_id.into(),
        })? {
            OracleResponse::Stats {
                mutation_count,
                workspace_revision,
            } => Ok((mutation_count, workspace_revision)),
            _ => Err(ContractError::fatal(ErrorCode::Invalid)),
        }
    }

    pub fn shutdown(&mut self) {
        let res = self.send(&OracleRequest::Shutdown);
        drop(res);
    }
}

impl ContextBackend for IpcOracleClient {
    fn search(
        &mut self,
        connection_id: &str,
        req: &SearchQuery,
    ) -> Result<SearchOutput, ContractError> {
        match self.send(&OracleRequest::Search {
            connection_id: connection_id.into(),
            query: req.clone(),
        })? {
            OracleResponse::Search(res) => res,
            _ => Err(ContractError::fatal(ErrorCode::Invalid)),
        }
    }

    fn read(
        &mut self,
        connection_id: &str,
        req: &ReadRequest,
    ) -> Result<ReadOutput, ContractError> {
        match self.send(&OracleRequest::Read {
            connection_id: connection_id.into(),
            request: req.clone(),
        })? {
            OracleResponse::Read(res) => res.map(|b| *b),
            _ => Err(ContractError::fatal(ErrorCode::Invalid)),
        }
    }

    fn publish(
        &mut self,
        connection_id: &str,
        namespace: &str,
        operation_key: &str,
        req: &PublishRequest,
    ) -> Result<PublishOutput, ContractError> {
        match self.send(&OracleRequest::Publish {
            connection_id: connection_id.into(),
            namespace: namespace.into(),
            operation_key: operation_key.into(),
            request: req.clone(),
        })? {
            OracleResponse::Publish(res) => res,
            _ => Err(ContractError::fatal(ErrorCode::Invalid)),
        }
    }

    fn pair_info(&mut self, connection_id: Option<&str>) -> Result<PairInfoReply, ContractError> {
        match self.send(&OracleRequest::PairInfo {
            connection_id: connection_id.map(str::to_string),
        })? {
            OracleResponse::PairInfo(res) => res,
            _ => Err(ContractError::fatal(ErrorCode::Invalid)),
        }
    }

    fn is_pair_window_open(&mut self) -> bool {
        matches!(
            self.send(&OracleRequest::IsPairWindowOpen),
            Ok(OracleResponse::PairWindowOpen(true))
        )
    }

    fn redeem_bootstrap(&mut self, req: &BootstrapRedeemRequest) -> Result<String, ContractError> {
        match self.send(&OracleRequest::RedeemBootstrap(req.clone()))? {
            OracleResponse::BoundConnection(res) => res,
            _ => Err(ContractError::fatal(ErrorCode::Invalid)),
        }
    }
}
