use super::*;
use crate::mcp::response::typed_tool_result;
use crate::synapse::HostConfig;

// Test the small JSON Schema vocabulary used by our output contracts. This is
// a fixture assertion, not a runtime schema engine or replacement for clients.
fn matches_schema(schema: &Value, value: &Value) -> bool {
    if let Some(expected) = schema.get("const") {
        if value != expected {
            return false;
        }
    }
    if let Some(values) = schema.get("enum").and_then(Value::as_array) {
        if !values.contains(value) {
            return false;
        }
    }
    if let Some(variants) = schema.get("anyOf").and_then(Value::as_array) {
        if !variants.iter().any(|s| matches_schema(s, value)) {
            return false;
        }
    }
    if let Some(variants) = schema.get("oneOf").and_then(Value::as_array) {
        if variants.iter().filter(|s| matches_schema(s, value)).count() != 1 {
            return false;
        }
    }
    match schema.get("type").and_then(Value::as_str) {
        Some("object") => {
            let Some(fields) = value.as_object() else {
                return false;
            };
            if let Some(required) = schema["required"].as_array() {
                if required
                    .iter()
                    .any(|v| !fields.contains_key(v.as_str().unwrap()))
                {
                    return false;
                }
            }
            for (key, field) in fields {
                if let Some(spec) = schema["properties"].get(key) {
                    if !matches_schema(spec, field) {
                        return false;
                    }
                } else {
                    match schema.get("additionalProperties") {
                        Some(Value::Bool(false)) => return false,
                        Some(spec @ Value::Object(_)) if !matches_schema(spec, field) => {
                            return false;
                        }
                        _ => {}
                    }
                }
            }
            true
        }
        Some("array") => value
            .as_array()
            .is_some_and(|items| items.iter().all(|v| matches_schema(&schema["items"], v))),
        Some("string") => value.is_string(),
        Some("integer") => value.is_i64() || value.is_u64(),
        Some("number") => value.is_number(),
        Some("boolean") => value.is_boolean(),
        Some("null") => value.is_null(),
        None => true,
        _ => false,
    }
}

fn assert_result(name: &str, value: Value) {
    let schema = Value::Object(schema(name));
    let rendered = typed_tool_result("fixture".into(), value.clone()).unwrap();
    let structured = rendered.structured_content.unwrap();
    assert_eq!(structured["result"], value);
    assert_eq!(structured["truncated"], false);
    assert!(matches_schema(&schema, &structured), "{name}: {structured}");
}

#[test]
fn all_operations_have_output_schema() {
    let ops = super::super::atomic::catalog();
    assert_eq!(ops.len(), 60);
    for op in ops {
        let schema = schema(&op.name);
        assert_eq!(schema["type"], "object");
        assert!(schema["oneOf"][0]["properties"]["result"].is_object());
        assert!(
            !matches_schema(
                &Value::Object(schema),
                &json!({"result":{"unexpected":true},"truncated":false})
            ),
            "{}",
            op.name
        );
    }
}

#[test]
fn fixtures_match_distinct_success_variants_and_existing_service_models() {
    // Exact shapes from service code, with actual serialized host model and
    // help payloads. No host, Docker daemon, command, or network access.
    for (name, domain) in [("flux_help", "flux"), ("scout_help", "scout")] {
        let legacy = if domain == "flux" {
            crate::mcp::help::legacy_flux_help()
        } else {
            crate::mcp::help::legacy_scout_help()
        };
        assert_result(name, legacy);
        let topic = if domain == "flux" {
            "docker:info"
        } else {
            "nodes"
        };
        for format in [None, Some("json")] {
            assert_result(
                name,
                crate::mcp::help::help_response(domain, Some(topic), format).unwrap(),
            );
        }
    }
    assert_result("scout_nodes", json!({"hosts":[HostConfig::local()]}));
    let partial =
        json!({"count":0,"containers":[],"partial":true,"errors":{"fixture":"unavailable"}});
    assert_result("flux_container_list", partial);
    assert_result(
        "flux_container_search",
        json!({"count":1,"containers":[{"id":"id","name":"fixture","image":"example","state":"running","status":"running","labels":{},"host":"fixture"}],"partial":false,"query":"fixture"}),
    );
    assert_result(
        "flux_container_stats",
        json!({"host":"fixture","container":"id","stats":{"name":"fixture","memory_stats":{"usage":10,"limit":20}}}),
    );
    assert_result(
        "flux_container_stats",
        json!({"count":0,"stats":[],"partial":true,"container_errors":[{"host":"fixture","container_id":"id","error":"unavailable"}]}),
    );
    assert_result(
        "flux_container_inspect",
        json!({"host":"fixture","summary":true,"container":{"id":"id","name":"fixture","image":"example","state":"running","created":null}}),
    );
    assert_result(
        "flux_docker_info",
        json!({"count":1,"info":[{"host":"fixture","info":{"ServerVersion":"29","Containers":2}}],"partial":false}),
    );
    assert_result(
        "flux_docker_pull",
        json!({"host":"fixture","image":"example","pulled":true,"events":1,"progress":[{"status":"complete","id":"id"}],"truncated":false,"truncation":[]}),
    );
    assert_result(
        "flux_host_resources",
        json!({"count":1,"resources":[{"host":"fixture","memory":{"totalKb":100,"availableKb":70,"usedKb":30,"usagePercent":30},"cpu":{"loadAvg":{"load1":0.4,"load5":1.0,"load15":2.0}},"disk":"fixture"}],"partial":false}),
    );
    assert_result(
        "flux_compose_list",
        json!({"host":"fixture","count":1,"projects":[crate::compose::ComposeProject{name:"fixture".into(),config_files:vec!["/tmp/compose.yml".into()],status:"running".into(),service_count:1,discovered_from:crate::compose::DiscoveredFrom::DockerLs}]}),
    );
    for action in ["up", "restart", "recreate", "build", "pull"] {
        assert_result(
            &format!("flux_compose_{action}"),
            json!({"host":"fixture","project":"fixture","action":action,"succeeded":true,"exit_code":0,"stdout":"","stderr":""}),
        );
    }
    assert_result(
        "flux_compose_down",
        json!({"host":"fixture","project":"fixture","action":"down","remove_volumes":false,"succeeded":true,"exit_code":0,"stdout":"","stderr":""}),
    );
    assert_result(
        "scout_peek",
        json!({"host":"fixture","path":"/tmp/fixture","kind":"file","entries":null,"content":"hello","size_bytes":5,"max_content_bytes":20_000,"truncated":false}),
    );
    assert_result(
        "scout_peek",
        json!({"host":"fixture","path":"/tmp","kind":"directory","entries":["fixture"]}),
    );
    assert_result(
        "scout_peek",
        json!({"host":"fixture","path":"/tmp","depth":3,"tree":"fixture","truncated":false}),
    );
    assert_result(
        "scout_logs_dmesg",
        json!({"host":"fixture","subaction":"dmesg","error":"permission_required","message":"not available","help":"use approved policy"}),
    );
    assert_result(
        "scout_logs_journal",
        json!({"host":"fixture","subaction":"journal","lines":2,"unit":null,"priority":null,"since":null,"until":null,"grep":null,"output":"line"}),
    );
    assert_result(
        "scout_zfs_pools",
        json!({"host":"fixture","subaction":"pools","header":"NAME","rows":["pool"],"truncated":false}),
    );
    assert_result(
        "scout_emit",
        json!({"command":"fixture","total":1,"succeeded":0,"failed":1,"status":"failed","results":[{"host":"fixture","ok":false,"error":"not available"}]}),
    );
}

#[test]
fn oversized_results_are_schema_valid_and_bounded() {
    let schema = Value::Object(schema("flux_container_logs"));
    let value = json!({"host":"fixture","container":"id","count":1,"lines":["x".repeat(crate::token_limit::MAX_RESPONSE_BYTES)]});
    let result = typed_tool_result("preview".into(), value).unwrap();
    assert!(serde_json::to_vec(&result).unwrap().len() <= crate::token_limit::MAX_RESPONSE_BYTES);
    let structured = result.structured_content.unwrap();
    assert_eq!(structured["truncated"], true);
    assert!(matches_schema(&schema, &structured));
    assert!(
        structured["notice"]
            .as_str()
            .unwrap()
            .contains("do not repeat a write")
    );
}

#[test]
fn remaining_operation_fixtures_cover_distinct_rows_and_mutation_receipts() {
    let fixtures = [
        (
            "flux_docker_df",
            json!({"count":1,"df":[{"host":"fixture","df":{"LayersSize":20,"Images":[{"Id":"image","Size":20}]}}],"partial":false}),
        ),
        (
            "flux_docker_images",
            json!({"count":1,"images":[{"host":"fixture","id":"id","tags":["example"],"digests":[],"created":0,"size":1,"containers":0,"labels":{}}],"partial":false}),
        ),
        (
            "flux_docker_networks",
            json!({"count":1,"networks":[{"host":"fixture","Id":"id","Name":"fixture","Driver":"bridge","Internal":false}],"partial":false}),
        ),
        (
            "flux_docker_volumes",
            json!({"count":1,"volumes":[{"host":"fixture","Name":"fixture","Driver":"local","Mountpoint":"/tmp","Labels":{},"Options":{}}],"partial":false}),
        ),
        (
            "flux_docker_build",
            json!({"host":"fixture","tag":"example","context":"/tmp","succeeded":true,"exit_code":0,"stdout":"","stderr":""}),
        ),
        (
            "flux_docker_rmi",
            json!({"host":"fixture","image":"example","removed":[{"Deleted":"id"}]}),
        ),
        (
            "flux_docker_prune",
            json!({"host":"fixture","target":"images","pruned":{"images":{"ImagesDeleted":[{"Deleted":"id"}],"SpaceReclaimed":1}}}),
        ),
        (
            "flux_container_logs",
            json!({"host":"fixture","container":"id","count":1,"lines":["line"]}),
        ),
        (
            "flux_container_top",
            json!({"host":"fixture","container":"id","titles":["PID"],"processes":[["1"]]}),
        ),
        (
            "flux_container_pull",
            json!({"host":"fixture","image":"example","pulled":true,"events":0}),
        ),
        (
            "flux_container_recreate",
            json!({"host":"fixture","original_container":"old","new_container":"new","name":"fixture","image":"example","pulled":true,"status":"recreated"}),
        ),
        (
            "flux_container_exec",
            json!({"host":"fixture","container":"id","command":["fixture"],"stdout":"","stderr":"","exit_code":0,"ok":true,"truncated":false,"truncation":[]}),
        ),
        (
            "flux_host_status",
            json!({"count":1,"status":[{"name":"fixture","connected":true,"containerCount":1,"runningCount":1,"failedServiceCount":0,"dockerVersion":null}],"partial":false}),
        ),
        (
            "flux_host_info",
            json!({"count":1,"info":[{"host":"fixture","info":"fixture"}],"partial":false}),
        ),
        (
            "flux_host_uptime",
            json!({"count":1,"uptime":[{"host":"fixture","uptime":"fixture"}],"partial":false}),
        ),
        (
            "flux_host_services",
            json!({"host":"fixture","services":"fixture"}),
        ),
        (
            "flux_host_network",
            json!({"count":1,"network":[{"host":"fixture","network":"fixture","network_source":"ip_addr"}],"partial":false}),
        ),
        (
            "flux_host_mounts",
            json!({"host":"fixture","mounts":"fixture"}),
        ),
        (
            "flux_host_ports",
            json!({"host":"fixture","ports":[{"container":"fixture","image":"example","state":"running","hostPort":80,"containerPort":80,"protocol":"tcp","hostIp":null}],"total":1,"offset":0,"hasMore":false}),
        ),
        (
            "flux_host_doctor",
            json!({"host":"fixture","checks":[{"check":"fixture","status":"pass","detail":"ok"}],"summary":"ok"}),
        ),
        (
            "flux_compose_status",
            json!({"host":"fixture","project":"fixture","output":"fixture","exit_code":0}),
        ),
        (
            "flux_compose_logs",
            json!({"host":"fixture","project":"fixture","logs":"fixture","exit_code":0}),
        ),
        (
            "flux_compose_refresh",
            json!({"host":"fixture","refreshed":true}),
        ),
        (
            "scout_find",
            json!({"host":"fixture","path":"/tmp","pattern":"fixture","count":1,"files":["/tmp/fixture"],"truncated":false}),
        ),
        (
            "scout_ps",
            json!({"host":"fixture","sort":"cpu","header":"PID","rows":["1"],"truncated":false,"transport_truncated":false}),
        ),
        (
            "scout_df",
            json!({"host":"fixture","path":null,"disk_usage":"fixture"}),
        ),
        (
            "scout_delta",
            json!({"identical":true,"source":"fixture","target":"inline","diff":""}),
        ),
        (
            "scout_exec",
            json!({"host":"fixture","command":"fixture","args":[],"path":null,"exit_code":0,"stdout":"","stderr":""}),
        ),
        (
            "scout_beam",
            json!({"source":"fixture","destination":"fixture","status":"transferred","bytes":1}),
        ),
    ];
    for (name, value) in fixtures {
        assert_result(name, value);
    }
    for action in ["start", "stop", "restart", "pause", "resume"] {
        assert_result(
            &format!("flux_container_{action}"),
            json!({"host":"fixture","container":"id","action":action,"ok":true}),
        );
    }
    for action in ["datasets", "snapshots"] {
        assert_result(
            &format!("scout_zfs_{action}"),
            json!({"host":"fixture","subaction":action,"header":"NAME","rows":["fixture"],"truncated":false}),
        );
    }
    for action in ["syslog", "dmesg", "auth"] {
        assert_result(
            &format!("scout_logs_{action}"),
            json!({"host":"fixture","subaction":action,"lines":1,"grep":null,"output":"fixture"}),
        );
    }
}

#[test]
fn execution_errors_match_every_named_schema() {
    let error = crate::mcp::response::tool_error_result("fixture", "unavailable")
        .structured_content
        .unwrap();
    for operation in super::super::atomic::catalog() {
        assert!(matches_schema(
            &Value::Object(schema(&operation.name)),
            &error
        ));
    }
}
