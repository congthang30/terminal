use std::collections::HashSet;

use serde_json::{Map, Value};

use crate::safety::is_valid_id;
use crate::store::{PublishRequest, ReadRequest, SearchQuery};
use crate::types::{
    ContextRef, ContractError, EntryDetails, ErrorCode, MAX_BODY_BYTES, MAX_DETAILS_BYTES,
    MAX_PUBLISH_ARGS_BYTES, MAX_READ_BYTES, MAX_SEARCH_LIMIT, MIN_READ_BYTES,
};

const SEARCH_FIELDS: &[&str] = &[
    "kind",
    "provider",
    "query",
    "related_to",
    "task_id",
    "limit",
    "cursor",
];
const READ_FIELDS: &[&str] = &["ref", "bytes", "cursor"];
const PUBLISH_FIELDS: &[&str] = &[
    "kind",
    "body",
    "title",
    "summary",
    "tags",
    "task_id",
    "parents",
    "supersedes",
    "details",
];

pub fn parse_search_args(raw: &Value) -> Result<SearchQuery, ContractError> {
    let obj = expect_object_keys(raw, SEARCH_FIELDS)?;
    let parsed: SearchQuery =
        serde_json::from_value(Value::Object(obj.clone())).map_err(|_| invalid())?;
    if let Some(prov) = &parsed.provider
        && !is_valid_id(prov)
    {
        return Err(invalid());
    }
    if let Some(tid) = &parsed.task_id
        && !is_valid_id(tid)
    {
        return Err(invalid());
    }
    if let Some(q) = &parsed.query
        && (q.is_empty() || q.len() > 256)
    {
        return Err(invalid());
    }
    if let Some(r) = &parsed.related_to {
        validate_ref(r)?;
    }
    if let Some(lim) = parsed.limit
        && !(1..=MAX_SEARCH_LIMIT).contains(&lim)
    {
        return Err(invalid());
    }
    if let Some(cur) = &parsed.cursor
        && (cur.is_empty() || cur.len() > 256)
    {
        return Err(invalid());
    }
    Ok(parsed)
}

pub fn parse_read_args(raw: &Value) -> Result<ReadRequest, ContractError> {
    let obj = expect_object_keys(raw, READ_FIELDS)?;
    let parsed: ReadRequest =
        serde_json::from_value(Value::Object(obj.clone())).map_err(|_| invalid())?;
    validate_ref(&parsed.reference)?;
    if let Some(b) = parsed.bytes
        && !(MIN_READ_BYTES..=MAX_READ_BYTES).contains(&b)
    {
        return Err(invalid());
    }
    if let Some(cur) = &parsed.cursor
        && (cur.is_empty() || cur.len() > 256)
    {
        return Err(invalid());
    }
    Ok(parsed)
}

pub fn parse_publish_args(raw: &Value) -> Result<PublishRequest, ContractError> {
    let raw_bytes = serde_json::to_vec(raw).map_err(|_| invalid())?.len();
    if raw_bytes > MAX_PUBLISH_ARGS_BYTES {
        return Err(ContractError::fatal(ErrorCode::TooLarge));
    }
    let obj = expect_object_keys(raw, PUBLISH_FIELDS)?;
    let parsed: PublishRequest =
        serde_json::from_value(Value::Object(obj.clone())).map_err(|_| invalid())?;
    if parsed.body.is_empty() {
        return Err(invalid());
    }
    if parsed.body.len() > MAX_BODY_BYTES {
        return Err(ContractError::fatal(ErrorCode::TooLarge));
    }
    validate_publish_optional_fields(&parsed)?;
    Ok(parsed)
}

fn validate_publish_optional_fields(parsed: &PublishRequest) -> Result<(), ContractError> {
    if let Some(t) = &parsed.title
        && (t.is_empty() || t.len() > 120)
    {
        return Err(invalid());
    }
    if let Some(s) = &parsed.summary
        && (s.is_empty() || s.len() > 320)
    {
        return Err(invalid());
    }
    if let Some(tid) = &parsed.task_id
        && !is_valid_id(tid)
    {
        return Err(invalid());
    }
    if let Some(tags) = &parsed.tags {
        validate_unique_strings(tags, 8, 32)?;
    }
    if let Some(parents) = &parsed.parents {
        validate_parents_list(parents)?;
    }
    if let Some(sup) = &parsed.supersedes {
        validate_ref(sup)?;
    }
    if let Some(details) = &parsed.details {
        validate_details_schema(details)?;
    }
    Ok(())
}

fn validate_parents_list(parents: &[ContextRef]) -> Result<(), ContractError> {
    if parents.len() > 8 {
        return Err(invalid());
    }
    let mut seen = HashSet::new();
    for parent in parents {
        validate_ref(parent)?;
        if !seen.insert(parent) {
            return Err(invalid());
        }
    }
    Ok(())
}

fn validate_details_schema(details: &EntryDetails) -> Result<(), ContractError> {
    let encoded_len = serde_json::to_vec(details).map_err(|_| invalid())?.len();
    if encoded_len > MAX_DETAILS_BYTES {
        return Err(ContractError::fatal(ErrorCode::TooLarge));
    }
    if let Some(changes) = &details.changes {
        if changes.len() > 16 {
            return Err(invalid());
        }
        let mut seen = HashSet::new();
        for item in changes {
            if item.file.is_empty()
                || item.file.len() > 256
                || !seen.insert((&item.file, item.action as u8))
            {
                return Err(invalid());
            }
        }
    }
    if let Some(issues) = &details.known_issues {
        validate_unique_strings(issues, 8, 256)?;
    }
    if let Some(steps) = &details.next_steps {
        validate_unique_strings(steps, 8, 256)?;
    }
    Ok(())
}

fn validate_unique_strings(
    items: &[String],
    max_items: usize,
    max_len: usize,
) -> Result<(), ContractError> {
    if items.len() > max_items {
        return Err(invalid());
    }
    let mut seen = HashSet::new();
    for item in items {
        if item.is_empty() || item.len() > max_len || !seen.insert(item) {
            return Err(invalid());
        }
    }
    Ok(())
}

fn validate_ref(reference: &ContextRef) -> Result<(), ContractError> {
    if !is_valid_id(&reference.id) || reference.version == 0 {
        return Err(invalid());
    }
    Ok(())
}

fn expect_object_keys<'a>(
    raw: &'a Value,
    allowed: &[&str],
) -> Result<&'a Map<String, Value>, ContractError> {
    let obj = raw.as_object().ok_or_else(invalid)?;
    for key in obj.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(invalid());
        }
    }
    Ok(obj)
}

fn invalid() -> ContractError {
    ContractError::fatal(ErrorCode::Invalid)
}
