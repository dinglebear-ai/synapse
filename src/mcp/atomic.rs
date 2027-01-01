//! Project the same operation registry used by authorization into flat MCP calls.
use super::{help::topic_markdown, schemas::tool_definitions};
use crate::actions::{OperationSpec, OperationTool, WRITE_SCOPE, operations_for_tool};
use serde_json::{Map, Value, json};
use std::sync::OnceLock;

pub(super) struct Operation {
    pub name: String,
    pub domain: &'static str,
    pub spec: &'static OperationSpec,
    pub description: String,
    pub schema: Map<String, Value>,
}

fn optional_fields(name: &str) -> &'static [&'static str] {
    match name {
        "help" => &["topic", "format"],
        "flux.docker.images" => &["dangling_only"],
        "flux.docker.build" => &["dockerfile", "no_cache"],
        "flux.container.list" => &["state", "name_filter", "image_filter", "label_filter"],
        "flux.container.inspect" => &["summary"],
        "flux.container.logs" => &["lines", "since", "until", "grep", "stream"],
        "flux.container.stats" => &["container_id"],
        "flux.container.recreate" => &["pull"],
        "flux.container.exec" => &["exec_user", "exec_workdir", "exec_timeout_ms"],
        "flux.host.services" => &["state", "service"],
        "flux.host.ports" => &["protocol", "limit", "offset"],
        "flux.host.doctor" => &["checks"],
        "flux.compose.down" => &["remove_volumes", "force"],
        "flux.compose.logs" => &["service", "lines", "since"],
        "flux.compose.status" | "flux.compose.build" | "flux.compose.pull" => &["service"],
        "scout.peek" => &["tree", "depth"],
        "scout.find" => &["depth", "limit"],
        "scout.ps" => &["sort", "grep", "user", "limit"],
        "scout.df" => &["path"],
        "scout.exec" => &["path", "args", "timeout_secs"],
        "scout.emit" => &["args", "timeout_secs"],
        "scout.zfs.pools" => &["pool"],
        "scout.zfs.datasets" => &["pool", "dataset_type", "recursive"],
        "scout.zfs.snapshots" => &["pool", "dataset", "limit"],
        "scout.logs.journal" => &["lines", "unit", "priority", "since", "until", "grep"],
        "scout.logs.auth" | "scout.logs.syslog" | "scout.logs.dmesg" => &["lines", "grep"],
        _ => &[],
    }
}

pub(super) fn catalog() -> &'static [Operation] {
    static OPS: OnceLock<Vec<Operation>> = OnceLock::new();
    OPS.get_or_init(build_catalog)
}

fn build_catalog() -> Vec<Operation> {
    let mut result = Vec::new();
    for (domain, kind) in [
        ("flux", OperationTool::Flux),
        ("scout", OperationTool::Scout),
    ] {
        let source = &tool_definitions()
            .iter()
            .find(|v| v["name"] == domain)
            .expect("domain schema")["inputSchema"]["properties"];
        for spec in operations_for_tool(kind) {
            let topic = spec.subaction.map_or_else(
                || spec.action.to_owned(),
                |s| format!("{}:{s}", spec.action),
            );
            let name = format!("{domain}_{}", topic.replace(':', "_"));
            let description = if spec.action == "help" {
                format!("List {domain} operations or describe a topic.")
            } else {
                topic_markdown(&topic)
                    .and_then(|t| t.lines().next())
                    .unwrap_or(spec.name)
                    .to_owned()
            };
            let mut properties = Map::new();
            for &field in spec
                .required_params
                .iter()
                .chain(optional_fields(spec.name))
                .chain(spec.required_any.iter().flat_map(|f| f.iter()))
            {
                properties.insert(field.into(), source[field].clone());
            }
            if spec.action != "help" {
                properties.insert("response_format".into(), source["response_format"].clone());
                if domain == "flux" {
                    properties.insert("host".into(), source["host"].clone());
                }
            }
            // These fields are shared by the old domain router. The named
            // tools must describe only this operation's accepted shape.
            if let Some(host) = properties.get_mut("host") {
                host["description"] = if spec.required_params.contains(&"host") {
                    json!("Exact configured host name (required). Discover names with scout_nodes.")
                } else {
                    json!("Exact configured host name; omit to inspect all configured hosts.")
                };
            }
            if let Some(container) = properties.get_mut("container_id") {
                container["description"] = if spec.required_params.contains(&"container_id") {
                    json!("Container ID or name (required).")
                } else {
                    json!("Container ID or name; omit to return all container stats.")
                };
            }
            match spec.name {
                "flux.container.list" => {
                    properties["state"]["enum"] = json!(crate::actions::CONTAINER_STATES)
                }
                "flux.docker.rmi" | "flux.docker.prune" => {
                    properties["force"]["const"] = json!(true)
                }
                "flux.container.exec" => properties["command"]["minItems"] = json!(1),
                "scout.peek" => {
                    properties["depth"]["maximum"] = json!(10);
                    properties["depth"]["description"] =
                        json!("Directory tree depth, 1–10 (default 3).");
                    properties["path"]["description"] = json!(
                        "Absolute file or directory path under the host's configured read roots."
                    );
                }
                "scout.find" => {
                    properties["depth"]["maximum"] = json!(20);
                    properties["depth"]["description"] =
                        json!("Maximum search depth, 1–20 (default 10).");
                    properties["path"]["description"] = json!(
                        "Absolute starting directory under the host's configured read roots."
                    );
                }
                "scout.df" => {
                    properties["path"]["description"] =
                        json!("Optional mount point; omit to show filesystem usage.");
                }
                "scout.exec" => {
                    properties["path"]["description"] = json!(
                        "Optional absolute working directory under configured read roots; local hosts only."
                    );
                    properties["timeout_secs"]["maximum"] =
                        json!(crate::scout_service::exec::MAX_TIMEOUT_SECS);
                    properties["timeout_secs"]["description"] =
                        json!("Per-host timeout in seconds, 1–300 (default 30).");
                }
                "scout.emit" => {
                    properties["targets"]["minItems"] = json!(1);
                    properties["targets"]["items"]["additionalProperties"] = json!(false);
                    properties["targets"]["items"]["properties"]["host"]["description"] =
                        json!("Exact configured host name (required).");
                    properties["targets"]["items"]["properties"]["path"]["description"] = json!(
                        "Optional absolute working directory under configured read roots; local hosts only."
                    );
                    properties["targets"]["description"] = json!(
                        "One or more configured host targets, each with an optional local working directory."
                    );
                    properties["timeout_secs"]["maximum"] =
                        json!(crate::scout_service::exec::MAX_TIMEOUT_SECS);
                    properties["timeout_secs"]["description"] =
                        json!("Per-host timeout in seconds, 1–300 (default 30).");
                }
                _ => {}
            }
            let mut schema = json!({"type":"object","properties":properties,"additionalProperties":false,"required":spec.required_params});
            if !spec.required_any.is_empty() {
                schema["oneOf"] = json!(
                    spec.required_any
                        .iter()
                        .map(|group| json!({"required":group}))
                        .collect::<Vec<_>>()
                );
                if spec.name == "scout.delta" {
                    schema["oneOf"][0]["not"] = json!({"anyOf":[{"required":["target_host"]},{"required":["target_path"]}]});
                }
            }
            result.push(Operation {
                name,
                domain,
                spec,
                description,
                schema: std::mem::take(schema.as_object_mut().expect("object schema")),
            });
        }
    }
    result
}

impl Operation {
    pub fn read_only(&self) -> bool {
        self.spec.required_scope != Some(WRITE_SCOPE) && !self.spec.destructive
    }
}

// The old names remain callable by existing clients, but are not advertised.
// New names bind their own route. Reject selectors even if they happen to agree.
pub(super) fn bind(name: &str, args: &mut Value) -> Result<&'static str, &'static str> {
    match name {
        "flux" => return Ok("flux"),
        "scout" => return Ok("scout"),
        _ => {}
    }
    let op = catalog()
        .iter()
        .find(|op| op.name == name)
        .ok_or("unknown tool")?;
    let obj = args.as_object_mut().ok_or("expected object")?;
    if obj
        .keys()
        .any(|key| op.schema["properties"].get(key).is_none())
    {
        return Err("unexpected parameter for this operation");
    }
    if op
        .spec
        .required_params
        .iter()
        .any(|&k| obj.get(k).is_none_or(Value::is_null))
    {
        return Err("missing required operation parameter");
    }
    if op.spec.name == "scout.delta" {
        let inline = obj.contains_key("content");
        if ["target_host", "target_path"]
            .iter()
            .any(|&k| obj.contains_key(k) == inline)
        {
            return Err("provide either content or both target_host and target_path");
        }
    }
    obj.insert("action".into(), json!(op.spec.action));
    if let Some(sub) = op.spec.subaction {
        obj.insert("subaction".into(), json!(sub));
    }
    Ok(op.domain)
}

#[cfg(test)]
#[path = "atomic_tests.rs"]
mod tests;
