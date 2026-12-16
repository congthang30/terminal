use crate::views::agents_proc::{
    ProcessProbe, agent_display_name, inspect_process_tree, match_known_agent_in_text,
};
use crate::views::agents_records::{RecordHint, inspect_agent_session_record};

pub use crate::views::agents_proc::send_local_desktop_notification;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentStatus {
    Starting,
    Running,
    WaitingForYou,
    Idle,
    Failed,
}

impl AgentStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Running => "running",
            Self::WaitingForYou => "waiting for you",
            Self::Idle => "idle",
            Self::Failed => "failed",
        }
    }

    pub fn needs_attention(self) -> bool {
        matches!(self, Self::WaitingForYou | Self::Failed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFidelity {
    SessionRecord,
    Limited,
    ProcessLevelOnly,
}

impl SourceFidelity {
    pub fn label(self) -> &'static str {
        match self {
            Self::SessionRecord => "session record",
            Self::Limited => "limited",
            Self::ProcessLevelOnly => "process-level only",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneSurface {
    Home,
    Terminal,
}

#[derive(Debug, Clone)]
pub struct PaneProbeInput {
    pub pane_id: String,
    pub group_id: Option<String>,
    pub surface: PaneSurface,
    pub workspace_name: String,
    pub title: String,
    pub cwd: String,
    pub startup_cmd: Option<String>,
    pub shell_pid: u32,
    pub foreground_pgid: Option<i32>,
    pub has_foreground_job: bool,
    pub is_exited: bool,
    pub exit_code: Option<u32>,
    pub has_spawn_error: bool,
    pub age_secs: u64,
}

#[derive(Debug, Clone)]
pub struct AgentPaneSnapshot {
    pub pane_id: String,
    pub group_id: Option<String>,
    pub surface: PaneSurface,
    pub workspace_name: String,
    pub title: String,
    pub cwd: String,
    pub agent_id: Option<String>,
    pub agent_label: String,
    pub foreground_proc: Option<String>,
    pub status: AgentStatus,
    pub fidelity: SourceFidelity,
    pub exit_code: Option<u32>,
    pub pid: u32,
}

pub fn inspect_agent_panes(inputs: Vec<PaneProbeInput>) -> Vec<AgentPaneSnapshot> {
    inputs
        .iter()
        .map(|input| {
            let proc_probe = inspect_process_tree(input.shell_pid, input.foreground_pgid);
            let agent_id = resolve_agent_id(input, &proc_probe);
            let record_hint = agent_id
                .as_deref()
                .filter(|id| *id == "claude" || *id == "codex")
                .and_then(|id| inspect_agent_session_record(id, &input.cwd));
            evaluate_pane_status(input, &proc_probe, record_hint)
        })
        .collect()
}

pub fn evaluate_pane_status(
    input: &PaneProbeInput,
    proc_probe: &ProcessProbe,
    record_hint: Option<RecordHint>,
) -> AgentPaneSnapshot {
    let agent_id = resolve_agent_id(input, proc_probe);
    let agent_label = agent_id
        .as_deref()
        .and_then(agent_display_name)
        .map(str::to_string)
        .or_else(|| proc_probe.detected_agent_name.clone())
        .or_else(|| proc_probe.foreground_comm.clone())
        .unwrap_or_else(|| "Shell".to_string());

    let (status, fidelity) = compute_status_and_fidelity(input, agent_id.as_deref(), record_hint);

    AgentPaneSnapshot {
        pane_id: input.pane_id.clone(),
        group_id: input.group_id.clone(),
        surface: input.surface,
        workspace_name: input.workspace_name.clone(),
        title: input.title.clone(),
        cwd: input.cwd.clone(),
        agent_id,
        agent_label,
        foreground_proc: proc_probe.foreground_comm.clone(),
        status,
        fidelity,
        exit_code: input.exit_code,
        pid: input.shell_pid,
    }
}

fn compute_status_and_fidelity(
    input: &PaneProbeInput,
    agent_id: Option<&str>,
    record_hint: Option<RecordHint>,
) -> (AgentStatus, SourceFidelity) {
    if input.has_spawn_error || (input.is_exited && input.exit_code != Some(0)) {
        return (AgentStatus::Failed, SourceFidelity::ProcessLevelOnly);
    }
    if input.is_exited {
        return (AgentStatus::Idle, SourceFidelity::ProcessLevelOnly);
    }
    let has_record_source = matches!(agent_id, Some("claude" | "codex"));
    if !input.has_foreground_job {
        let starting = input.startup_cmd.is_some() && input.age_secs <= 3;
        let st = if starting {
            AgentStatus::Starting
        } else {
            AgentStatus::Idle
        };
        let fid = if has_record_source {
            SourceFidelity::Limited
        } else {
            SourceFidelity::ProcessLevelOnly
        };
        return (st, fid);
    }
    if has_record_source {
        return match record_hint {
            Some(RecordHint::WaitingForYou) => {
                (AgentStatus::WaitingForYou, SourceFidelity::SessionRecord)
            }
            Some(RecordHint::Running) => (AgentStatus::Running, SourceFidelity::SessionRecord),
            None => (
                if input.age_secs <= 2 {
                    AgentStatus::Starting
                } else {
                    AgentStatus::Running
                },
                SourceFidelity::Limited,
            ),
        };
    }
    let status = if input.startup_cmd.is_some() && input.age_secs <= 2 {
        AgentStatus::Starting
    } else {
        AgentStatus::Running
    };
    (status, SourceFidelity::ProcessLevelOnly)
}

fn resolve_agent_id(input: &PaneProbeInput, proc_probe: &ProcessProbe) -> Option<String> {
    if let Some(id) = &proc_probe.detected_agent_id {
        return Some(id.clone());
    }
    let cmd = input.startup_cmd.as_deref()?;
    match_known_agent_in_text(cmd).map(|(id, _)| id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_input(cmd: Option<&str>, fg: bool) -> PaneProbeInput {
        PaneProbeInput {
            pane_id: "pane-1".into(),
            group_id: None,
            surface: PaneSurface::Home,
            workspace_name: "Demo".into(),
            title: "Agent".into(),
            cwd: "/tmp".into(),
            startup_cmd: cmd.map(str::to_string),
            shell_pid: 1000,
            foreground_pgid: fg.then_some(1001),
            has_foreground_job: fg,
            is_exited: false,
            exit_code: None,
            has_spawn_error: false,
            age_secs: 10,
        }
    }

    #[test]
    fn claude_uses_session_record_and_degrades_to_limited() {
        let inp = base_input(Some("claude"), true);
        let snap = evaluate_pane_status(
            &inp,
            &ProcessProbe::default(),
            Some(RecordHint::WaitingForYou),
        );
        assert_eq!(snap.status, AgentStatus::WaitingForYou);
        assert_eq!(snap.fidelity, SourceFidelity::SessionRecord);

        let fallback = evaluate_pane_status(&inp, &ProcessProbe::default(), None);
        assert_eq!(fallback.status, AgentStatus::Running);
        assert_eq!(fallback.fidelity, SourceFidelity::Limited);
    }

    #[test]
    fn non_record_agents_stay_process_level_only_and_never_guess_waiting() {
        let inp = base_input(Some("agy"), true);
        let snap = evaluate_pane_status(
            &inp,
            &ProcessProbe::default(),
            Some(RecordHint::WaitingForYou),
        );
        assert_eq!(snap.status, AgentStatus::Running);
        assert_eq!(snap.fidelity, SourceFidelity::ProcessLevelOnly);
    }

    #[test]
    fn exited_nonzero_reports_failed_and_zero_reports_idle() {
        let mut failed = base_input(Some("codex"), false);
        failed.is_exited = true;
        failed.exit_code = Some(1);
        assert_eq!(
            evaluate_pane_status(&failed, &ProcessProbe::default(), None).status,
            AgentStatus::Failed
        );

        let mut clean = base_input(None, false);
        clean.is_exited = true;
        clean.exit_code = Some(0);
        assert_eq!(
            evaluate_pane_status(&clean, &ProcessProbe::default(), None).status,
            AgentStatus::Idle
        );
    }
}
