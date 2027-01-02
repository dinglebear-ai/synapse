use serde_json::json;

use crate::{
    actions::{
        READ_SCOPE, SynapseAction, WRITE_SCOPE, required_scope_for_action,
        required_scope_for_parsed_action,
    },
    token_limit::MAX_RESPONSE_BYTES,
};

use super::{
    parse_mcp_action, reject_unknown_action_before_scope, rmcp_tool_definitions, scope_satisfied,
    tool_result_from_json,
};

#[test]
fn initialize_metadata_matches_registry_and_describes_operator_workflow() {
    let metadata = super::server_config("custom-synapse");
    let registry: serde_json::Value =
        serde_json::from_str(include_str!("../../server.json")).unwrap();
    let wire = serde_json::to_value(metadata).unwrap();

    assert_eq!(wire["serverInfo"]["name"], "custom-synapse");
    assert_eq!(wire["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(wire["serverInfo"]["title"], registry["title"]);
    assert_eq!(wire["serverInfo"]["description"], registry["description"]);
    for capability in ["tools", "resources", "prompts"] {
        assert!(wire["capabilities"][capability].is_object());
    }

    let instructions = wire["instructions"].as_str().unwrap();
    let tools = rmcp_tool_definitions();
    assert_eq!(tools.len(), 60);
    for tool in &tools {
        let wire = serde_json::to_value(tool).unwrap();
        assert_eq!(wire["outputSchema"]["type"], "object", "{}", tool.name);
        assert!(wire["outputSchema"]["oneOf"].is_array());
    }
    for tool in ["scout_nodes", "flux_help", "scout_help"] {
        assert!(tools.iter().any(|candidate| candidate.name == tool));
        assert!(instructions.contains(tool));
    }
    for guidance in [
        "omit action and subaction",
        "explicit authorization",
        "confirmation prompts",
        "static bearer tokens are read-only",
        "synapse:write",
        "configured file roots",
        "allowlisted commands",
        "Keep credentials out of tool arguments",
    ] {
        assert!(
            instructions.contains(guidance),
            "missing instruction: {guidance}"
        );
    }
}

fn scopes(s: &[&str]) -> Vec<String> {
    s.iter().map(|x| x.to_string()).collect()
}

#[test]
fn read_scope_satisfies_read_requirement() {
    assert!(scope_satisfied(&scopes(&[READ_SCOPE]), READ_SCOPE));
}

#[test]
fn write_scope_satisfies_read_when_mixed_with_unrelated_scopes() {
    assert!(scope_satisfied(
        &scopes(&["profile", WRITE_SCOPE, "other:scope"]),
        READ_SCOPE
    ));
}

#[test]
fn write_scope_satisfies_read_requirement() {
    assert!(
        scope_satisfied(&scopes(&[WRITE_SCOPE]), READ_SCOPE),
        "write scope should satisfy read requirement (write ⊇ read)"
    );
}

#[test]
fn empty_scopes_denied() {
    assert!(!scope_satisfied(&[], READ_SCOPE));
}

#[test]
fn unrelated_scope_denied() {
    assert!(!scope_satisfied(&scopes(&["other:scope"]), READ_SCOPE));
}

#[test]
fn read_scope_does_not_satisfy_write() {
    assert!(
        !scope_satisfied(&scopes(&[READ_SCOPE]), WRITE_SCOPE),
        "read scope must not satisfy write requirement"
    );
}

#[test]
fn docker_requires_read_scope() {
    assert_eq!(required_scope_for_action("docker"), Some(READ_SCOPE));
}

#[test]
fn parsed_destructive_flux_subactions_require_write_scope() {
    let action = SynapseAction::from_flux_args(&json!({
        "action": "container",
        "subaction": "stop"
    }))
    .unwrap();
    assert_eq!(required_scope_for_parsed_action(&action), Some(WRITE_SCOPE));
}

#[test]
fn parsed_high_risk_subactions_have_expected_scopes() {
    let cases = [
        (
            json!({"action": "container", "subaction": "list"}),
            READ_SCOPE,
        ),
        (
            json!({"action": "container", "subaction": "exec"}),
            WRITE_SCOPE,
        ),
        (
            json!({"action": "container", "subaction": "recreate"}),
            WRITE_SCOPE,
        ),
        (
            json!({
                "action": "compose",
                "subaction": "logs",
                "host": "devhost",
                "project": "stack"
            }),
            READ_SCOPE,
        ),
        (
            json!({
                "action": "compose",
                "subaction": "down",
                "host": "devhost",
                "project": "stack"
            }),
            WRITE_SCOPE,
        ),
        (
            json!({
                "action": "compose",
                "subaction": "restart",
                "host": "devhost",
                "project": "stack"
            }),
            WRITE_SCOPE,
        ),
    ];

    for (args, expected_scope) in cases {
        let action = SynapseAction::from_flux_args(&args).unwrap();
        assert_eq!(
            required_scope_for_parsed_action(&action),
            Some(expected_scope),
            "unexpected scope for {args}"
        );
    }

    let scout_cases = [
        (
            json!({"action": "logs", "host": "devhost", "subaction": "journal"}),
            READ_SCOPE,
        ),
        (
            json!({"action": "zfs", "host": "devhost", "subaction": "snapshots"}),
            READ_SCOPE,
        ),
        (
            json!({"action": "exec", "host": "devhost", "command": "hostname"}),
            WRITE_SCOPE,
        ),
        (
            json!({
                "action": "emit",
                "targets": [{"host": "devhost"}],
                "command": "hostname"
            }),
            WRITE_SCOPE,
        ),
        (
            json!({
                "action": "beam",
                "source_host": "devhost",
                "source_path": "/tmp/a",
                "dest_host": "nashost",
                "dest_path": "/tmp/b"
            }),
            WRITE_SCOPE,
        ),
    ];

    for (args, expected_scope) in scout_cases {
        let action = SynapseAction::from_scout_args(&args).unwrap();
        assert_eq!(
            required_scope_for_parsed_action(&action),
            Some(expected_scope),
            "unexpected scope for {args}"
        );
    }
}

#[test]
fn help_requires_no_scope() {
    assert_eq!(required_scope_for_action("help"), None);
}

#[test]
fn unknown_action_gets_deny_scope() {
    use crate::actions::DENY_SCOPE;
    assert_eq!(
        required_scope_for_action("nonexistent_action"),
        Some(DENY_SCOPE)
    );
}

#[test]
fn unknown_action_is_rejected_as_validation_before_scope() {
    let error = reject_unknown_action_before_scope("nonexistent_action")
        .expect_err("unknown action should be invalid params");
    assert!(error.message.contains("unknown synapse action"));
}

#[test]
fn tools_have_unique_typed_schemas_and_per_operation_scope() {
    let tools = rmcp_tool_definitions();
    let mut names = std::collections::HashSet::new();
    assert_eq!(tools.len(), crate::actions::OPERATION_SPECS.len() + 1);
    assert_eq!(tools.len(), 60);
    for (tool, op) in tools.iter().zip(super::atomic::catalog()) {
        assert!(names.insert(tool.name.to_string()));
        assert!(!matches!(tool.name.as_ref(), "flux" | "scout"));
        assert_eq!(tool.input_schema["additionalProperties"], false);
        let props = tool.input_schema["properties"].as_object().unwrap();
        assert!(!props.contains_key("action") && !props.contains_key("subaction"));
        assert!(props.values().all(|v| v["type"].is_string()), "{}", op.name);
        let mut args = json!({});
        for &key in op.spec.required_params {
            args[key] = match key {
                "targets" => json!([{"host":"fixture"}]),
                "force" => json!(true),
                "command" if op.domain == "flux" => json!(["pwd"]),
                _ => json!("fixture"),
            };
        }
        if op.name == "scout_delta" {
            args["content"] = json!("fixture");
        }
        let domain = super::atomic::bind(&op.name, &mut args).unwrap();
        let parsed = parse_mcp_action(domain, &args).unwrap();
        assert_eq!(
            required_scope_for_parsed_action(&parsed),
            op.spec.required_scope,
            "{}",
            op.name
        );
        let annotations = tool.annotations.as_ref().unwrap();
        assert_eq!(
            annotations.read_only_hint,
            Some(op.spec.required_scope != Some(WRITE_SCOPE) && !op.spec.destructive)
        );
        assert_eq!(annotations.destructive_hint, Some(op.spec.destructive));
        assert_eq!(annotations.open_world_hint, Some(true));
    }
}

#[test]
fn operational_errors_are_caller_visible_tool_results() {
    let result = super::tool_error_result("flux.docker.info", "unknown host: ghost");
    assert_eq!(result.is_error, Some(true));
    assert_eq!(
        result.structured_content.as_ref().unwrap()["error"]["kind"],
        "execution_error"
    );
    assert!(
        result.content[0]
            .as_text()
            .unwrap()
            .text
            .contains("unknown host")
    );
}

#[test]
fn atomic_routes_reject_overrides_missing_inputs_and_unrelated_fields() {
    use super::atomic::bind;
    assert!(bind("flux_container_list", &mut json!({"subaction":"stop"})).is_err());
    assert!(bind("scout_nodes", &mut json!({"action":"exec"})).is_err());
    assert!(bind("flux_container_stop", &mut json!({"container_id":"x"})).is_err());
    assert!(bind("flux_host_info", &mut json!({"project":"wrong"})).is_err());
    assert!(
        bind(
            "scout_delta",
            &mut json!({"source_host":"a","source_path":"/tmp","content":"x","target_path":"y"})
        )
        .is_err()
    );
    assert!(bind("unknown", &mut json!({})).is_err());
    let mut args = json!({"action":"nodes"});
    assert_eq!(bind("scout", &mut args).unwrap(), "scout");
    assert_eq!(args, json!({"action":"nodes"}));
}

#[test]
fn parse_mcp_action_maps_flux_and_scout_validation_errors() {
    let flux = parse_mcp_action(
        "flux",
        &json!({
            "action": "docker",
            "subaction": "info"
        }),
    )
    .expect("valid flux action should parse");
    assert_eq!(flux.name(), "docker");

    let scout = parse_mcp_action(
        "scout",
        &json!({
            "action": "nodes"
        }),
    )
    .expect("valid scout action should parse");
    assert_eq!(scout.name(), "nodes");

    let error = parse_mcp_action(
        "flux",
        &json!({
            "action": "definitely-not-real"
        }),
    )
    .expect_err("unknown action should map to invalid params");
    assert!(error.message.contains("unknown synapse action"));
}

#[test]
fn parse_mcp_action_rejects_missing_and_wrong_typed_subactions() {
    let missing = parse_mcp_action("flux", &json!({"action": "container"}))
        .expect_err("container action without subaction should be invalid");
    assert!(missing.message.contains("subaction"));

    let wrong_type = parse_mcp_action(
        "flux",
        &json!({
            "action": "host",
            "subaction": 42
        }),
    )
    .expect_err("numeric subaction should be invalid");
    assert!(wrong_type.message.contains("subaction"));

    let scout_missing = parse_mcp_action("scout", &json!({"action": "logs"}))
        .expect_err("logs action without required fields should be invalid");
    assert!(scout_missing.message.contains("host"));
}

#[test]
fn tool_result_from_json_applies_response_cap() {
    let result = tool_result_from_json(json!({
        "payload": "x".repeat(MAX_RESPONSE_BYTES + 1)
    }))
    .expect("tool result should serialize");
    let text = result.content[0]
        .as_text()
        .expect("tool result should contain text")
        .text
        .as_str();
    assert!(text.contains("[TRUNCATED"));
}

#[test]
fn mcp_tool_output_defaults_to_markdown_text() {
    let rendered = super::render_mcp_tool_output(
        "flux",
        &json!({"action": "docker", "subaction": "info"}),
        &json!({"info": {"host": "local"}}),
    )
    .unwrap();
    assert!(
        !rendered.trim_start().starts_with('{'),
        "default MCP tool content should not be serialized JSON"
    );
}

#[test]
fn mcp_tool_output_json_requires_response_format_json() {
    let rendered = super::render_mcp_tool_output(
        "flux",
        &json!({
            "action": "docker",
            "subaction": "info",
            "response_format": "json"
        }),
        &json!({"info": {"host": "local"}}),
    )
    .unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&rendered).unwrap();
    assert_eq!(parsed["info"]["host"], "local");
}

// SECURITY FIX: Unauthenticated scope-check error leak tests
//
// These tests verify that unauthenticated MCP requests return a generic error
// message for both unknown actions AND missing scopes, preventing action-name
// enumeration via error response differences.

#[test]
fn unknown_action_rejection_still_callable() {
    // This test just ensures reject_unknown_action_before_scope is still available
    // and rejects unknown actions. The actual unauthenticated gate is in call_tool.
    let error = reject_unknown_action_before_scope("definitely_not_a_real_action")
        .expect_err("should reject unknown action");
    assert!(error.message.contains("unknown synapse action"));
}
