//! Tests for the formatters module.
//!
//! Validates:
//! 1. `ResponseFormat::parse` — unknown values are rejected, not silently fallen back.
//! 2. Container list markdown — column order and data shape match synapse-mcp output.
//! 3. Docker df markdown — column order and data shape match synapse-mcp output.
//! 4. Host resources markdown — column order and data shape match synapse-mcp output.
//! 5. JSON passthrough — valid JSON and round-trips through `serde_json::from_str`.
//! 6. Per-domain spot tests for the other formatters.

use serde_json::json;

use crate::formatters::{
    ResponseFormat,
    container::{
        render_container_inspect_markdown, render_container_list_markdown,
        render_container_logs_markdown,
    },
    docker::{
        render_docker_df_markdown, render_docker_images_markdown, render_docker_info_markdown,
        render_docker_networks_markdown, render_docker_volumes_markdown,
    },
    host::{
        render_host_ports_markdown, render_host_resources_markdown, render_host_status_markdown,
    },
    render_action_output,
};

#[test]
fn current_scout_payloads_render_their_data_in_default_markdown() {
    let cases = [
        (
            "ps",
            None,
            json!({"host":"devhost","header":"USER PID %MEM","rows":["root 42 9.5"]}),
            "root 42 9.5",
        ),
        (
            "find",
            None,
            json!({"host":"devhost","path":"/etc","pattern":"*.conf","files":["/etc/app.conf"]}),
            "/etc/app.conf",
        ),
        (
            "delta",
            None,
            json!({"source":"a:/one","target":"b:/two","diff":"-old\n+new"}),
            "a:/one",
        ),
        (
            "zfs",
            Some("pools"),
            json!({"host":"shart","header":"NAME HEALTH","rows":["tank ONLINE"]}),
            "tank ONLINE",
        ),
        (
            "beam",
            None,
            json!({"source":"a:/one","destination":"b:/two","status":"transferred","bytes":12}),
            "b:/two",
        ),
    ];
    for (action, subaction, payload, expected) in cases {
        let rendered = render_action_output("scout", action, subaction, None, &payload).unwrap();
        assert!(
            rendered.contains(expected),
            "{action}/{subaction:?} dropped {expected:?}: {rendered}"
        );
    }
}

#[test]
fn peek_tree_and_emit_render_current_envelopes() {
    let tree = render_action_output(
        "scout",
        "peek",
        None,
        None,
        &json!({"host":"devhost","path":"/srv","depth":2,"tree":"/srv/app"}),
    )
    .unwrap();
    assert!(tree.contains("/srv/app"), "{tree}");
    let emit = render_action_output(
        "scout",
        "emit",
        None,
        None,
        &json!({"command":"uptime","status":"all_ok","results":[{"host":"devhost","ok":true}]}),
    )
    .unwrap();
    assert!(emit.contains("devhost"), "{emit}");
    assert!(emit.contains("all_ok"), "{emit}");
}

#[test]
fn unmatched_action_markdown_preserves_values_not_only_field_names() {
    let rendered = render_action_output(
        "flux",
        "container",
        Some("stats"),
        None,
        &json!({"host":"devhost","container":"api","cpu_percent":12.5}),
    )
    .unwrap();
    assert!(rendered.contains("devhost"), "{rendered}");
    assert!(rendered.contains("12.5"), "{rendered}");
}

// ──────────────────────────────────────────────
// ResponseFormat::parse
// ──────────────────────────────────────────────

#[test]
fn parse_none_defaults_to_markdown() {
    assert_eq!(
        ResponseFormat::parse(None).unwrap(),
        ResponseFormat::Markdown
    );
}

#[test]
fn parse_markdown_variants() {
    assert_eq!(
        ResponseFormat::parse(Some("markdown")).unwrap(),
        ResponseFormat::Markdown
    );
    assert_eq!(
        ResponseFormat::parse(Some("MARKDOWN")).unwrap(),
        ResponseFormat::Markdown
    );
    assert_eq!(
        ResponseFormat::parse(Some("md")).unwrap(),
        ResponseFormat::Markdown
    );
    assert_eq!(
        ResponseFormat::parse(Some("MD")).unwrap(),
        ResponseFormat::Markdown
    );
}

#[test]
fn parse_json_variant() {
    assert_eq!(
        ResponseFormat::parse(Some("json")).unwrap(),
        ResponseFormat::Json
    );
    assert_eq!(
        ResponseFormat::parse(Some("JSON")).unwrap(),
        ResponseFormat::Json
    );
    assert_eq!(
        ResponseFormat::parse(Some("Json")).unwrap(),
        ResponseFormat::Json
    );
}

#[test]
fn parse_unknown_is_error_not_fallback() {
    // This is the critical requirement from the bead Testing section.
    // Unknown values must be REJECTED, not silently fall back to markdown.
    let err = ResponseFormat::parse(Some("xml"));
    assert!(
        err.is_err(),
        "unknown format 'xml' should return Err, not Ok"
    );

    let err2 = ResponseFormat::parse(Some("html"));
    assert!(
        err2.is_err(),
        "unknown format 'html' should return Err, not Ok"
    );

    let err3 = ResponseFormat::parse(Some("yaml"));
    assert!(
        err3.is_err(),
        "unknown format 'yaml' should return Err, not Ok"
    );

    let err4 = ResponseFormat::parse(Some(""));
    assert!(err4.is_err(), "empty string should return Err, not Ok");
}

#[test]
fn parse_error_message_is_descriptive() {
    let err = ResponseFormat::parse(Some("xml")).unwrap_err();
    assert!(
        err.contains("xml"),
        "error should mention the unknown value"
    );
    assert!(
        err.contains("markdown") || err.contains("json"),
        "error should list valid options"
    );
}

// ──────────────────────────────────────────────
// ResponseFormat::render helper
// ──────────────────────────────────────────────

#[test]
fn render_markdown_calls_closure() {
    let fmt = ResponseFormat::Markdown;
    let value = json!({"foo": "bar"});
    let result = fmt.render(&value, |_| "custom markdown".to_owned());
    assert_eq!(result, "custom markdown");
}

#[test]
fn render_json_produces_pretty_json() {
    let fmt = ResponseFormat::Json;
    let value = json!({"foo": "bar"});
    let result = fmt.render(&value, |_| "should not be called".to_owned());
    // Must be valid JSON
    let parsed: serde_json::Value =
        serde_json::from_str(&result).expect("JSON output must be valid JSON");
    assert_eq!(parsed["foo"], "bar");
    // Must be pretty-printed (contains newlines)
    assert!(
        result.contains('\n'),
        "JSON output should be pretty-printed"
    );
}

#[test]
fn json_output_roundtrips() {
    let fmt = ResponseFormat::Json;
    let original = json!({
        "containers": [
            {"name": "nginx", "state": "running"},
            {"name": "myapp", "state": "exited"}
        ],
        "count": 2
    });
    let rendered = fmt.render(&original, |_| String::new());
    let roundtripped: serde_json::Value = serde_json::from_str(&rendered).expect("must round-trip");
    assert_eq!(roundtripped["count"], 2);
    assert_eq!(roundtripped["containers"][0]["name"], "nginx");
}

// ──────────────────────────────────────────────
// Container list — validation gate (B4 spec)
// ──────────────────────────────────────────────

#[test]
fn container_list_basic_structure() {
    // Simulates the shape from docker_json wrapper
    let data = json!({
        "available": true,
        "command": "docker container ls -a --format {{json .}}",
        "stdout": concat!(
            r#"{"ID":"abc123","Names":"/nginx","Image":"nginx:latest","Status":"Up 2 hours","State":"running","Ports":""}"#,
            "\n",
            r#"{"ID":"def456","Names":"/myapp","Image":"myapp:v1","Status":"Exited (0) 1 hour ago","State":"exited","Ports":""}"#
        )
    });

    let output = render_container_list_markdown(&data);

    // §3.1: Title must be plain text "Docker Containers"
    assert!(
        output.starts_with("Docker Containers"),
        "must start with 'Docker Containers'"
    );

    // §3.2: Summary line with count
    assert!(
        output.contains("Showing 2 containers"),
        "must show container count"
    );

    // §3.3: Legend for mixed states
    assert!(
        output.contains("Legend:"),
        "must have legend for mixed states"
    );
    assert!(output.contains("running"), "must mention running in legend");
    assert!(output.contains("stopped"), "must mention stopped in legend");

    // Table header present
    assert!(
        output.contains("Container"),
        "must have Container column header"
    );
    assert!(output.contains("Status"), "must have Status column header");
    assert!(output.contains("Image"), "must have Image column header");

    // Data present
    assert!(output.contains("nginx"), "must contain nginx container");
    assert!(output.contains("myapp"), "must contain myapp container");

    // Running containers have ● symbol
    assert!(output.contains('●'), "running container must have ● symbol");
    // Stopped containers have ○ symbol
    assert!(output.contains('○'), "stopped container must have ○ symbol");
}

#[test]
fn container_list_unavailable_docker() {
    let data = json!({
        "available": false,
        "error": "docker command not found"
    });
    let output = render_container_list_markdown(&data);
    assert!(output.contains("Docker Containers"));
    assert!(output.contains("✗"));
    assert!(output.contains("docker command not found"));
}

#[test]
fn container_list_empty() {
    let data = json!({
        "available": true,
        "stdout": ""
    });
    let output = render_container_list_markdown(&data);
    assert!(output.contains("No containers found"));
}

// ──────────────────────────────────────────────
// Docker df — validation gate (B4 spec)
// ──────────────────────────────────────────────

#[test]
fn docker_df_shows_the_usage_of_each_host() {
    let data = json!({
        "count": 1,
        "partial": true,
        "df": [{"host": "nas", "df": {
            "ImageUsage": {"TotalCount": 5, "ActiveCount": 3, "TotalSize": 1610612736_u64, "Reclaimable": 1048576},
            "ContainerUsage": {"TotalCount": 2, "ActiveCount": 2},
            "BuildCacheUsage": {}
        }}],
        "errors": {"media": "connection refused"}
    });

    let output = render_docker_df_markdown(&data);

    assert!(output.starts_with("Docker Disk Usage"), "{output}");
    assert!(
        output.contains("| nas | Images | 5 | 3 | 1.5 GB | 1.0 MB |"),
        "{output}"
    );
    assert!(
        output.contains("| nas | Containers | 2 | 2 | 0 B | 0 B |"),
        "{output}"
    );
    assert!(output.contains("✗ media: connection refused"), "{output}");
}

#[test]
fn docker_df_says_when_docker_is_too_old_to_report() {
    let data = json!({"count": 1, "partial": false, "df": [{"host": "nas", "df": {}}]});
    let output = render_docker_df_markdown(&data);
    assert!(output.contains("nas: this version of Docker"), "{output}");
    assert!(!output.contains("| nas |"), "no made-up zeros: {output}");
}

// ──────────────────────────────────────────────
// Host resources — validation gate (B4 spec)
// ──────────────────────────────────────────────

#[test]
fn host_resources_shows_what_the_service_measured() {
    let data = json!({
        "count": 1,
        "partial": true,
        "resources": [{
            "host": "edgehost",
            "cpu": {"loadAvg": {"load1": 1.25, "load5": 1.5, "load15": 1.75}},
            "memory": {"totalKb": 16777216, "usedKb": 8388608, "usagePercent": 50},
            "disk": "Filesystem Size Used Avail Use% Mounted on\n/dev/sda1 100G 90G 10G 90% /data"
        }],
        "errors": {"boops": "timed out"}
    });

    let output = render_host_resources_markdown(&data);

    assert!(
        output.starts_with("Host Resources\nAs of (UTC):"),
        "{output}"
    );
    assert!(output.contains("### edgehost"), "{output}");
    assert!(output.contains("**Load:** 1.25, 1.50, 1.75"), "{output}");
    assert!(
        output.contains("**Memory:** 8.0 GB / 16.0 GB (50%)"),
        "{output}"
    );
    assert!(output.contains("**Disks:** ⚠ over 85% full"), "{output}");
    assert!(
        output.contains("/dev/sda1 100G 90G 10G 90% /data"),
        "{output}"
    );
    assert!(output.contains("✗ boops: timed out"), "{output}");
}

#[test]
fn host_resources_warns_only_above_the_thresholds() {
    let render = |memory: u64, disk: u64| {
        render_host_resources_markdown(&json!({"resources": [{
            "host": "test",
            "memory": {"totalKb": 100, "usedKb": memory, "usagePercent": memory},
            "disk": format!("Filesystem Size Used Avail Use% Mounted on\n/dev/sda1 1G 1G 0 {disk}% /")
        }]}))
    };
    assert!(!render(90, 85).contains('⚠'));
    assert!(render(91, 85).contains("(91% ⚠)"));
    assert!(render(90, 86).contains("**Disks:** ⚠"));
}

#[test]
fn host_ports_shows_published_and_unpublished_ports() {
    let data = json!({
        "host": "nas",
        "ports": [
            {"container": "web", "state": "running", "hostIp": "0.0.0.0", "hostPort": 8080, "containerPort": 80, "protocol": "tcp"},
            {"container": "web", "state": "running", "hostIp": "::", "hostPort": 8080, "containerPort": 80, "protocol": "tcp"},
            {"container": "db", "state": "running", "hostIp": null, "hostPort": null, "containerPort": 5432, "protocol": "tcp"}
        ],
        "total": 4, "offset": 0, "hasMore": true
    });
    let output = render_host_ports_markdown(&data);
    assert!(
        output.contains("Port Mappings - nas\nShowing 3 of 4"),
        "{output}"
    );
    assert!(
        output.contains("| web | running | 0.0.0.0:8080 | 80/tcp |"),
        "{output}"
    );
    assert!(
        output.contains("| web | running | [::]:8080 | 80/tcp |"),
        "{output}"
    );
    assert!(
        output.contains("| db | running | not published | 5432/tcp |"),
        "{output}"
    );
}

// ──────────────────────────────────────────────
// Docker info
// ──────────────────────────────────────────────

#[test]
fn docker_info_basic() {
    let data = json!({
        "available": true,
        "stdout": r#"{"ServerVersion":"24.0.5","OSType":"linux","Architecture":"x86_64","KernelVersion":"6.1.0","NCPU":8,"MemTotal":17179869184,"Driver":"overlay2","ContainersRunning":5,"Containers":8,"Images":12}"#
    });
    let output = render_docker_info_markdown(&data);
    assert!(output.starts_with("Docker System Info"));
    assert!(output.contains("24.0.5"));
    assert!(output.contains("linux"));
    assert!(output.contains("overlay2"));
    assert!(output.contains("5 running / 8 total"));
    assert!(output.contains("Images: 12"));
}

#[test]
fn docker_info_flattened_host_result_renders_available_hosts() {
    let data = json!({
        "count": 1,
        "partial": false,
        "info": [{
            "host": "local",
            "info": {
                "ServerVersion": "29.5.0",
                "OSType": "linux",
                "Architecture": "x86_64",
                "KernelVersion": "7.0.0-22-generic",
                "NCPU": 20,
                "MemTotal": 51540701184_u64,
                "Driver": "overlayfs",
                "ContainersRunning": 21,
                "Containers": 21,
                "Images": 22
            }
        }]
    });

    let output = render_docker_info_markdown(&data);

    assert!(output.starts_with("Docker System Info"));
    assert!(output.contains("local"));
    assert!(output.contains("29.5.0"));
    assert!(output.contains("overlayfs"));
    assert!(output.contains("21 running / 21 total"));
    assert!(
        !output.contains("Docker unavailable"),
        "available host info must not render as unavailable"
    );
}

// ──────────────────────────────────────────────
// Docker images
// ──────────────────────────────────────────────

#[test]
fn docker_images_basic() {
    let data = json!({
        "count": 2,
        "partial": false,
        "images": [
            {"host": "nas", "id": "sha256:abc123def4567890", "tags": ["nginx:latest"], "size": 1048576},
            {"host": "nas", "id": "sha256:fedcba6543210000", "tags": [], "size": 0}
        ]
    });
    let output = render_docker_images_markdown(&data);
    assert!(
        output.starts_with("Docker Images\nShowing 2 images"),
        "{output}"
    );
    assert!(
        output.contains("| nas | abc123def456 | nginx:latest | 1.0 MB |"),
        "{output}"
    );
    assert!(
        output.contains("| nas | fedcba654321 | <none> | 0 B |"),
        "{output}"
    );
}

#[test]
fn docker_lists_name_the_hosts_that_did_not_answer() {
    for (render, key) in [
        (
            render_docker_images_markdown as fn(&serde_json::Value) -> String,
            "images",
        ),
        (render_docker_networks_markdown, "networks"),
        (render_docker_volumes_markdown, "volumes"),
    ] {
        let failed = render(&json!({"count": 0, key: [], "errors": {"nas": "timed out"}}));
        assert!(failed.contains("✗ nas: timed out"), "{failed}");
        assert!(!failed.contains("found"), "{failed}");

        let empty = render(&json!({"count": 0, key: []}));
        assert!(empty.contains(&format!("No {key} found.")), "{empty}");
    }
}

// ──────────────────────────────────────────────
// Docker networks
// ──────────────────────────────────────────────

#[test]
fn docker_networks_basic() {
    let data = json!({
        "count": 2,
        "partial": false,
        "networks": [
            {"host": "nas", "Name": "bridge", "Driver": "bridge", "Scope": "local"},
            {"host": "media", "Name": "host", "Driver": "host", "Scope": "local"}
        ]
    });
    let output = render_docker_networks_markdown(&data);
    assert!(
        output.starts_with("Docker Networks\nShowing 2 networks"),
        "{output}"
    );
    assert!(output.contains("- nas: bridge (bridge, local)"), "{output}");
    assert!(output.contains("- media: host (host, local)"), "{output}");
}

// ──────────────────────────────────────────────
// Docker volumes
// ──────────────────────────────────────────────

#[test]
fn docker_volumes_named_and_anonymous() {
    let data = json!({
        "count": 2,
        "partial": false,
        "volumes": [
            {"host": "nas", "Name": "myapp_data", "Driver": "local"},
            {"host": "nas", "Name": "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2", "Driver": "local"}
        ]
    });
    let output = render_docker_volumes_markdown(&data);
    assert!(output.contains("named: 1 | anonymous: 1"), "{output}");
    assert!(output.contains("- nas: myapp_data (local)"), "{output}");
    assert!(
        output.contains("- nas: a1b2c3d4e5f6a1b2… (anon) (local)"),
        "{output}"
    );
}

// ──────────────────────────────────────────────
// Container inspect
// ──────────────────────────────────────────────

#[test]
fn container_inspect_basic() {
    let data = json!({
        "available": true,
        "stdout": r#"[{"Name":"/nginx","State":{"Status":"running","Running":true,"StartedAt":"2024-01-01T00:00:00Z"},"RestartCount":0,"Config":{"Image":"nginx:latest","Cmd":["/usr/sbin/nginx"],"WorkingDir":"/","Env":["PATH=/usr/local/sbin:/usr/local/bin"]},"Mounts":[],"NetworkSettings":{"Ports":{},"Networks":{}}}]"#
    });
    let output = render_container_inspect_markdown(&data);
    assert!(output.contains("Container: nginx"));
    assert!(output.contains("**State**"));
    assert!(output.contains("Status: running"));
    assert!(output.contains("**Configuration**"));
    assert!(output.contains("Image: nginx:latest"));
}

#[test]
fn container_inspect_redacts_sensitive_env() {
    let data = json!({
        "available": true,
        "stdout": r#"[{"Name":"/myapp","State":{"Status":"running","Running":true,"StartedAt":"2024-01-01T00:00:00Z"},"RestartCount":0,"Config":{"Image":"myapp:v1","Cmd":[],"WorkingDir":"/","Env":["DB_PASSWORD=secret123","PUBLIC_VAR=hello"]},"Mounts":[],"NetworkSettings":{"Ports":{},"Networks":{}}}]"#
    });
    let output = render_container_inspect_markdown(&data);
    assert!(
        !output.contains("secret123"),
        "sensitive env values must be redacted"
    );
    assert!(
        output.contains("DB_PASSWORD=****"),
        "must show redacted key"
    );
    assert!(
        output.contains("PUBLIC_VAR=hello"),
        "non-sensitive env must be shown"
    );
}

// ──────────────────────────────────────────────
// Container logs
// ──────────────────────────────────────────────

#[test]
fn container_logs_short() {
    let data = json!({
        "available": true,
        "container": "nginx",
        "stdout": "line1\nline2\nline3"
    });
    let output = render_container_logs_markdown(&data);
    assert!(output.contains("Container Logs for nginx"));
    assert!(output.contains("line1"));
    assert!(output.contains("line2"));
    assert!(output.contains("line3"));
    assert!(
        !output.contains("Preview"),
        "short logs should not use preview format"
    );
}

#[test]
fn container_logs_preview_for_long_output() {
    let many_lines: Vec<String> = (1..=20).map(|i| format!("log line {i}")).collect();
    let data = json!({
        "available": true,
        "container": "nginx",
        "stdout": many_lines.join("\n")
    });
    let output = render_container_logs_markdown(&data);
    assert!(
        output.contains("Preview"),
        "long logs should use preview format"
    );
    assert!(output.contains("first 5"), "should show first 5 lines");
    assert!(output.contains("last 5"), "should show last 5 lines");
}

#[test]
fn container_logs_render_current_service_payload_shape() {
    let data = json!({
        "host": "devhost",
        "container": "nginx",
        "count": 2,
        "lines": ["ready", "served request"],
    });

    let output = render_container_logs_markdown(&data);

    assert!(output.contains("Container Logs for nginx (devhost)"));
    assert!(output.contains("Lines returned: 2 | truncated: no"));
    assert!(output.contains("ready"));
    assert!(output.contains("served request"));
}

// ──────────────────────────────────────────────
// Host status
// ──────────────────────────────────────────────

#[test]
fn host_status_mixed_states() {
    let data = json!({
        "count": 2,
        "partial": true,
        "status": [
            {"name": "edgehost", "connected": true, "containerCount": 10, "runningCount": 8, "failedServiceCount": 0},
            {"name": "nicks", "connected": true, "containerCount": 3, "runningCount": 3, "failedServiceCount": 2}
        ],
        "errors": {"boops": "Time|out\nagain"}
    });
    let output = render_host_status_markdown(&data);
    assert!(
        output.starts_with("Homelab Host Status\nHosts: 3 | Online: 2 | Offline: 1\nLegend:"),
        "{output}"
    );
    let rows: Vec<&str> = output.lines().skip(6).collect();
    assert_eq!(
        rows,
        [
            "| boops | ○ Offline (Time\\|out again) | — | — |",
            "| nicks | ⚠ Online, failed services: 2 | 3 | 3 |",
            "| edgehost | ● Online | 10 | 8 |",
        ]
    );
}

// ──────────────────────────────────────────────
// format_bytes helper
// ──────────────────────────────────────────────

#[test]
fn format_bytes_ranges() {
    use crate::formatters::format_bytes;
    assert_eq!(format_bytes(0), "0 B");
    assert_eq!(format_bytes(512), "512 B");
    assert_eq!(format_bytes(1024), "1.0 KB");
    assert_eq!(format_bytes(1536), "1.5 KB");
    assert_eq!(format_bytes(1024 * 1024), "1.0 MB");
    assert_eq!(format_bytes(1024 * 1024 * 1024), "1.0 GB");
    assert_eq!(format_bytes(1024_u64.pow(4)), "1.0 TB");
}

// ──────────────────────────────────────────────
// truncate helper
// ──────────────────────────────────────────────

#[test]
fn truncate_short_string_unchanged() {
    use crate::formatters::truncate;
    assert_eq!(truncate("hello", 10), "hello");
    assert_eq!(truncate("hello", 5), "hello");
}

#[test]
fn truncate_long_string_gets_ellipsis() {
    use crate::formatters::truncate;
    let result = truncate("hello world", 7);
    assert!(
        result.ends_with('…'),
        "truncated string must end with ellipsis"
    );
    assert!(
        result.chars().count() <= 7,
        "truncated string must be within limit"
    );
}

#[test]
fn scout_exec_markdown_does_not_claim_unknown_exit_as_success() {
    let result = crate::formatters::scout::render_scout_exec_markdown(
        &json!({"host":"fixture","command":"fixture","exit_code":null,"stderr":"stopped","stdout":""}),
    );
    assert!(result.contains("Exit: unknown"));
    assert!(!result.starts_with('✓'));
    assert!(result.contains("stopped"));
}
