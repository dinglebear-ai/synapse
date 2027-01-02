use super::*;

pub(super) fn schema(name: &str) -> Value {
    match name {
        "scout_nodes" => record(
            &[(
                "hosts",
                array(record(
                    &[
                        ("name", string()),
                        ("host", string()),
                        ("port", nullable(integer())),
                        ("protocol", json!({"enum":["local","ssh","http","https"]})),
                        ("sshUser", nullable(string())),
                        ("sshKeyPath", nullable(string())),
                        ("sshPort", nullable(integer())),
                        ("sshConfigPath", nullable(string())),
                        ("dockerSocketPath", nullable(string())),
                        ("tags", strings()),
                        ("composeSearchPaths", strings()),
                        ("scoutReadRoots", strings()),
                        ("execAllowlist", strings()),
                    ],
                    &[],
                )),
            )],
            &[],
        ),
        "scout_peek" => either(vec![
            record(
                &[
                    ("host", string()),
                    ("path", string()),
                    ("kind", json!({"enum":["file","directory"]})),
                ],
                &[
                    ("entries", nullable(strings())),
                    ("content", nullable(string())),
                    ("size_bytes", nullable(integer())),
                    ("max_content_bytes", integer()),
                    ("truncated", nullable(boolean())),
                ],
            ),
            record(
                &[
                    ("host", string()),
                    ("path", string()),
                    ("depth", integer()),
                    ("tree", string()),
                    ("truncated", boolean()),
                ],
                &[],
            ),
        ]),
        "scout_find" => record(
            &[
                ("host", string()),
                ("path", string()),
                ("pattern", string()),
                ("count", integer()),
                ("files", strings()),
                ("truncated", boolean()),
            ],
            &[],
        ),
        "scout_ps" => record(
            &[
                ("host", string()),
                ("sort", string()),
                ("header", string()),
                ("rows", strings()),
                ("truncated", boolean()),
                ("transport_truncated", boolean()),
            ],
            &[],
        ),
        "scout_df" => record(
            &[
                ("host", string()),
                ("path", nullable(string())),
                ("disk_usage", string()),
            ],
            &[],
        ),
        "scout_delta" => record(
            &[
                ("identical", boolean()),
                ("source", string()),
                ("target", string()),
                ("diff", string()),
            ],
            &[],
        ),
        "scout_exec" => scout_exec(),
        "scout_emit" => record(
            &[
                ("command", string()),
                ("total", integer()),
                ("succeeded", integer()),
                ("failed", integer()),
                ("status", string()),
                (
                    "results",
                    array(either(vec![
                        record(
                            &[
                                ("host", string()),
                                ("ok", constant(true)),
                                ("result", scout_exec()),
                            ],
                            &[],
                        ),
                        record(
                            &[
                                ("host", string()),
                                ("ok", constant(false)),
                                ("error", string()),
                            ],
                            &[],
                        ),
                    ])),
                ),
            ],
            &[],
        ),
        "scout_beam" => record(
            &[
                ("source", string()),
                ("destination", string()),
                ("status", constant("transferred")),
                ("bytes", integer()),
            ],
            &[],
        ),
        "scout_zfs_pools" | "scout_zfs_datasets" | "scout_zfs_snapshots" => record(
            &[
                ("host", string()),
                (
                    "subaction",
                    constant(name.strip_prefix("scout_zfs_").expect("action")),
                ),
                ("header", string()),
                ("rows", strings()),
                ("truncated", boolean()),
            ],
            &[],
        ),
        "scout_logs_syslog" | "scout_logs_journal" | "scout_logs_dmesg" | "scout_logs_auth" => {
            scout_log(name.strip_prefix("scout_logs_").expect("action"))
        }
        _ => panic!("missing output contract for {name}"),
    }
}
