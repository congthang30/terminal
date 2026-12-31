use std::path::PathBuf;
use std::time::{Duration, Instant};

use ct_core::context::{
    Actor, BootstrapGrantPayload, BootstrapIpcRequest, BootstrapIpcResponse, ContextError,
    ContextErrorCode, ContextStore, EntrySource, ManualPairFingerprint, OperationIdentity,
    OperationKey, StoreConfig, send_bootstrap_request,
};
use serde_json::{Value, json};

use crate::tools_collab::{handle_claim, handle_task_list, handle_task_update};
use crate::validate::{parse_empty_args, parse_publish_args, parse_read_args, parse_search_args};

const MAX_BUSY_RETRY_WINDOW: Duration = Duration::from_millis(1000);
const BUSY_BACKOFF_STEP: Duration = Duration::from_millis(40);

pub struct BoundAdapterContext {
    pub payload: BootstrapGrantPayload,
    pub store: ContextStore,
    pub actor: Actor,
}

pub struct AdapterSession {
    pub bound: Option<BoundAdapterContext>,
    pub bootstrap_socket: Option<PathBuf>,
    pub provider_hint: Option<String>,
    pub pending_pair: Option<ManualPairFingerprint>,
    pub pair_mode_enabled: bool,
    pub stable_op_key: Option<OperationKey>,
}

impl AdapterSession {
    pub fn from_bound(payload: BootstrapGrantPayload) -> Result<Self, ContextError> {
        let store = ContextStore::open(
            &payload.db_path,
            StoreConfig::for_adapter(payload.workspace_id.clone()),
        )?;
        let actor = actor_from_payload(&payload);
        Ok(Self {
            bound: Some(BoundAdapterContext {
                payload,
                store,
                actor,
            }),
            bootstrap_socket: None,
            provider_hint: None,
            pending_pair: None,
            pair_mode_enabled: false,
            stable_op_key: None,
        })
    }

    pub fn unbound(bootstrap_socket: Option<PathBuf>, pair_mode_enabled: bool) -> Self {
        Self {
            bound: None,
            bootstrap_socket,
            provider_hint: None,
            pending_pair: None,
            pair_mode_enabled,
            stable_op_key: None,
        }
    }

    pub fn is_bound(&self) -> bool {
        self.bound.is_some()
    }

    pub fn show_pair_tool(&self) -> bool {
        self.bound.is_none() && self.pair_mode_enabled
    }

    pub fn refresh_binding_state(&mut self) {
        if self.bound.is_some() {
            return;
        }
        self.try_promote_manual_pair();
        if self.bound.is_none() {
            self.try_managed_descendant_bind();
        }
    }

    pub fn call_tool(&mut self, name: &str, args: Value) -> Value {
        self.refresh_binding_state();
        let outcome = match name {
            "context_search" => self.handle_search(args),
            "context_read" => self.handle_read(args),
            "context_publish" => self.handle_publish(args),
            "context_pair_info" => self.handle_pair_info(args),
            "context_task_list" => self.with_bound_ref(|ctx| handle_task_list(ctx, args)),
            "context_task_update" => self.with_bound_mut(|ctx| handle_task_update(ctx, args)),
            "context_claim" => self.with_bound_mut(|ctx| handle_claim(ctx, args)),
            _ => Err(ContextError::invalid("unknown tool")),
        };
        match outcome {
            Ok(structured) => {
                let text = serde_json::to_string(&structured).unwrap_or_else(|_| "{}".to_string());
                json!({
                    "content": [{"type": "text", "text": text}],
                    "structuredContent": structured,
                    "isError": false
                })
            }
            Err(err) => {
                let wire = err.to_wire();
                let text = serde_json::to_string(&wire)
                    .unwrap_or_else(|_| "{\"code\":\"INVALID\",\"retryable\":false}".to_string());
                json!({
                    "content": [{"type": "text", "text": text}],
                    "isError": true
                })
            }
        }
    }

    fn with_bound_ref<F>(&self, f: F) -> Result<Value, ContextError>
    where
        F: FnOnce(&BoundAdapterContext) -> Result<Value, ContextError>,
    {
        let Some(ctx) = self.bound.as_ref() else {
            return Err(ContextError::unbound("connection not bound"));
        };
        f(ctx)
    }

    fn with_bound_mut<F>(&mut self, f: F) -> Result<Value, ContextError>
    where
        F: FnOnce(&mut BoundAdapterContext) -> Result<Value, ContextError>,
    {
        let Some(ctx) = self.bound.as_mut() else {
            return Err(ContextError::unbound("connection not bound"));
        };
        f(ctx)
    }

    fn handle_search(&mut self, args: Value) -> Result<Value, ContextError> {
        let Some(ctx) = self.bound.as_ref() else {
            return Err(ContextError::unbound("connection not bound"));
        };
        let parsed = parse_search_args(args)?;
        let out = ctx
            .store
            .search(&ctx.actor, &ctx.payload.thread_id, parsed)?;
        serde_json::to_value(out).map_err(|_| ContextError::invalid("search encode failed"))
    }

    fn handle_read(&mut self, args: Value) -> Result<Value, ContextError> {
        let Some(ctx) = self.bound.as_mut() else {
            return Err(ContextError::unbound("connection not bound"));
        };
        let parsed = parse_read_args(ctx.payload.thread_id.clone(), args)?;
        let out = ctx.store.read_actionable(&ctx.actor, parsed)?;
        serde_json::to_value(out).map_err(|_| ContextError::invalid("read encode failed"))
    }

    fn handle_publish(&mut self, args: Value) -> Result<Value, ContextError> {
        let Some(ctx) = self.bound.as_mut() else {
            return Err(ContextError::unbound("connection not bound"));
        };
        let parsed = parse_publish_args(ctx.payload.thread_id.clone(), args)?;
        let op = match self.stable_op_key.take() {
            Some(k) => OperationIdentity::host_op(k),
            None => OperationIdentity::mint_local()?,
        };
        let started = Instant::now();
        loop {
            match ctx.store.publish(&ctx.actor, &op, parsed.clone()) {
                Ok(receipt) => {
                    return serde_json::to_value(receipt)
                        .map_err(|_| ContextError::invalid("receipt encode failed"));
                }
                Err(err)
                    if err.code == ContextErrorCode::Busy
                        && started.elapsed() < MAX_BUSY_RETRY_WINDOW =>
                {
                    std::thread::sleep(BUSY_BACKOFF_STEP);
                }
                Err(err) => return Err(err),
            }
        }
    }

    fn handle_pair_info(&mut self, args: Value) -> Result<Value, ContextError> {
        parse_empty_args(&args)?;
        if self.bound.is_some() || !self.pair_mode_enabled {
            return Err(ContextError::denied("pairing not active"));
        }
        let now_ms = ct_core::context::ContextClock::System.now_ms();
        if let Some(ref fp) = self.pending_pair {
            if fp.expires_ms > now_ms {
                return Ok(json!({
                    "fingerprint": fp.fingerprint,
                    "expires_ms": fp.expires_ms
                }));
            }
            self.pending_pair = None;
        }
        let Some(ref sock) = self.bootstrap_socket else {
            return Err(ContextError::unbound("no pairing endpoint configured"));
        };
        let conn_id = ct_core::context::ConnectionId::generate()?;
        let resp = send_bootstrap_request(
            sock,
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
                Ok(out)
            }
            BootstrapIpcResponse::Error { error } => {
                Err(ContextError::new(error.code, "pairing rejected"))
            }
            _ => Err(ContextError::incompatible("unexpected pairing response")),
        }
    }

    fn try_promote_manual_pair(&mut self) {
        let (Some(sock), Some(pair)) = (&self.bootstrap_socket, &self.pending_pair) else {
            return;
        };
        let now_ms = ct_core::context::ContextClock::System.now_ms();
        if pair.expires_ms <= now_ms {
            self.pending_pair = None;
            return;
        }
        match send_bootstrap_request(
            sock,
            &BootstrapIpcRequest::PollManualPair {
                pair_id: pair.pair_id.clone(),
            },
        ) {
            Ok(BootstrapIpcResponse::Granted { payload }) => {
                if let Ok(store) = ContextStore::open(
                    &payload.db_path,
                    StoreConfig::for_adapter(payload.workspace_id.clone()),
                ) {
                    let actor = actor_from_payload(&payload);
                    self.bound = Some(BoundAdapterContext {
                        payload,
                        store,
                        actor,
                    });
                    self.pending_pair = None;
                }
            }
            Ok(BootstrapIpcResponse::Error { .. }) => {
                // Rejected or expired server-side: clear cached pair so user can re-pair without restart.
                self.pending_pair = None;
            }
            _ => {}
        }
    }

    fn try_managed_descendant_bind(&mut self) {
        let Some(ref sock) = self.bootstrap_socket else {
            return;
        };
        if !sock.exists() {
            return;
        }
        let Ok(BootstrapIpcResponse::Granted { payload }) = send_bootstrap_request(
            sock,
            &BootstrapIpcRequest::TryManagedBind {
                provider_hint: self.provider_hint.clone(),
            },
        ) else {
            return;
        };
        if let Ok(store) = ContextStore::open(
            &payload.db_path,
            StoreConfig::for_adapter(payload.workspace_id.clone()),
        ) {
            let actor = actor_from_payload(&payload);
            self.bound = Some(BoundAdapterContext {
                payload,
                store,
                actor,
            });
        }
    }
}

fn actor_from_payload(payload: &BootstrapGrantPayload) -> Actor {
    Actor::bound_agent(
        payload.grant_id.clone(),
        payload.principal.clone(),
        payload.author_label.clone(),
        payload.provider.clone(),
        payload.connection_id.clone(),
        payload.conversation_key.clone(),
        EntrySource::Tool,
    )
}
