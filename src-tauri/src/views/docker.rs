use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::AppError;

const DEFAULT_LOG_TAIL: u32 = 120;
const MAX_LOG_TAIL: u32 = 1000;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DockerContainer {
    pub id: String,
    pub name: String,
    pub image: String,
    pub state: String,
    pub status: String,
    pub ports: String,
    pub project: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawDockerPsLine {
    #[serde(rename = "ID")]
    id: String,
    names: String,
    image: String,
    state: String,
    status: String,
    ports: String,
    #[serde(default)]
    labels: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerAction {
    Start,
    Stop,
    Restart,
}

impl ContainerAction {
    pub fn parse(raw: &str) -> Result<Self, AppError> {
        match raw {
            "start" => Ok(Self::Start),
            "stop" => Ok(Self::Stop),
            "restart" => Ok(Self::Restart),
            other => Err(AppError::Validation(format!(
                "unsupported docker action: {other}"
            ))),
        }
    }

    fn as_subcommand(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
        }
    }
}

pub fn list_containers() -> Result<Vec<DockerContainer>, AppError> {
    let output = Command::new("docker")
        .args(["ps", "-a", "--format", "{{json .}}"])
        .output()
        .map_err(|err| AppError::PtyIo(format!("failed to run docker CLI: {err}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(AppError::PtyIo(if stderr.is_empty() {
            "docker daemon unavailable".to_string()
        } else {
            stderr
        }));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut containers = parse_docker_ps_output(&stdout)?;
    containers.sort_by(|left, right| {
        let left_running = left.state == "running";
        let right_running = right.state == "running";
        right_running
            .cmp(&left_running)
            .then_with(|| left.project.cmp(&right.project))
            .then_with(|| left.name.cmp(&right.name))
    });
    Ok(containers)
}

pub fn run_container_action(container_id: &str, action: ContainerAction) -> Result<(), AppError> {
    validate_container_id(container_id)?;
    let output = Command::new("docker")
        .args([action.as_subcommand(), container_id])
        .output()
        .map_err(|err| AppError::PtyIo(format!("failed to run docker CLI: {err}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(AppError::PtyIo(if stderr.is_empty() {
            format!("docker {} failed", action.as_subcommand())
        } else {
            stderr
        }));
    }
    tracing::info!(
        container_id,
        action = action.as_subcommand(),
        "docker action succeeded"
    );
    Ok(())
}

pub fn fetch_container_logs(container_id: &str, tail: Option<u32>) -> Result<String, AppError> {
    validate_container_id(container_id)?;
    let tail_count = tail.unwrap_or(DEFAULT_LOG_TAIL).clamp(1, MAX_LOG_TAIL);
    let tail_arg = tail_count.to_string();
    let output = Command::new("docker")
        .args(["logs", "--tail", &tail_arg, container_id])
        .output()
        .map_err(|err| AppError::PtyIo(format!("failed to run docker logs: {err}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(AppError::PtyIo(if stderr.is_empty() {
            "docker logs failed".to_string()
        } else {
            stderr
        }));
    }

    let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr_text = String::from_utf8_lossy(&output.stderr);
    if !stderr_text.is_empty() {
        if !combined.is_empty() && !combined.ends_with('\n') {
            combined.push('\n');
        }
        combined.push_str(&stderr_text);
    }
    Ok(combined)
}

fn parse_docker_ps_output(stdout: &str) -> Result<Vec<DockerContainer>, AppError> {
    let mut containers = Vec::new();
    for line in stdout.lines().map(str::trim).filter(|val| !val.is_empty()) {
        let raw: RawDockerPsLine = serde_json::from_str(line)
            .map_err(|err| AppError::PtyIo(format!("invalid docker ps JSON: {err}")))?;
        containers.push(DockerContainer {
            id: raw.id,
            name: raw.names,
            image: raw.image,
            state: raw.state.to_lowercase(),
            status: raw.status,
            ports: raw.ports,
            project: extract_compose_project(&raw.labels),
        });
    }
    Ok(containers)
}

fn extract_compose_project(labels: &str) -> Option<String> {
    for pair in labels.split(',') {
        if let Some(value) = pair.strip_prefix("com.docker.compose.project=") {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn validate_container_id(container_id: &str) -> Result<(), AppError> {
    let is_valid = !container_id.is_empty()
        && container_id.len() <= 64
        && !container_id.starts_with('-')
        && container_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'));
    if !is_valid {
        return Err(AppError::Validation(format!(
            "invalid docker container id: {container_id}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_docker_ps_json_and_extracts_compose_project() {
        let sample = r#"{"ID":"b2aadbee2efa","Names":"fb-autopage-web","Image":"auto-facebook-web","State":"running","Status":"Up 1 hour","Ports":"0.0.0.0:3002->3002/tcp","Labels":"com.docker.compose.project=auto-facebook,com.docker.compose.service=web"}"#;
        let parsed = parse_docker_ps_output(sample).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "fb-autopage-web");
        assert_eq!(parsed[0].state, "running");
        assert_eq!(parsed[0].project.as_deref(), Some("auto-facebook"));
    }

    #[test]
    fn rejects_unsafe_container_ids() {
        assert!(validate_container_id("b2aadbee2efa").is_ok());
        assert!(validate_container_id("fb-autopage_web.1").is_ok());
        assert!(validate_container_id("").is_err());
        assert!(validate_container_id("--all").is_err());
        assert!(validate_container_id("abc;rm").is_err());
    }
}
