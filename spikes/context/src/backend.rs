use crate::oracle_proto::PairInfoReply;
use crate::pairing::{BootstrapRedeemRequest, ManualPairingSession};
use crate::store::{
    OracleStore, PublishOutput, PublishRequest, ReadOutput, ReadRequest, SearchOutput, SearchQuery,
};
use crate::types::{ContractError, ErrorCode};

pub trait ContextBackend {
    fn search(
        &mut self,
        connection_id: &str,
        req: &SearchQuery,
    ) -> Result<SearchOutput, ContractError>;

    fn read(&mut self, connection_id: &str, req: &ReadRequest)
    -> Result<ReadOutput, ContractError>;

    fn publish(
        &mut self,
        connection_id: &str,
        namespace: &str,
        operation_key: &str,
        req: &PublishRequest,
    ) -> Result<PublishOutput, ContractError>;

    fn pair_info(&mut self, connection_id: Option<&str>) -> Result<PairInfoReply, ContractError>;

    fn is_pair_window_open(&mut self) -> bool;

    fn redeem_bootstrap(&mut self, req: &BootstrapRedeemRequest) -> Result<String, ContractError>;
}

pub struct LocalOracleBackend {
    pub store: OracleStore,
    pub pairing_window: Option<ManualPairingSession>,
}

impl LocalOracleBackend {
    pub fn new(store: OracleStore, pairing_window: Option<ManualPairingSession>) -> Self {
        Self {
            store,
            pairing_window,
        }
    }
}

impl ContextBackend for LocalOracleBackend {
    fn search(
        &mut self,
        connection_id: &str,
        req: &SearchQuery,
    ) -> Result<SearchOutput, ContractError> {
        self.store.search(connection_id, req)
    }

    fn read(
        &mut self,
        connection_id: &str,
        req: &ReadRequest,
    ) -> Result<ReadOutput, ContractError> {
        self.store.read(connection_id, req)
    }

    fn publish(
        &mut self,
        connection_id: &str,
        namespace: &str,
        operation_key: &str,
        req: &PublishRequest,
    ) -> Result<PublishOutput, ContractError> {
        self.store
            .publish(connection_id, namespace, operation_key, req)
    }

    fn pair_info(&mut self, connection_id: Option<&str>) -> Result<PairInfoReply, ContractError> {
        if connection_id.is_some() {
            return Err(ContractError::fatal(ErrorCode::Denied));
        }
        let Some(window) = &self.pairing_window else {
            return Err(ContractError::fatal(ErrorCode::Denied));
        };
        if !window.is_open(self.store.now_ms()) {
            return Err(ContractError::fatal(ErrorCode::Denied));
        }
        Ok(PairInfoReply {
            fingerprint: window.public_fingerprint.clone(),
            expires_ms: window.expires_ms,
        })
    }

    fn is_pair_window_open(&mut self) -> bool {
        self.pairing_window
            .as_ref()
            .is_some_and(|w| w.is_open(self.store.now_ms()))
    }

    fn redeem_bootstrap(&mut self, _req: &BootstrapRedeemRequest) -> Result<String, ContractError> {
        Err(ContractError::fatal(ErrorCode::Denied))
    }
}
