use std::path::Path;

use ct_core::context::{
    BootstrapIpcRequest, BootstrapIpcResponse, ContextClock, ContextError, ContextStore,
    StoreConfig, acquire_external_session_access, discover_bootstrap_endpoints,
    send_bootstrap_request,
};
use serde_json::{Value, json};

use crate::tools::{AdapterSession, BoundAdapterContext, actor_from_payload};
use crate::validate::parse_empty_args;

impl AdapterSession {
    pub(crate) fn handle_pair_info(&mut self, args: Value) -> Result<Value, ContextError> {
        parse_empty_args(&args)?;
        if self.bound.is_some() || !self.pair_mode_enabled {
            return Err(ContextError::denied("pairing not active"));
        }
        let now_ms = ContextClock::System.now_ms();
        if let Some(ref fp) = self.pending_pair {
            if fp.expires_ms > now_ms {
                return Ok(json!({
                    "fingerprint": fp.fingerprint,
                    "expires_ms": fp.expires_ms
                }));
            }
            self.pending_pair = None;
            self.pending_pair_socket = None;
        }
        let Some(ref sock) = self.bootstrap_socket else {
            return Err(ContextError::unbound("no pairing endpoint configured"));
        };
        let target_sock = resolve_unambiguous_pairing_endpoint(sock)?;
        let conn_id = ct_core::context::ConnectionId::generate()?;
        let resp = send_bootstrap_request(
            &target_sock,
            &BootstrapIpcRequest::RegisterManualPair {
                connection_id: conn_id,
                provider_hint: self.provider_hint.clone(),
            },
        )?;
        match resp {
            BootstrapIpcResponse::PairFingerprint { info } => {
                let out = json!({
                    "fingerprint": info.fingerprint,
                    "expires_ms": info.expires_ms
                });
                self.pending_pair = Some(info);
                self.pending_pair_socket = Some(target_sock);
                Ok(out)
            }
            BootstrapIpcResponse::Error { error } => {
                Err(ContextError::new(error.code, "pairing rejected"))
            }
            _ => Err(ContextError::incompatible("unexpected pairing response")),
        }
    }

    pub(crate) fn try_promote_manual_pair(&mut self) {
        let Some(pair) = self.pending_pair.clone() else {
            return;
        };
        let Some(sock) = self
            .pending_pair_socket
            .clone()
            .or_else(|| self.bootstrap_socket.clone())
        else {
            return;
        };
        if pair.expires_ms <= ContextClock::System.now_ms() {
            self.pending_pair = None;
            self.pending_pair_socket = None;
            return;
        }
        match send_bootstrap_request(
            &sock,
            &BootstrapIpcRequest::PollManualPair {
                pair_id: pair.pair_id,
            },
        ) {
            Ok(BootstrapIpcResponse::Granted { payload }) => {
                if let Ok(session_access) = acquire_external_session_access(
                    &payload.db_path,
                    &payload.workspace_id,
                    "mcp",
                    None,
                ) && let Ok(store) = ContextStore::open_existing(
                    &payload.db_path,
                    StoreConfig::for_adapter(payload.workspace_id.clone()),
                ) {
                    let actor = actor_from_payload(&payload);
                    self.bound = Some(BoundAdapterContext {
                        payload,
                        store,
                        actor,
                        _session_access: session_access,
                    });
                    self.pending_pair = None;
                    self.pending_pair_socket = None;
                }
            }
            Ok(BootstrapIpcResponse::Error { .. }) => {
                self.pending_pair = None;
                self.pending_pair_socket = None;
            }
            _ => {}
        }
    }

    pub(crate) fn try_managed_descendant_bind(&mut self) {
        let Some(ref sock) = self.bootstrap_socket else {
            return;
        };
        for endpoint in discover_bootstrap_endpoints(sock) {
            let Ok(BootstrapIpcResponse::Granted { payload }) = send_bootstrap_request(
                &endpoint,
                &BootstrapIpcRequest::TryManagedBind {
                    provider_hint: self.provider_hint.clone(),
                },
            ) else {
                continue;
            };
            if let Ok(session_access) = acquire_external_session_access(
                &payload.db_path,
                &payload.workspace_id,
                "mcp",
                None,
            ) && let Ok(store) = ContextStore::open_existing(
                &payload.db_path,
                StoreConfig::for_adapter(payload.workspace_id.clone()),
            ) {
                let actor = actor_from_payload(&payload);
                self.bound = Some(BoundAdapterContext {
                    payload,
                    store,
                    actor,
                    _session_access: session_access,
                });
                return;
            }
        }
    }
}

fn resolve_unambiguous_pairing_endpoint(
    configured: &Path,
) -> Result<std::path::PathBuf, ContextError> {
    let endpoints = discover_bootstrap_endpoints(configured);
    if endpoints.is_empty() {
        return Err(ContextError::unbound("bootstrap endpoint unavailable"));
    }
    if endpoints.len() == 1 {
        return Ok(endpoints[0].clone());
    }
    let mut open_hosts = Vec::new();
    for ep in endpoints {
        if let Ok(BootstrapIpcResponse::Status {
            pair_window_open: true,
        }) = send_bootstrap_request(&ep, &BootstrapIpcRequest::PingStatus)
        {
            open_hosts.push(ep);
        }
    }
    match open_hosts.len() {
        0 => Err(ContextError::denied("manual pairing window is closed")),
        1 => Ok(open_hosts.remove(0)),
        _ => Err(ContextError::denied(
            "multiple CT-Terminal hosts have pairing windows open; close extra windows or pass --bootstrap-socket",
        )),
    }
}
