use std::path::PathBuf;

use portable_pty::CommandBuilder;

use crate::pty::PtySpawnParams;

#[cfg(unix)]
const FALLBACK_SHELL: &str = "/bin/bash";
#[cfg(windows)]
const FALLBACK_SHELL: &str = "powershell.exe";

pub(crate) fn build_shell_command(params: &PtySpawnParams) -> CommandBuilder {
    let shell_path = resolve_shell_path(params.shell.as_deref());
    let mut command = CommandBuilder::new(&shell_path);
    apply_shell_args(&mut command, &shell_path);
    command.env("TERM", "xterm-256color");
    command.env("COLORTERM", "truecolor");
    command.env("TERM_PROGRAM", "ct-terminal");
    if let Some(dir) = resolve_cwd(params.cwd.as_deref()) {
        command.cwd(dir);
    }
    command
}

#[cfg(not(windows))]
fn resolve_shell_path(requested: Option<&str>) -> String {
    requested
        .filter(|value| !value.trim().is_empty())
        .map(String::from)
        .or_else(|| std::env::var("SHELL").ok().filter(|v| !v.trim().is_empty()))
        .unwrap_or_else(|| FALLBACK_SHELL.to_string())
}

#[cfg(windows)]
fn resolve_shell_path(requested: Option<&str>) -> String {
    if let Some(path) = requested.filter(|value| !value.trim().is_empty()) {
        return path.to_string();
    }
    for candidate in ["pwsh.exe", "powershell.exe"] {
        if find_on_path(candidate) {
            return candidate.to_string();
        }
    }
    std::env::var("COMSPEC")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| FALLBACK_SHELL.to_string())
}

#[cfg(windows)]
fn find_on_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|raw| std::env::split_paths(&raw).any(|dir| dir.join(name).is_file()))
}

#[cfg(not(windows))]
fn apply_shell_args(command: &mut CommandBuilder, _shell_path: &str) {
    command.arg("-l");
}

#[cfg(windows)]
fn apply_shell_args(command: &mut CommandBuilder, shell_path: &str) {
    let lower = shell_path.to_ascii_lowercase();
    if lower.ends_with("pwsh.exe")
        || lower.ends_with("pwsh")
        || lower.ends_with("powershell.exe")
        || lower.ends_with("powershell")
    {
        command.arg("-NoLogo");
    }
}

fn resolve_cwd(requested: Option<&str>) -> Option<PathBuf> {
    if let Some(raw) = requested {
        let candidate = PathBuf::from(raw);
        if candidate.is_dir() {
            return Some(candidate);
        }
        tracing::warn!(
            requested_cwd = raw,
            "requested cwd missing; falling back to home"
        );
    }
    dirs::home_dir().filter(|dir| dir.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn windows_default_shell_uses_powershell_or_comspec() {
        let resolved = resolve_shell_path(None).to_ascii_lowercase();
        assert!(
            resolved.ends_with("pwsh.exe")
                || resolved.ends_with("powershell.exe")
                || resolved.ends_with("cmd.exe"),
            "unexpected Windows shell: {resolved}"
        );
    }
}
