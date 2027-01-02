use super::*;

pub(super) fn schema(name: &str) -> Value {
    match name {
        "flux_container_list" => fanout(
            "containers",
            container_summary(),
            &[("returned", integer())],
        ),
        "flux_container_search" => fanout(
            "containers",
            container_summary(),
            &[("query", string()), ("returned", integer())],
        ),
        "flux_container_inspect" => record(
            &[
                ("host", string()),
                ("summary", boolean()),
                (
                    "container",
                    either(vec![
                        record(
                            &[
                                ("id", nullable(string())),
                                ("name", nullable(string())),
                                ("image", nullable(string())),
                                ("state", nullable(string())),
                                ("created", nullable(string())),
                            ],
                            &[],
                        ),
                        nullable(vendor(
                            "ContainerInspectResponse",
                            &[],
                            &[
                                ("Id", string()),
                                ("Name", string()),
                                ("Created", string()),
                                (
                                    "Config",
                                    vendor(
                                        "ContainerConfig",
                                        &[],
                                        &[("Image", string()), ("Labels", string_map())],
                                    ),
                                ),
                                (
                                    "State",
                                    vendor(
                                        "ContainerState",
                                        &[],
                                        &[("Status", string()), ("Running", boolean())],
                                    ),
                                ),
                            ],
                        )),
                    ]),
                ),
            ],
            &[],
        ),
        "flux_container_logs" => record(
            &[
                ("host", string()),
                ("container", string()),
                ("count", integer()),
                ("lines", strings()),
            ],
            &[],
        ),
        "flux_container_stats" => either(vec![
            container_stats(),
            fanout(
                "stats",
                container_stats(),
                &[
                    ("max_containers_per_host", integer()),
                    (
                        "truncated_hosts",
                        array(record(
                            &[
                                ("host", string()),
                                ("total_containers", integer()),
                                ("requested", integer()),
                                ("successful", integer()),
                            ],
                            &[],
                        )),
                    ),
                    (
                        "container_errors",
                        array(record(
                            &[
                                ("host", string()),
                                ("container_id", string()),
                                ("error", string()),
                            ],
                            &[],
                        )),
                    ),
                ],
            ),
        ]),
        "flux_container_top" => record(
            &[
                ("host", string()),
                ("container", string()),
                ("titles", strings()),
                ("processes", array(strings())),
            ],
            &[],
        ),
        "flux_container_start"
        | "flux_container_stop"
        | "flux_container_restart"
        | "flux_container_pause"
        | "flux_container_resume" => record(
            &[
                ("host", string()),
                ("container", string()),
                (
                    "action",
                    constant(name.strip_prefix("flux_container_").expect("action")),
                ),
                ("ok", boolean()),
            ],
            &[],
        ),
        "flux_container_pull" => record(
            &[
                ("host", string()),
                ("image", string()),
                ("pulled", boolean()),
                ("events", integer()),
            ],
            &[],
        ),
        "flux_container_recreate" => record(
            &[
                ("host", string()),
                ("original_container", string()),
                ("new_container", string()),
                ("name", string()),
                ("image", string()),
                ("pulled", boolean()),
                ("status", constant("recreated")),
            ],
            &[],
        ),
        "flux_container_exec" => record(
            &[
                ("host", string()),
                ("container", string()),
                ("command", strings()),
                ("stdout", string()),
                ("stderr", string()),
                ("exit_code", nullable(integer())),
                ("ok", boolean()),
                ("truncated", boolean()),
                ("truncation", array(truncation())),
            ],
            &[],
        ),
        _ => panic!("missing output contract for {name}"),
    }
}
