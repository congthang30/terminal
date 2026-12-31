use std::collections::{HashSet, VecDeque};

use rusqlite::Connection;

use crate::context::entry::{EntryKind, Freshness, Lifecycle, StoredEntryMetadata};
use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::policy::{Actor, is_visible_to_actor};

const MAX_GRAPH_DEPTH: usize = 6;
const MAX_GRAPH_NODES: usize = 64;

pub(crate) fn evaluate_entry_freshness(
    conn: &Connection,
    thread_id: &str,
    entry_id: &str,
    entry_kind: EntryKind,
    stored_freshness: Freshness,
    actor: &Actor,
) -> Result<Freshness, ContextError> {
    if stored_freshness == Freshness::Stale {
        return Ok(Freshness::Stale);
    }
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    visited.insert(entry_id.to_string());
    queue.push_back((entry_id.to_string(), 0usize));
    let mut result = stored_freshness;

    while let Some((current, depth)) = queue.pop_front() {
        if depth >= MAX_GRAPH_DEPTH {
            result = merge_freshness(result, Freshness::Potential);
            continue;
        }
        let parents = load_depends_parents(conn, thread_id, &current)?;
        for parent_id in parents {
            if visited.len() >= MAX_GRAPH_NODES {
                return Ok(merge_freshness(result, Freshness::Potential));
            }
            let parent_state = inspect_parent_node(conn, thread_id, &parent_id, actor)?;
            let impact = classify_parent_impact(entry_kind, depth, parent_state);
            result = merge_freshness(result, impact);
            if result == Freshness::Stale {
                return Ok(Freshness::Stale);
            }
            if visited.insert(parent_id.clone()) {
                queue.push_back((parent_id, depth + 1));
            }
        }
    }
    Ok(result)
}

#[derive(Debug, Clone, Copy)]
struct ParentState {
    lifecycle: Lifecycle,
    kind: EntryKind,
    freshness: Freshness,
    is_visible: bool,
}

fn inspect_parent_node(
    conn: &Connection,
    thread_id: &str,
    parent_id: &str,
    actor: &Actor,
) -> Result<Option<ParentState>, ContextError> {
    let mut stmt = conn
        .prepare(
            "SELECT lifecycle, kind, freshness, metadata FROM entry WHERE thread_id=?1 AND id=?2",
        )
        .map_err(map_sqlite_error)?;
    let mut rows = stmt
        .query(rusqlite::params![thread_id, parent_id])
        .map_err(map_sqlite_error)?;
    let Some(row) = rows.next().map_err(map_sqlite_error)? else {
        return Ok(None);
    };
    let lc = Lifecycle::parse_str(&row.get::<_, String>(0).map_err(map_sqlite_error)?)?;
    let kind = EntryKind::parse_str(&row.get::<_, String>(1).map_err(map_sqlite_error)?)?;
    let fresh = Freshness::parse_str(&row.get::<_, String>(2).map_err(map_sqlite_error)?)?;
    let meta_raw: Option<String> = row.get(3).map_err(map_sqlite_error)?;
    let is_visible = match meta_raw {
        None => false,
        Some(json) => {
            let meta: StoredEntryMetadata = serde_json::from_str(&json)
                .map_err(|_| ContextError::incompatible("corrupt metadata"))?;
            is_visible_to_actor(meta.audience_principals.as_deref(), actor)
        }
    };
    Ok(Some(ParentState {
        lifecycle: lc,
        kind,
        freshness: fresh,
        is_visible,
    }))
}

fn classify_parent_impact(
    child_kind: EntryKind,
    depth: usize,
    parent: Option<ParentState>,
) -> Freshness {
    let Some(p) = parent else {
        return Freshness::Stale;
    };
    if !p.is_visible || p.lifecycle == Lifecycle::Deleted {
        return Freshness::Stale;
    }
    if p.freshness == Freshness::Stale {
        return if depth == 0 && matches!(child_kind, EntryKind::Review | EntryKind::Test) {
            Freshness::Stale
        } else {
            Freshness::Potential
        };
    }
    if p.lifecycle == Lifecycle::Superseded {
        if depth == 0
            && matches!(child_kind, EntryKind::Review | EntryKind::Test)
            && matches!(p.kind, EntryKind::Implementation | EntryKind::Fix)
        {
            return Freshness::Stale;
        }
        return Freshness::Potential;
    }
    if p.freshness == Freshness::Potential {
        return Freshness::Potential;
    }
    Freshness::Valid
}

fn merge_freshness(a: Freshness, b: Freshness) -> Freshness {
    match (a, b) {
        (Freshness::Stale, _) | (_, Freshness::Stale) => Freshness::Stale,
        (Freshness::Potential, _) | (_, Freshness::Potential) => Freshness::Potential,
        _ => Freshness::Valid,
    }
}

fn load_depends_parents(
    conn: &Connection,
    thread_id: &str,
    child_id: &str,
) -> Result<Vec<String>, ContextError> {
    let mut stmt = conn
        .prepare("SELECT parent FROM link WHERE thread_id=?1 AND child=?2 AND relation='depends'")
        .map_err(map_sqlite_error)?;
    let rows = stmt
        .query_map(rusqlite::params![thread_id, child_id], |r| {
            r.get::<_, String>(0)
        })
        .map_err(map_sqlite_error)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(map_sqlite_error)?);
    }
    Ok(out)
}
