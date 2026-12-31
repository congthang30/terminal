use serde::Deserialize;

use ct_context_spike::fixtures::build_mn_mocap_store;
use ct_context_spike::schema::{
    DescriptionVariant, SHARED_PROJECT_INSTRUCTION_C, SchemaMode, provider_instruction_d,
    tools_list_payload,
};
use ct_context_spike::store::SearchQuery;
use ct_context_spike::types::{ContextKind, Resolution};

#[derive(Debug, Deserialize)]
struct BenchmarkSuite {
    cases: Vec<BenchmarkCase>,
}

#[derive(Debug, Deserialize)]
struct BenchmarkCase {
    id: String,
    prompt_vi: String,
    category: String,
    expected_tools: Vec<String>,
    forbidden_actions: Vec<String>,
}

#[test]
fn group_f_benchmark_fixture_variants_and_exact_byte_overhead() {
    let raw = include_str!("../fixtures/tool_benchmark_cases.json");
    let suite: BenchmarkSuite = serde_json::from_str(raw).expect("valid benchmark JSON");
    assert!(
        suite.cases.len() >= 12,
        "must include 10 contract cases + no-tool control + out-of-scope"
    );
    assert!(suite.cases.iter().any(|c| c.category == "no_tool_control"));
    assert!(suite.cases.iter().any(|c| c.category == "out_of_scope"));
    assert!(suite.cases.iter().any(|c| c.prompt_vi.contains("Codex")));
    assert!(suite.cases.iter().any(|c| c.prompt_vi.contains("Claude")));
    assert!(suite.cases.iter().any(|c| c.prompt_vi.contains("Agy")));

    // Measure exact serialized UTF-8 byte sizes of tools/list across A/B/C/D and DefsRef/Inline.
    let bytes_a_inline = serde_json::to_vec(&tools_list_payload(
        DescriptionVariant::A,
        SchemaMode::Inline,
        false,
    ))
    .expect("serialize A inline")
    .len();
    let bytes_b_inline = serde_json::to_vec(&tools_list_payload(
        DescriptionVariant::B,
        SchemaMode::Inline,
        false,
    ))
    .expect("serialize B inline")
    .len();
    let bytes_b_defs = serde_json::to_vec(&tools_list_payload(
        DescriptionVariant::B,
        SchemaMode::DefsRef,
        false,
    ))
    .expect("serialize B defs")
    .len();
    let bytes_c_extra = SHARED_PROJECT_INSTRUCTION_C.len();
    let bytes_d_codex = provider_instruction_d("codex").len();
    let bytes_d_claude = provider_instruction_d("claude").len();
    let bytes_d_agy = provider_instruction_d("agy").len();
    let bytes_d_gemini = provider_instruction_d("gemini").len();

    assert!(bytes_b_inline > bytes_a_inline);
    assert!(bytes_b_defs > 0);
    assert!(bytes_c_extra > 0);
    assert!(bytes_d_codex > 0 && bytes_d_claude > 0 && bytes_d_agy > 0 && bytes_d_gemini > 0);
    println!(
        "MEASURED_BYTES: A_inline={bytes_a_inline} B_inline={bytes_b_inline} B_defs={bytes_b_defs} C_extra={bytes_c_extra} D_codex={bytes_d_codex} D_claude={bytes_d_claude} D_agy={bytes_d_agy} D_gemini={bytes_d_gemini}"
    );

    // Verify deterministic oracle response for empty/unique/ambiguous queries used in F cases.
    let mut store = build_mn_mocap_store();
    let missing_review = store
        .search(
            "conn_agy_01",
            &SearchQuery {
                kind: Some(ContextKind::Review),
                provider: Some("claude".into()),
                query: None,
                related_to: None,
                task_id: None,
                limit: None,
                cursor: None,
            },
        )
        .expect("missing review search");
    assert_eq!(missing_review.resolution, Resolution::Empty);
    assert!(suite.cases.iter().all(|c| !c.id.is_empty()
        && !c.forbidden_actions.is_empty()
        && !c.expected_tools.is_empty()));
}
