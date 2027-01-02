use std::sync::Arc;

use ct_core::context::{
    CATALOG_DB_FILENAME, ContextClock, ContextSessionId, SessionCleanupReport, WorkspaceRegistry,
};
use gpui::Context;

use crate::views::context_view::ContextPanelView;

impl ContextPanelView {
    pub fn confirm_delete_context_session_async(
        &mut self,
        session_id: ContextSessionId,
        cx: &mut Context<Self>,
    ) {
        self.sessions_state.pending_delete_id = None;
        let (name, root, epoch, days) = (
            self.workspace_name.clone(),
            self.workspace_root.clone(),
            self.workspace_epoch,
            self.sessions_state.auto_clean_days,
        );
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let reg = WorkspaceRegistry::default_location().map_err(|e| e.to_string())?;
                    let ws = reg
                        .register_or_resolve(&name, &root, ContextClock::System.now_ms())
                        .map_err(|e| e.to_string())?;
                    host.delete_context_session(
                        &reg.workspace_dir(&ws.id),
                        &ws.id,
                        &session_id,
                        true,
                        days,
                        ContextClock::System,
                    )
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok(()) => {
                        v.error_notice = None;
                        v.status_notice = Some("Deleted context session.".into());
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                v.refresh_context_sessions_async(cx);
                cx.notify();
            }) {
                tracing::debug!(error = %err, "delete context session dropped");
            }
        })
        .detach();
        cx.notify();
    }

    pub fn clean_expired_sessions_async(&mut self, silent: bool, cx: &mut Context<Self>) {
        let days = self.sessions_state.auto_clean_days;
        if days == 0 && !silent {
            return;
        }
        let (name, root, epoch) = (
            self.workspace_name.clone(),
            self.workspace_root.clone(),
            self.workspace_epoch,
        );
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let reg = WorkspaceRegistry::default_location().map_err(|e| e.to_string())?;
                    let ws = reg
                        .register_or_resolve(&name, &root, ContextClock::System.now_ms())
                        .map_err(|e| e.to_string())?;
                    let ws_dir = reg.workspace_dir(&ws.id);
                    if !ws_dir.join(CATALOG_DB_FILENAME).is_file() {
                        return Ok(SessionCleanupReport::default());
                    }
                    host.clean_expired_context_sessions(&ws_dir, &ws.id, days, ContextClock::System)
                        .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok(rep) => {
                        let (del, fail) = (rep.deleted_sessions.len(), rep.failed_sessions.len());
                        if !silent || del > 0 || fail > 0 {
                            v.status_notice = Some(format!(
                                "Cleaned {del} expired session(s) ({} protected, {fail} failed).",
                                rep.skipped_protected
                            ));
                            v.refresh_context_sessions_async(cx);
                        }
                    }
                    Err(msg) if !silent => v.error_notice = Some(msg),
                    Err(msg) => tracing::debug!(error = %msg, "background auto-clean failed"),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "clean expired sessions dropped");
            }
        })
        .detach();
    }
}
