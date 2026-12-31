use ct_core::context::{
    ContextError, EntryDetails, EntryKind, EntryRef, ProviderId, PublishInput, ReadInput,
    SearchInput, ThreadId,
};
use serde::Deserialize;
use serde_json::Value;

pub const MAX_PUBLISH_ARGS_BYTES: usize = 40 * 1024;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSearchArgs {
    kind: Option<EntryKind>,
    provider: Option<ProviderId>,
    query: Option<String>,
    related_to: Option<EntryRef>,
    task_id: Option<String>,
    limit: Option<usize>,
    cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawReadArgs {
    #[serde(rename = "ref")]
    entry_ref: EntryRef,
    bytes: Option<usize>,
    cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPublishArgs {
    kind: EntryKind,
    body: String,
    title: Option<String>,
    summary: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    task_id: Option<String>,
    #[serde(default)]
    parents: Vec<EntryRef>,
    supersedes: Option<EntryRef>,
    details: Option<EntryDetails>,
}

pub fn parse_search_args(args: Value) -> Result<SearchInput, ContextError> {
    let raw: RawSearchArgs = serde_json::from_value(args)
        .map_err(|_| ContextError::invalid("invalid context_search arguments"))?;
    if let Some(ref q) = raw.query
        && (q.is_empty() || q.chars().count() > 256)
    {
        return Err(ContextError::invalid("query length out of range"));
    }
    if let Some(ref c) = raw.cursor
        && (c.is_empty() || c.len() > 256)
    {
        return Err(ContextError::invalid("cursor length out of range"));
    }
    if let Some(ref rel) = raw.related_to
        && rel.version < 1
    {
        return Err(ContextError::invalid("related_to version must be >= 1"));
    }
    Ok(SearchInput {
        thread_id: None,
        kind: raw.kind,
        provider: raw.provider,
        provider_unknown_only: false,
        query: raw.query,
        related_to: raw.related_to,
        task_id: raw.task_id,
        limit: raw.limit,
        cursor: raw.cursor,
    })
}

pub fn parse_read_args(thread_id: ThreadId, args: Value) -> Result<ReadInput, ContextError> {
    let raw: RawReadArgs = serde_json::from_value(args)
        .map_err(|_| ContextError::invalid("invalid context_read arguments"))?;
    if raw.entry_ref.version < 1 {
        return Err(ContextError::invalid("ref.version must be >= 1"));
    }
    if let Some(ref c) = raw.cursor
        && (c.is_empty() || c.len() > 256)
    {
        return Err(ContextError::invalid("cursor length out of range"));
    }
    Ok(ReadInput {
        thread_id,
        entry_ref: raw.entry_ref,
        bytes: raw.bytes,
        cursor: raw.cursor,
    })
}

pub fn parse_publish_args(thread_id: ThreadId, args: Value) -> Result<PublishInput, ContextError> {
    let raw_size = serde_json::to_vec(&args)
        .map_err(|_| ContextError::invalid("arguments encode failed"))?
        .len();
    if raw_size > MAX_PUBLISH_ARGS_BYTES {
        return Err(ContextError::too_large(
            "context_publish arguments exceed 40 KiB limit",
        ));
    }
    let raw: RawPublishArgs = serde_json::from_value(args)
        .map_err(|_| ContextError::invalid("invalid context_publish arguments"))?;
    Ok(PublishInput {
        thread_id,
        kind: raw.kind,
        body: raw.body,
        title: raw.title,
        summary: raw.summary,
        tags: raw.tags,
        task_id: raw.task_id,
        parents: raw.parents,
        supersedes: raw.supersedes,
        details: raw.details,
        source_turn: None,
        audience_principals: None,
        verification_status: None,
        allow_duplicate_intent: false,
    })
}

pub fn parse_empty_args(args: &Value) -> Result<(), ContextError> {
    let Some(obj) = args.as_object() else {
        return Err(ContextError::invalid("arguments must be an object"));
    };
    if !obj.is_empty() {
        return Err(ContextError::invalid("unexpected arguments"));
    }
    Ok(())
}
