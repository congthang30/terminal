use std::process::{Command, Stdio};

use crate::error::AppError;

pub fn open_external_url(url: &str) -> Result<(), AppError> {
    let trimmed = url.trim();
    let is_allowed = trimmed.starts_with("http://") || trimmed.starts_with("https://");
    if !is_allowed || trimmed.chars().any(char::is_control) {
        return Err(AppError::Validation(format!(
            "refusing to open unsupported URL scheme: {trimmed}"
        )));
    }
    spawn_opener(trimmed)
}

#[cfg(target_os = "linux")]
fn spawn_opener(url: &str) -> Result<(), AppError> {
    Command::new("xdg-open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|err| AppError::PtyIo(format!("failed to invoke xdg-open: {err}")))
}

#[cfg(target_os = "macos")]
fn spawn_opener(url: &str) -> Result<(), AppError> {
    Command::new("open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|err| AppError::PtyIo(format!("failed to invoke open: {err}")))
}

#[cfg(target_os = "windows")]
fn spawn_opener(url: &str) -> Result<(), AppError> {
    Command::new("cmd")
        .args(["/C", "start", "", url])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|err| AppError::PtyIo(format!("failed to open URL: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_http_schemes_and_control_chars() {
        assert!(open_external_url("file:///etc/passwd").is_err());
        assert!(open_external_url("javascript:alert(1)").is_err());
        assert!(open_external_url("https://example.com\nrm -rf").is_err());
    }
}
