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
