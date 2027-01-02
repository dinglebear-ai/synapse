//! Output contracts for the named MCP operations. Preserve the service value
//! verbatim inside a typed result envelope; legacy router calls remain text-only.
//! The Docker API owns some nested model fields and can add new ones.
use serde_json::{Map, Value, json};

fn string() -> Value {
    json!({"type":"string"})
}
fn integer() -> Value {
    json!({"type":"integer"})
}
fn number() -> Value {
    json!({"type":"number"})
}
fn boolean() -> Value {
    json!({"type":"boolean"})
}
fn nullable(v: Value) -> Value {
    json!({"anyOf":[v,{"type":"null"}]})
}
fn array(v: Value) -> Value {
    json!({"type":"array","items":v})
}
fn strings() -> Value {
    array(string())
}
fn constant(v: impl serde::Serialize) -> Value {
    json!({"const":v})
}
fn either(v: Vec<Value>) -> Value {
    json!({"anyOf":v})
}
fn string_map() -> Value {
    json!({"type":"object","additionalProperties":string()})
}
fn truncation() -> Value {
    obj(
        &[("field", string())],
        &[
            ("original_bytes", integer()),
            ("retained_bytes", integer()),
            ("original_items", integer()),
            ("retained_items", integer()),
        ],
    )
}
fn obj(required: &[(&str, Value)], optional: &[(&str, Value)]) -> Value {
    let props = required
        .iter()
        .chain(optional.iter())
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect::<Map<_, _>>();
    json!({"type":"object","properties":props,"required":required.iter().map(|(k,_)|*k).collect::<Vec<_>>(),"additionalProperties":false})
}
fn record(required: &[(&str, Value)], optional: &[(&str, Value)]) -> Value {
    let mut result = obj(required, optional);
    let props = result["properties"].as_object_mut().expect("properties");
    props.entry("truncated").or_insert_with(boolean);
    props
        .entry("truncation")
        .or_insert_with(|| array(truncation()));
    result
}
// Optional typed fields from the pinned Bollard model, with daemon-defined
// extension fields retained rather than discarded. These are never generic root
// result schemas: they are nested upstream model objects only.
fn vendor(model: &str, required: &[(&str, Value)], optional: &[(&str, Value)]) -> Value {
    let mut result = obj(required, optional);
    result["description"] = json!(format!(
        "Docker API {model}; additional upstream fields may be present."
    ));
    result["additionalProperties"] = json!(true);
    result
}
fn fanout(key: &str, item: Value, optional: &[(&str, Value)]) -> Value {
    let mut opt = vec![("errors", string_map())];
    opt.extend_from_slice(optional);
    record(
        &[
            ("count", integer()),
            (key, array(item)),
            ("partial", boolean()),
        ],
        &opt,
    )
}
fn host_text(key: &str) -> Value {
    record(&[("host", string()), (key, string())], &[])
}
fn docker_info() -> Value {
    vendor(
        "SystemInfo",
        &[],
        &[
            ("ID", string()),
            ("Name", string()),
            ("ServerVersion", string()),
            ("Containers", integer()),
            ("ContainersRunning", integer()),
            ("ContainersStopped", integer()),
            ("Images", integer()),
            ("NCPU", integer()),
            ("MemTotal", integer()),
            ("OperatingSystem", string()),
            ("Architecture", string()),
        ],
    )
}
fn docker_image() -> Value {
    record(
        &[
            ("id", string()),
            ("tags", strings()),
            ("digests", strings()),
            ("size", integer()),
            ("created", integer()),
            ("containers", integer()),
            ("labels", string_map()),
            ("host", string()),
        ],
        &[],
    )
}
fn container_summary() -> Value {
    record(
        &[
            ("id", string()),
            ("name", string()),
            ("image", string()),
            ("state", string()),
            ("status", string()),
            ("labels", string_map()),
            ("host", string()),
        ],
        &[],
    )
}
fn container_stats() -> Value {
    record(
        &[
            ("host", string()),
            ("container", string()),
            (
                "stats",
                nullable(vendor(
                    "ContainerStatsResponse",
                    &[],
                    &[
                        ("id", string()),
                        ("name", string()),
                        ("read", string()),
                        ("preread", string()),
                        ("num_procs", integer()),
                        (
                            "cpu_stats",
                            vendor(
                                "CPUStats",
                                &[],
                                &[("system_cpu_usage", integer()), ("online_cpus", integer())],
                            ),
                        ),
                        (
                            "memory_stats",
                            vendor(
                                "MemoryStats",
                                &[],
                                &[("usage", integer()), ("limit", integer())],
                            ),
                        ),
                    ],
                )),
            ),
        ],
        &[],
    )
}
fn command_result(fields: &[(&str, Value)]) -> Value {
    let mut req = fields.to_vec();
    req.extend([
        ("succeeded", boolean()),
        ("exit_code", nullable(integer())),
        ("stdout", string()),
        ("stderr", string()),
    ]);
    record(&req, &[])
}
fn compose_command(action: &str, down: bool) -> Value {
    let mut req = vec![
        ("host", string()),
        ("project", string()),
        ("action", constant(action)),
    ];
    if down {
        req.push(("remove_volumes", boolean()));
    }
    command_result(&req)
}
fn scout_exec() -> Value {
    record(
        &[
            ("host", string()),
            ("command", string()),
            ("args", strings()),
            ("path", nullable(string())),
            ("exit_code", nullable(integer())),
            ("stdout", string()),
            ("stderr", string()),
        ],
        &[],
    )
}
fn scout_log(action: &str) -> Value {
    let mut req = vec![
        ("host", string()),
        ("subaction", constant(action)),
        ("lines", integer()),
        ("grep", nullable(string())),
        ("output", string()),
    ];
    if action == "journal" {
        req.extend([
            ("unit", nullable(string())),
            ("priority", nullable(string())),
            ("since", nullable(string())),
            ("until", nullable(string())),
        ]);
    }
    let result = record(&req, &[]);
    if action == "dmesg" {
        either(vec![
            result,
            record(
                &[
                    ("host", string()),
                    ("subaction", constant("dmesg")),
                    ("error", constant("permission_required")),
                    ("message", string()),
                    ("help", string()),
                ],
                &[],
            ),
        ])
    } else {
        result
    }
}
fn help(domain: &str) -> Value {
    let legacy = if domain == "flux" {
        record(
            &[
                ("tool", constant(domain)),
                (
                    "actions",
                    obj(
                        &[
                            ("docker", strings()),
                            ("container", strings()),
                            ("host", strings()),
                            ("compose", strings()),
                            ("help", strings()),
                        ],
                        &[],
                    ),
                ),
                ("destructive", strings()),
                ("topics", strings()),
                ("hint", string()),
            ],
            &[],
        )
    } else {
        record(
            &[
                ("tool", constant(domain)),
                ("actions", strings()),
                ("destructive", strings()),
                ("zfs_subactions", strings()),
                ("logs_subactions", strings()),
                ("topics", strings()),
                ("hint", string()),
            ],
            &[],
        )
    };
    either(vec![
        legacy,
        string(),
        record(&[("topic", string()), ("text", string())], &[]),
    ])
}
#[path = "output_container.rs"]
mod container;
#[path = "output_docker.rs"]
mod docker;
#[path = "output_host_compose.rs"]
mod host_compose;
#[path = "output_scout.rs"]
mod scout;

fn result_schema(name: &str) -> Value {
    match name {
        "flux_help" => help("flux"),
        "scout_help" => help("scout"),
        name if name.starts_with("flux_docker_") => docker::schema(name),
        name if name.starts_with("flux_container_") => container::schema(name),
        name if name.starts_with("flux_host_") || name.starts_with("flux_compose_") => {
            host_compose::schema(name)
        }
        name if name.starts_with("scout_") => scout::schema(name),
        _ => panic!("missing output contract for {name}"),
    }
}

/// The outer envelope is always a JSON object, even for Markdown help.
/// Oversized results retain a precise truncation notice instead of invalid JSON.
pub(super) fn schema(name: &str) -> Map<String, Value> {
    let full = obj(
        &[
            ("result", result_schema(name)),
            ("truncated", constant(false)),
        ],
        &[],
    );
    let abbreviated = obj(&[("truncated", constant(true)), ("notice", string())], &[]);
    let error = obj(
        &[(
            "error",
            obj(
                &[
                    ("kind", constant("execution_error")),
                    ("action", string()),
                    ("message", string()),
                    ("retryable", boolean()),
                ],
                &[],
            ),
        )],
        &[],
    );
    json!({"type":"object","oneOf":[full,abbreviated,error]})
        .as_object()
        .expect("schema")
        .clone()
}

#[cfg(test)]
#[path = "output_tests.rs"]
mod tests;
