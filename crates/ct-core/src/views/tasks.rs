use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use crate::error::AppError;
use crate::pty::platform::signal_process_term;
pub use crate::views::tasks_parse::{ProjectTask, TaskSource, discover_workspace_tasks};

const MAX_TASK_OUTPUT_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskRunOutcome {
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
    pub output: String,
    pub is_truncated: bool,
}

impl TaskRunOutcome {
    pub fn is_success(&self) -> bool {
        self.exit_code == Some(0)
    }
}

pub fn run_project_task(
    workspace_root: &str,
    task: &ProjectTask,
    pid_slot: Option<Arc<AtomicU32>>,
) -> Result<TaskRunOutcome, AppError> {
    let root = Path::new(workspace_root);
    if !root.is_dir() {
        return Err(AppError::Validation(format!(
            "invalid tasks workspace directory: {workspace_root}"
        )));
    }
    let started = Instant::now();
    let mut child = Command::new(&task.program)
        .args(&task.args)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| AppError::PtyIo(format!("failed to start {}: {err}", task.program)))?;

    if let Some(slot) = &pid_slot {
        slot.store(child.id(), Ordering::Release);
    }

    let stdout_handle = child.stdout.take().map(spawn_bounded_reader);
    let stderr_handle = child.stderr.take().map(spawn_bounded_reader);

    let status = child
        .wait()
        .map_err(|err| AppError::PtyIo(format!("failed waiting on {}: {err}", task.program)))?;
    if let Some(slot) = &pid_slot {
        slot.store(0, Ordering::Release);
    }

    let (out_bytes, out_trunc) = join_reader(stdout_handle);
    let (err_bytes, err_trunc) = join_reader(stderr_handle);

    let mut combined = String::from_utf8_lossy(&out_bytes).into_owned();
    if !err_bytes.is_empty() {
        if !combined.is_empty() && !combined.ends_with('\n') {
            combined.push('\n');
        }
        combined.push_str(&String::from_utf8_lossy(&err_bytes));
    }

    Ok(TaskRunOutcome {
        exit_code: status.code(),
        duration_ms: started.elapsed().as_millis() as u64,
        output: combined,
        is_truncated: out_trunc || err_trunc,
    })
}

pub fn stop_running_task(pid: u32) -> Result<(), AppError> {
    if pid <= 1 {
        return Ok(());
    }
    signal_process_term(pid)
        .map_err(|err| AppError::PtyIo(format!("failed to stop task pid {pid}: {err}")))
}

fn spawn_bounded_reader<R: Read + Send + 'static>(
    mut reader: R,
) -> std::thread::JoinHandle<(Vec<u8>, bool)> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        let mut truncated = false;
        while let Ok(n) = reader.read(&mut chunk) {
            if n == 0 {
                break;
            }
            let remaining = MAX_TASK_OUTPUT_BYTES.saturating_sub(buf.len());
            if remaining == 0 {
                truncated = true;
                continue;
            }
            let take = n.min(remaining);
            buf.extend_from_slice(&chunk[..take]);
            if take < n {
                truncated = true;
            }
        }
        (buf, truncated)
    })
}

fn join_reader(handle: Option<std::thread::JoinHandle<(Vec<u8>, bool)>>) -> (Vec<u8>, bool) {
    handle
        .and_then(|h| h.join().ok())
        .unwrap_or_else(|| (Vec::new(), false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn runs_workspace_shell_script_and_captures_exit_status() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ct-tasks-run-{nanos}"));
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::write(dir.join("scripts/ok.sh"), "echo HELLO_TASK\n").unwrap();
        fs::write(dir.join("scripts/fail.sh"), "echo BOOM >&2\nexit 7\n").unwrap();

        let tasks = discover_workspace_tasks(dir.to_str().unwrap()).unwrap();
        let ok_task = tasks.iter().find(|t| t.name == "ok.sh").unwrap();
        let ok_res = run_project_task(dir.to_str().unwrap(), ok_task, None).unwrap();
        assert!(ok_res.is_success());
        assert!(ok_res.output.contains("HELLO_TASK"));

        let fail_task = tasks.iter().find(|t| t.name == "fail.sh").unwrap();
        let fail_res = run_project_task(dir.to_str().unwrap(), fail_task, None).unwrap();
        assert_eq!(fail_res.exit_code, Some(7));
        assert!(fail_res.output.contains("BOOM"));

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn discovers_all_five_project_task_sources() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ct-tasks-scan-{nanos}"));
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::write(dir.join("pnpm-lock.yaml"), "").unwrap();
        fs::write(
            dir.join("package.json"),
            r#"{"scripts":{"build":"vite build","dev":"vite"}}"#,
        )
        .unwrap();
        fs::write(
            dir.join("Makefile"),
            ".PHONY: test\nCC := gcc\ntest:\n\techo ok\nlint:\n\techo lint\n",
        )
        .unwrap();
        fs::write(
            dir.join("justfile"),
            "set shell := [\"bash\"]\ncheck:\n    echo hi\n_hidden:\n    echo no\n",
        )
        .unwrap();
        fs::write(dir.join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
        fs::write(
            dir.join("scripts/check.sh"),
            "#!/usr/bin/env bash\necho ok\n",
        )
        .unwrap();

        let tasks = discover_workspace_tasks(dir.to_str().unwrap()).unwrap();
        assert!(tasks.iter().any(|t| t.display_command == "pnpm run build"));
        assert!(tasks.iter().any(|t| t.display_command == "make test"));
        assert!(tasks.iter().any(|t| t.display_command == "just check"));
        assert!(!tasks.iter().any(|t| t.name == "_hidden"));
        assert!(tasks.iter().any(|t| t.source == TaskSource::Cargo));
        assert!(
            tasks
                .iter()
                .any(|t| t.display_command == "bash scripts/check.sh")
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
