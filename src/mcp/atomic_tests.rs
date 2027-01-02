use super::{bind, catalog};
use serde_json::json;

#[test]
fn fields_are_specific_to_the_bound_operation() {
    let properties =
        |name: &str| &catalog().iter().find(|op| op.name == name).unwrap().schema["properties"];
    assert_eq!(
        properties("flux_container_exec")["command"]["type"],
        "array"
    );
    assert_eq!(properties("scout_exec")["command"]["type"], "string");
    assert!(properties("flux_container_list").get("command").is_none());
    assert!(properties("scout_logs_journal").get("unit").is_some());
    assert!(properties("scout_logs_auth").get("unit").is_none());
    assert!(properties("flux_container_list")["state"]["enum"].is_array());
    assert_eq!(properties("flux_docker_prune")["force"]["const"], true);
}

#[test]
fn all_routes_inject_their_own_selectors() {
    for op in catalog() {
        let mut args = json!({});
        for k in op.spec.required_params {
            args[*k] = json!("test");
        }
        if op.name == "scout_delta" {
            args["content"] = json!("inline");
        }
        let domain = bind(&op.name, &mut args).unwrap();
        assert_eq!(domain, op.domain);
        assert_eq!(args["action"], op.spec.action);
        assert_eq!(args["subaction"].as_str(), op.spec.subaction);
        assert!(!op.description.trim().is_empty());
    }
}

#[test]
fn named_tools_have_closed_typed_schemas_and_accurate_descriptions() {
    use std::collections::HashSet;

    let ops = catalog();
    assert_eq!(ops.len(), 60);
    assert_eq!(ops.iter().filter(|op| op.read_only()).count(), 39);
    assert_eq!(ops.iter().filter(|op| op.spec.destructive).count(), 12);
    let mut names = HashSet::new();
    for op in ops {
        assert!(names.insert(&op.name));
        assert!(!op.description.trim().is_empty());
        assert_eq!(op.schema["type"], "object");
        assert_eq!(op.schema["additionalProperties"], false);
        let properties = op.schema["properties"].as_object().unwrap();
        assert!(!properties.contains_key("action"));
        assert!(!properties.contains_key("subaction"));
        for parameter in op.spec.required_params {
            assert!(properties.contains_key(*parameter));
        }
        for property in properties.values() {
            assert!(property["type"].is_string());
            assert!(property["description"].is_string());
        }
    }
    let op = |name: &str| ops.iter().find(|op| op.name == name).unwrap();
    let pull = op("flux_docker_pull");
    assert!(!pull.read_only());
    assert!(!pull.spec.destructive);
    assert!(!pull.description.contains("Requires confirmation"));
    assert!(pull.description.contains("operator authorization"));
    assert!(
        op("flux_container_start").schema["properties"]["container_id"]["description"]
            .as_str()
            .unwrap()
            .contains("required")
    );
    assert!(
        op("flux_docker_info").schema["properties"]["host"]["description"]
            .as_str()
            .unwrap()
            .contains("omit")
    );
    let exec = &op("scout_exec").schema["properties"];
    assert!(
        exec["path"]["description"]
            .as_str()
            .unwrap()
            .contains("Optional")
    );
    assert_eq!(exec["timeout_secs"]["maximum"], 300);
    let emit = &op("scout_emit").schema["properties"];
    assert_eq!(emit["targets"]["minItems"], 1);
    assert_eq!(emit["targets"]["items"]["additionalProperties"], false);
    assert_eq!(emit["targets"]["items"]["required"], json!(["host"]));
    assert_eq!(emit["timeout_secs"]["maximum"], 300);
}
