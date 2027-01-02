use super::*;

pub(super) fn schema(name: &str) -> Value {
    match name {
        "flux_host_status" => fanout(
            "status",
            record(
                &[
                    ("name", string()),
                    ("connected", boolean()),
                    ("containerCount", integer()),
                    ("runningCount", integer()),
                    ("failedServiceCount", integer()),
                    ("dockerVersion", nullable(string())),
                ],
                &[],
            ),
            &[],
        ),
        "flux_host_info" => fanout("info", host_text("info"), &[]),
        "flux_host_uptime" => fanout("uptime", host_text("uptime"), &[]),
        "flux_host_resources" => fanout(
            "resources",
            record(
                &[
                    ("host", string()),
                    (
                        "memory",
                        record(
                            &[
                                ("totalKb", integer()),
                                ("availableKb", integer()),
                                ("usedKb", integer()),
                                ("usagePercent", integer()),
                            ],
                            &[],
                        ),
                    ),
                    (
                        "cpu",
                        record(
                            &[(
                                "loadAvg",
                                record(
                                    &[
                                        ("load1", number()),
                                        ("load5", number()),
                                        ("load15", number()),
                                    ],
                                    &[],
                                ),
                            )],
                            &[],
                        ),
                    ),
                    ("disk", string()),
                ],
                &[],
            ),
            &[],
        ),
        "flux_host_services" => host_text("services"),
        "flux_host_network" => fanout(
            "network",
            record(
                &[
                    ("host", string()),
                    ("network", string()),
                    ("network_source", string()),
                ],
                &[],
            ),
            &[],
        ),
        "flux_host_mounts" => host_text("mounts"),
        "flux_host_ports" => record(
            &[
                ("host", string()),
                (
                    "ports",
                    array(record(
                        &[
                            ("container", string()),
                            ("image", string()),
                            ("state", string()),
                            ("hostPort", nullable(integer())),
                            ("containerPort", nullable(integer())),
                            ("protocol", nullable(string())),
                            ("hostIp", nullable(string())),
                        ],
                        &[],
                    )),
                ),
                ("total", integer()),
                ("offset", integer()),
                ("hasMore", boolean()),
            ],
            &[],
        ),
        "flux_host_doctor" => record(
            &[
                ("host", string()),
                (
                    "checks",
                    array(record(
                        &[
                            ("check", string()),
                            ("status", string()),
                            ("detail", string()),
                        ],
                        &[],
                    )),
                ),
                ("summary", string()),
            ],
            &[],
        ),
        "flux_compose_list" => record(
            &[
                ("host", string()),
                ("count", integer()),
                (
                    "projects",
                    array(nullable(record(
                        &[
                            ("name", string()),
                            ("config_files", strings()),
                            ("status", string()),
                            ("service_count", integer()),
                            ("discovered_from", json!({"enum":["docker-ls","scan"]})),
                        ],
                        &[],
                    ))),
                ),
            ],
            &[],
        ),
        "flux_compose_status" => record(
            &[
                ("host", string()),
                ("project", string()),
                ("output", string()),
                ("exit_code", nullable(integer())),
            ],
            &[],
        ),
        "flux_compose_logs" => record(
            &[
                ("host", string()),
                ("project", string()),
                ("logs", string()),
                ("exit_code", nullable(integer())),
            ],
            &[],
        ),
        "flux_compose_up"
        | "flux_compose_down"
        | "flux_compose_restart"
        | "flux_compose_recreate"
        | "flux_compose_build"
        | "flux_compose_pull" => compose_command(
            name.strip_prefix("flux_compose_").expect("action"),
            name == "flux_compose_down",
        ),
        "flux_compose_refresh" => record(&[("host", string()), ("refreshed", boolean())], &[]),
        _ => panic!("missing output contract for {name}"),
    }
}
