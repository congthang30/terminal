use std::collections::HashSet;

use crate::context::entry::{EntryDetails, FileChange, TestSummary};
use crate::context::error::ContextError;
use crate::context::safety::{
    MAX_CHANGES, MAX_DETAILS_BYTES, MAX_ITEM_CHARS, MAX_LIST_ITEMS, MAX_RELATED_FILES,
    check_no_secrets, validate_optional_text, validate_safe_rel_path,
};

pub fn validate_details(
    details: Option<&EntryDetails>,
) -> Result<Option<EntryDetails>, ContextError> {
    let Some(det) = details else {
        return Ok(None);
    };
    let encoded_len = serde_json::to_vec(det)
        .map_err(|_| ContextError::invalid("details serialization failed"))?
        .len();
    if encoded_len > MAX_DETAILS_BYTES {
        return Err(ContextError::too_large("details exceed 4 KiB limit"));
    }
    let changes = validate_changes(det.changes.as_deref())?;
    let tests = validate_tests(det.tests.as_ref())?;
    let known_issues = validate_string_list(det.known_issues.as_deref(), "known_issues")?;
    let next_steps = validate_string_list(det.next_steps.as_deref(), "next_steps")?;
    Ok(Some(EntryDetails {
        changes,
        tests,
        known_issues,
        next_steps,
    }))
}

fn validate_changes(
    changes: Option<&[FileChange]>,
) -> Result<Option<Vec<FileChange>>, ContextError> {
    let Some(list) = changes else {
        return Ok(None);
    };
    if list.len() > MAX_CHANGES {
        return Err(ContextError::too_large("too many file changes"));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(list.len());
    for item in list {
        check_no_secrets(&item.file)?;
        let file = validate_safe_rel_path(&item.file)?;
        let next = FileChange {
            file,
            action: item.action,
        };
        if !seen.insert(next.clone()) {
            return Err(ContextError::invalid("duplicate file change entry"));
        }
        out.push(next);
    }
    Ok(Some(out))
}

fn validate_tests(tests: Option<&TestSummary>) -> Result<Option<TestSummary>, ContextError> {
    let Some(t) = tests else {
        return Ok(None);
    };
    if t.passed < 0 || t.failed < 0 {
        return Err(ContextError::invalid("negative test counts"));
    }
    let command = validate_optional_text(t.command.as_deref(), MAX_ITEM_CHARS, "tests.command")?;
    Ok(Some(TestSummary {
        passed: t.passed,
        failed: t.failed,
        command,
    }))
}

fn validate_string_list(
    list: Option<&[String]>,
    label: &str,
) -> Result<Option<Vec<String>>, ContextError> {
    let Some(items) = list else {
        return Ok(None);
    };
    if items.len() > MAX_LIST_ITEMS {
        return Err(ContextError::too_large(format!(
            "{label} exceeds max items"
        )));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Some(clean) = validate_optional_text(Some(item), MAX_ITEM_CHARS, label)? else {
            return Err(ContextError::invalid("empty list item"));
        };
        if !seen.insert(clean.clone()) {
            return Err(ContextError::invalid(format!("duplicate item in {label}")));
        }
        out.push(clean);
    }
    Ok(Some(out))
}

pub fn extract_related_files(details: Option<&EntryDetails>) -> Vec<String> {
    let Some(changes) = details.and_then(|d| d.changes.as_ref()) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    for ch in changes {
        if seen.insert(ch.file.clone()) {
            files.push(ch.file.clone());
            if files.len() >= MAX_RELATED_FILES {
                break;
            }
        }
    }
    files
}
