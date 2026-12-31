use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderSetupTemplate {
    pub provider_id: String,
    pub display_name: String,
    pub level1_status: String,
    pub level2_status: String,
    pub level3_status: String,
    pub register_command: String,
    pub session_config_snippet: String,
    pub calling_guidance: String,
    pub compatibility_notes: String,
}

pub fn generate_provider_templates(mcp_binary_path: &Path) -> Vec<ProviderSetupTemplate> {
    let bin = mcp_binary_path.to_string_lossy();
    vec![
        ProviderSetupTemplate {
            provider_id: "codex".into(),
            display_name: "OpenAI Codex CLI".into(),
            level1_status: "SUPPORTED (Manual Share in CT)".into(),
            level2_status: "READY (MCP stdio; Native Pilot NOT VERIFIED)".into(),
            level3_status: "OPT-IN DISABLED BY DEFAULT (Native Pilot NOT VERIFIED)".into(),
            register_command: format!(
                "codex mcp add ct-context -- \"{bin}\" --provider codex --inline-schema"
            ),
            session_config_snippet: format!(
                "codex -c 'mcp_servers.ct_context.command=\"{bin}\"' -c 'mcp_servers.ct_context.args=[\"--provider\",\"codex\",\"--inline-schema\"]'"
            ),
            calling_guidance: "Use the pinned shared thread for cross-agent requests. Publish only the requested deliverable with visible source references. Do not publish progress or hidden reasoning.".into(),
            compatibility_notes: "Never puts secrets or fixed grants into config. Requires active CT pairing or verified launch bootstrap.".into(),
        },
        ProviderSetupTemplate {
            provider_id: "claude".into(),
            display_name: "Claude Code".into(),
            level1_status: "SUPPORTED (Manual Share in CT)".into(),
            level2_status: "READY (MCP stdio; Native Pilot NOT VERIFIED)".into(),
            level3_status: "OPT-IN DISABLED BY DEFAULT (Native Pilot NOT VERIFIED)".into(),
            register_command: format!(
                "claude mcp add --scope local --transport stdio ct-context -- \"{bin}\" --provider claude --inline-schema"
            ),
            session_config_snippet: format!(
                "{{\n  \"mcpServers\": {{\n    \"ct-context\": {{\n      \"command\": \"{bin}\",\n      \"args\": [\"--provider\", \"claude\", \"--inline-schema\"]\n    }}\n  }}\n}}"
            ),
            calling_guidance: "For reviews, read the implementation and its authorized analysis and requirement parents. Separate reported tests from independently verified results. Ask if the revision is unclear.".into(),
            compatibility_notes: "Prefer session-only --mcp-config --strict-mcp-config for isolated runs. Never modifies user's ~/.claude settings automatically.".into(),
        },
        ProviderSetupTemplate {
            provider_id: "agy".into(),
            display_name: "Google Antigravity CLI (agy)".into(),
            level1_status: "SUPPORTED (Manual Share in CT)".into(),
            level2_status: "READY (Prefer --no-server isolated mode; Native Pilot NOT VERIFIED)".into(),
            level3_status: "UNSUPPORTED (NO-GO: Stop hook lacks verified final text)".into(),
            register_command: format!(
                "agy mcp add --type stdio ct-context -- \"{bin}\" --provider agy --inline-schema"
            ),
            session_config_snippet: format!(
                "{{\n  \"mcpServers\": {{\n    \"ct-context\": {{\n      \"command\": \"{bin}\",\n      \"args\": [\"--provider\", \"agy\", \"--inline-schema\"]\n    }}\n  }}\n}}"
            ),
            calling_guidance: "When asked to follow another agent, locate and read the exact analysis or review first. Check the target revision. Keep native approval prompts and share only when authorized.".into(),
            compatibility_notes: "Use `agy --no-server` when running concurrent Agy panes to prevent shared-server multiplexing. Level 3 stays UNSUPPORTED.".into(),
        },
        ProviderSetupTemplate {
            provider_id: "gemini".into(),
            display_name: "Gemini CLI".into(),
            level1_status: "SUPPORTED (Manual Share in CT)".into(),
            level2_status: "CONDITIONAL (Depends on account entitlement & NVM PATH; Native Pilot NOT VERIFIED)".into(),
            level3_status: "OPT-IN DISABLED BY DEFAULT (Native Pilot NOT VERIFIED)".into(),
            register_command: format!(
                "gemini mcp add --scope user --transport stdio ct-context -- \"{bin}\" --provider gemini --inline-schema"
            ),
            session_config_snippet: format!(
                "{{\n  \"mcpServers\": {{\n    \"ct-context\": {{\n      \"command\": \"{bin}\",\n      \"args\": [\"--provider\", \"gemini\", \"--inline-schema\"]\n    }}\n  }}\n}}"
            ),
            calling_guidance: "Use authorized shared references for cross-agent work. If unavailable or ambiguous, ask once. Never scan local conversation history as a substitute.".into(),
            compatibility_notes: "Unbound connections fail closed until explicitly paired in CT-Terminal.".into(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_four_provider_templates_with_zero_secrets() {
        let templates = generate_provider_templates(Path::new("/usr/bin/ct-context-mcp"));
        assert_eq!(templates.len(), 4);
        for t in &templates {
            assert!(t.register_command.contains("ct-context-mcp"));
            assert!(!t.register_command.contains("token"));
            assert!(!t.session_config_snippet.contains("secret"));
        }
        let agy = templates.iter().find(|t| t.provider_id == "agy");
        assert!(agy.is_some_and(|a| a.level3_status.contains("UNSUPPORTED")));
    }
}
