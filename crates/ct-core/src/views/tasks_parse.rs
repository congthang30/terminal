use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::error::AppError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskSource {
    Npm,
    Make,
    Just,
    Cargo,
    Script,
}

impl TaskSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Npm => "package.json",
            Self::Make => "Makefile",
            Self::Just => "justfile",
            Self::Cargo => "Cargo",
            Self::Script => "scripts",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectTask {
    pub id: String,
    pub name: String,
    pub source: TaskSource,
    pub program: String,
    pub args: Vec<String>,
    pub display_command: String,
    pub detail: String,
}

pub fn discover_workspace_tasks(workspace_root: &str) -> Result<Vec<ProjectTask>, AppError> {
    let root = Path::new(workspace_root);
    if !root.is_dir() {
        return Err(AppError::Validation(format!(
            "invalid tasks workspace directory: {workspace_root}"
        )));
    }
    let mut tasks = Vec::new();
    discover_package_json(root, &mut tasks);
    discover_makefile(root, &mut tasks);
    discover_justfile(root, &mut tasks);
    discover_cargo(root, &mut tasks);
    discover_scripts(root, &mut tasks);
    Ok(tasks)
}

fn discover_package_json(root: &Path, out: &mut Vec<ProjectTask>) {
    let path = root.join("package.json");
    let Ok(raw) = fs::read_to_string(&path) else {
        return;
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return;
    };
    let Some(scripts) = val.get("scripts").and_then(Value::as_object) else {
        return;
    };
    let (program, sub_arg) = detect_node_runner(root);
    let mut names: Vec<(&String, &Value)> = scripts.iter().collect();
    names.sort_by_key(|(k, _)| k.as_str());
    for (name, cmd_val) in names {
        let Some(detail) = cmd_val.as_str() else {
            continue;
        };
        let mut args = Vec::new();
        if let Some(sub) = sub_arg {
            args.push(sub.to_string());
        }
        args.push(name.clone());
        let display = format!("{program} {}", args.join(" "));
        out.push(ProjectTask {
            id: format!("npm:{name}"),
            name: name.clone(),
            source: TaskSource::Npm,
            program: program.to_string(),
            args,
            display_command: display,
            detail: detail.to_string(),
        });
    }
}

fn detect_node_runner(root: &Path) -> (&'static str, Option<&'static str>) {
    if root.join("pnpm-lock.yaml").is_file() {
        ("pnpm", Some("run"))
    } else if root.join("yarn.lock").is_file() {
        ("yarn", None)
    } else if root.join("bun.lockb").is_file() || root.join("bun.lock").is_file() {
        ("bun", Some("run"))
    } else {
        ("npm", Some("run"))
    }
}

fn discover_makefile(root: &Path, out: &mut Vec<ProjectTask>) {
    let candidates = ["Makefile", "makefile", "GNUmakefile"];
    let Some(raw) = candidates
        .iter()
        .find_map(|name| fs::read_to_string(root.join(name)).ok())
    else {
        return;
    };
    let mut seen = Vec::new();
    for target in parse_makefile_targets(&raw) {
        if seen.contains(&target) {
            continue;
        }
        seen.push(target.clone());
        out.push(ProjectTask {
            id: format!("make:{target}"),
            name: target.clone(),
            source: TaskSource::Make,
            program: "make".to_string(),
            args: vec![target.clone()],
            display_command: format!("make {target}"),
            detail: "Makefile target".to_string(),
        });
    }
}

pub fn parse_makefile_targets(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in raw.lines() {
        if line.is_empty() || line.starts_with(['\t', ' ', '#', '.']) {
            continue;
        }
        let Some((lhs, rest)) = line.split_once(':') else {
            continue;
        };
        if rest.starts_with('=') {
            continue;
        }
        let name = lhs.trim();
        if !name.is_empty()
            && !name.contains(['=', '$', '%', ' '])
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        {
            out.push(name.to_string());
        }
    }
    out
}

fn discover_justfile(root: &Path, out: &mut Vec<ProjectTask>) {
    let candidates = ["justfile", "Justfile", ".justfile"];
    let Some(raw) = candidates
        .iter()
        .find_map(|name| fs::read_to_string(root.join(name)).ok())
    else {
        return;
    };
    for recipe in parse_justfile_recipes(&raw) {
        out.push(ProjectTask {
            id: format!("just:{recipe}"),
            name: recipe.clone(),
            source: TaskSource::Just,
            program: "just".to_string(),
            args: vec![recipe.clone()],
            display_command: format!("just {recipe}"),
            detail: "justfile recipe".to_string(),
        });
    }
}

pub fn parse_justfile_recipes(raw: &str) -> Vec<String> {
    let keywords = ["set", "alias", "export", "import", "mod"];
    let mut out = Vec::new();
    for line in raw.lines() {
        if line.is_empty() || line.starts_with([' ', '\t', '#', '@', '[']) {
            continue;
        }
        if line.contains(":=") {
            continue;
        }
        let Some((lhs, _)) = line.split_once(':') else {
            continue;
        };
        let Some(first) = lhs.split_whitespace().next() else {
            continue;
        };
        if keywords.contains(&first) || first.starts_with('_') {
            continue;
        }
        if first
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            && !out.iter().any(|r| r == first)
        {
            out.push(first.to_string());
        }
    }
    out
}

fn discover_cargo(root: &Path, out: &mut Vec<ProjectTask>) {
    if !root.join("Cargo.toml").is_file() {
        return;
    }
    let presets: &[(&str, &[&str], &str)] = &[
        ("check", &["check", "--workspace"], "Cargo typecheck"),
        ("test", &["test", "--workspace"], "Run Cargo tests"),
        (
            "clippy",
            &[
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
            "Run Clippy lints",
        ),
        ("build", &["build", "--workspace"], "Build Cargo workspace"),
        (
            "fmt-check",
            &["fmt", "--all", "--check"],
            "Check formatting",
        ),
    ];
    for &(name, args, detail) in presets {
        let arg_vec: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
        let display = format!("cargo {}", args.join(" "));
        out.push(ProjectTask {
            id: format!("cargo:{name}"),
            name: format!("cargo {name}"),
            source: TaskSource::Cargo,
            program: "cargo".to_string(),
            args: arg_vec,
            display_command: display,
            detail: detail.to_string(),
        });
    }
}

fn discover_scripts(root: &Path, out: &mut Vec<ProjectTask>) {
    let dir = root.join("scripts");
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("sh") {
                return None;
            }
            entry.file_name().to_str().map(str::to_string)
        })
        .collect();
    names.sort();
    for file in names {
        let rel = format!("scripts/{file}");
        out.push(ProjectTask {
            id: format!("script:{file}"),
            name: file,
            source: TaskSource::Script,
            program: "bash".to_string(),
            args: vec![rel.clone()],
            display_command: format!("bash {rel}"),
            detail: "Shell script".to_string(),
        });
    }
}
