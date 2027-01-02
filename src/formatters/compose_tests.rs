use serde_json::json;

use super::*;

#[test]
fn compose_list_reads_the_status_of_docker_compose_ls() {
    let data = json!({
        "host": "nas",
        "count": 4,
        "projects": [
            {"name": "myapp", "status": "running(2)", "service_count": 2},
            {"name": "half", "status": "exited(1), running(1)", "service_count": 2},
            {"name": "oldapp", "status": "exited(1)", "service_count": 1},
            {"name": "never", "status": "", "service_count": 0}
        ]
    });
    let output = render_compose_list_markdown(&data);
    assert!(
        output.starts_with("Docker Compose Stacks on nas"),
        "{output}"
    );
    assert!(
        output.contains("running: 1, partial: 1, stopped: 2"),
        "{output}"
    );
    let rows: Vec<Vec<&str>> = output
        .lines()
        .skip(7)
        .map(|line| line.split_whitespace().collect())
        .collect();
    assert_eq!(
        rows,
        [
            ["○", "oldapp", "stopped", "1"],
            ["○", "never", "stopped", "—"],
            ["◐", "half", "partial", "2"],
            ["●", "myapp", "running", "2"],
        ]
    );
}

#[test]
fn compose_status_reads_both_forms_of_docker_compose_ps() {
    let web = r#"{"Service":"web","State":"running","Health":"healthy","Publishers":[{"URL":"0.0.0.0","TargetPort":80,"PublishedPort":8080},{"URL":"::","TargetPort":80,"PublishedPort":8080},{"TargetPort":443,"PublishedPort":0}]}"#;
    let worker = r#"{"Service":"worker","State":"exited","Health":"","Publishers":[]}"#;
    for output in [format!("{web}\n{worker}"), format!("[{web},{worker}]")] {
        let data = json!({"host": "nas", "project": "myapp", "exit_code": 0, "output": output});
        let output = render_compose_status_markdown(&data);
        assert!(
            output.starts_with("Compose Stack: myapp on nas\nContainers: 2 | Running: 1"),
            "{output}"
        );
        let rows: Vec<Vec<&str>> = output
            .lines()
            .skip(7)
            .map(|line| line.split_whitespace().collect())
            .collect();
        assert_eq!(
            rows,
            [
                ["○", "worker", "exited", "—", "—"],
                ["●", "web", "running", "healthy", "8080→80"],
            ]
        );
    }
}

#[test]
fn compose_status_tells_empty_failed_and_cut_off_apart() {
    let render = |exit_code: i64, output: &str| {
        render_compose_status_markdown(
            &json!({"host": "nas", "project": "myapp", "exit_code": exit_code, "output": output}),
        )
    };
    assert!(render(0, "").contains("No containers are running."));
    assert!(render(0, "[]").contains("No containers are running."));
    assert!(
        render(0, "{\"Service\":\"web\",\"State\":\"running\"}\n{\"Serv")
            .contains("some containers are missing")
    );
    assert!(render(0, "{\"Serv").contains("{\"Serv"));
}

#[test]
fn compose_commands_say_whether_they_worked() {
    for (render, title) in [
        (
            render_compose_up_markdown as fn(&serde_json::Value) -> String,
            "Compose Up",
        ),
        (render_compose_down_markdown, "Compose Down"),
        (render_compose_restart_markdown, "Compose Restart"),
    ] {
        let done = render(&json!({
            "project": "myapp", "host": "nas", "succeeded": true, "exit_code": 0,
            "stdout": "", "stderr": "Container myapp-web-1 Started"
        }));
        assert!(
            done.starts_with(&format!("{title} for myapp on nas\n✓ Done")),
            "{done}"
        );
        assert!(done.contains("Container myapp-web-1 Started"), "{done}");

        let failed = render(&json!({
            "project": "myapp", "host": "nas", "succeeded": false, "exit_code": 17,
            "stdout": "", "stderr": "port is already allocated"
        }));
        assert!(failed.contains("✗ Failed (exit code 17)"), "{failed}");
        assert!(failed.contains("port is already allocated"), "{failed}");
    }
}

#[test]
fn compose_logs_tells_empty_and_failed_apart() {
    let render = |exit_code: i64| {
        render_compose_logs_markdown(
            &json!({"project": "myapp", "host": "nas", "logs": "", "exit_code": exit_code}),
        )
    };
    assert!(render(0).contains("No logs found."));
}

#[test]
fn compose_answers_say_why_the_command_failed() {
    for render in [
        render_compose_status_markdown as fn(&serde_json::Value) -> String,
        render_compose_logs_markdown,
        render_compose_up_markdown,
    ] {
        let answer = |exit_code: Option<i64>| {
            render(&json!({
                "host": "nas", "project": "myapp", "exit_code": exit_code,
                "stderr": "no such service: web"
            }))
        };
        let failed = answer(Some(1));
        assert!(failed.contains("✗ Failed (exit code 1)"), "{failed}");
        assert!(failed.contains("no such service: web"), "{failed}");

        let killed = answer(None);
        assert!(killed.contains("✗ Failed (it was stopped"), "{killed}");
        assert!(killed.contains("no such service: web"), "{killed}");
    }
}
