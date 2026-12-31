use std::collections::HashMap;

use crate::context::digest::sha256_hex;

use super::types::CompiledContextPackage;

pub struct ContextPackageCache {
    max_entries: usize,
    entries: HashMap<String, CompiledContextPackage>,
}

impl ContextPackageCache {
    pub fn new(max_entries: usize) -> Self {
        Self {
            max_entries: max_entries.clamp(1, 512),
            entries: HashMap::new(),
        }
    }

    pub fn cache_key(
        workspace_id: &str,
        instance_id: &str,
        prompt: &str,
        budget_tokens: usize,
    ) -> String {
        let digest =
            sha256_hex(format!("{workspace_id}|{instance_id}|{budget_tokens}|{prompt}").as_bytes());
        digest[..32].to_string()
    }

    pub fn get_fresh(
        &self,
        key: &str,
        workspace_revision: i64,
        event_sequence: i64,
    ) -> Option<&CompiledContextPackage> {
        let pkg = self.entries.get(key)?;
        if pkg.workspace_revision == workspace_revision && pkg.event_sequence == event_sequence {
            Some(pkg)
        } else {
            None
        }
    }

    pub fn insert(&mut self, key: String, package: CompiledContextPackage) {
        if self.entries.len() >= self.max_entries && !self.entries.contains_key(&key) {
            self.entries.clear();
        }
        self.entries.insert(key, package);
    }

    pub fn invalidate_workspace(&mut self, workspace_id: &str) {
        self.entries
            .retain(|_, pkg| pkg.workspace_id.as_str() != workspace_id);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
