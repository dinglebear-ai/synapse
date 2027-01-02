//! Unit tests for scout process/disk operations (ps/df).

use crate::ssh::{CommandOutput, SshExecutor};
use crate::synapse::{HostConfig, HostProtocol};
use async_trait::async_trait;

fn ssh_host() -> HostConfig {
    let mut host = HostConfig::local();
    host.name = "remote".into();
    host.host = "remote.example".into();
    host.protocol = HostProtocol::Ssh;
    host
}

struct PsExec;
struct NoopExec;

#[async_trait]
impl SshExecutor for NoopExec {
    async fn exec(&self, _: &HostConfig, _: &str, _: &[&str]) -> anyhow::Result<CommandOutput> {
        Ok(CommandOutput {
            stdout: String::new(),
            stderr: String::new(),
            exit_code: Some(0),
        })
    }
}

#[async_trait]
impl SshExecutor for PsExec {
    async fn exec(
        &self,
        _: &HostConfig,
        program: &str,
        args: &[&str],
    ) -> anyhow::Result<CommandOutput> {
        if program == "env" && args.iter().any(|arg| arg.contains("ps aux --sort -%mem;;")) {
            Ok(CommandOutput {
                stdout: "USER PID %CPU %MEM\nroot 42 1.0 9.5\n".into(),
                stderr: String::new(),
                exit_code: Some(0),
            })
        } else {
            Ok(CommandOutput {
                stdout: String::new(),
                stderr: "error: unknown sort specifier".into(),
                exit_code: Some(1),
            })
        }
    }
}

#[test]
fn ps_memory_sort_uses_percent_mem_key() {
    let result = tokio::runtime::Runtime::new().unwrap().block_on(super::ps(
        &ssh_host(),
        &PsExec,
        Some("mem"),
        None,
        None,
        None,
    ));

    let value = result.expect("memory sort should use GNU ps's %mem key");
    assert_eq!(value["header"], "USER PID %CPU %MEM");
    assert_eq!(value["rows"], serde_json::json!(["root 42 1.0 9.5"]));
}

#[test]
fn ps_reports_nonzero_command_exit_with_stderr() {
    let error = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(super::ps(
            &ssh_host(),
            &PsExec,
            Some("pid"),
            None,
            None,
            None,
        ))
        .expect_err("non-zero ps exit must not become an empty success");

    let message = error.to_string();
    assert!(message.contains("exit code 1"), "{message}");
    assert!(message.contains("unknown sort specifier"), "{message}");
}

#[test]
fn ps_rejects_invalid_sort() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let host = HostConfig::local();

    let result = rt.block_on(super::ps(
        &host,
        &NoopExec,
        Some("inject; rm -rf /"),
        None,
        None,
        None,
    ));
    assert!(result.is_err(), "invalid sort must be rejected");
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("invalid sort"), "{msg}");
}

#[test]
fn df_rejects_relative_path() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let host = HostConfig::local();

    let result = rt.block_on(super::df(&host, &NoopExec, Some("relative/path")));
    assert!(result.is_err(), "relative path must be rejected");
}

#[test]
fn df_reports_nonzero_command_exit() {
    let error = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(super::df(&ssh_host(), &PsExec, None))
        .expect_err("non-zero df exit must not become empty disk usage");
    assert!(error.to_string().contains("exit code 1"), "{error}");
}

#[test]
fn process_prefix_excludes_incomplete_tail_and_marker() {
    assert_eq!(
        super::complete_ps_lines("head\nrow\npar\n[truncated]\n"),
        ("head\nrow", true)
    );
    assert_eq!(super::complete_ps_lines("head\nrow"), ("head\nrow", false));
    assert_eq!(super::complete_ps_lines("\n[truncated]\n"), ("", true));
}

/// Run the filter on `listing` in place of the output of `ps`.
fn filter_ps(listing: &str, keep: &str, user: &str, want: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("ps.txt");
    std::fs::write(&file, listing).unwrap();
    let output = std::process::Command::new("awk")
        .args([
            super::FILTER_PS_AWK,
            &format!("cat {}", file.display()),
            keep,
            user,
            want,
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn ps_filter_finds_a_process_past_the_answer_limit() {
    let mut listing = "USER PID COMMAND\n".to_owned();
    for pid in 0..2000 {
        listing.push_str(&format!("root {pid} /usr/bin/something --long\n"));
    }
    listing.push_str("www 5000 nginx: worker\nroot 5001 awk synapse_ps_filter nginx\n");

    let found = filter_ps(&listing, "51", "", "nginx");
    assert_eq!(found, "USER PID COMMAND\nwww 5000 nginx: worker\n");
    let by_user = filter_ps(&listing, "51", "www", "");
    assert_eq!(by_user, "USER PID COMMAND\nwww 5000 nginx: worker\n");
}

#[test]
fn ps_filter_keeps_to_the_limits() {
    let listing = format!(
        "USER PID\n{}",
        (0..100).map(|n| format!("root {n}\n")).collect::<String>()
    );
    assert_eq!(filter_ps(&listing, "3", "", "").lines().count(), 4);

    let wide = format!("USER PID\n{}", format!("{}\n", "x".repeat(9000)).repeat(3));
    let cut = filter_ps(&wide, "51", "", "");
    assert!(cut.starts_with("[truncated]\nUSER PID\n"));
    assert_eq!(cut.lines().count(), 3);
}

#[test]
fn ps_lists_this_process_by_default() {
    let command = std::fs::read_to_string("/proc/self/comm").unwrap_or_default();
    if command.is_empty() {
        return;
    }
    let pid = std::process::id().to_string();
    let value = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(super::ps(
            &HostConfig::local(),
            &NoopExec,
            None,
            Some(&pid),
            None,
            Some(5000),
        ))
        .unwrap();
    assert!(
        !value["rows"].to_string().contains("ps aux --sort"),
        "{value}"
    );
    assert!(
        value["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row.as_str().unwrap().contains(&pid)),
        "{value}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn ps_finds_a_process_by_letters_outside_ascii() {
    let name = format!("caf\u{e9}-worker-{}", std::process::id());
    let mut child = std::process::Command::new("sh")
        .args(["-c", "read line", &name])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let value = tokio::runtime::Runtime::new().unwrap().block_on(super::ps(
        &HostConfig::local(),
        &NoopExec,
        None,
        Some(&name),
        None,
        None,
    ));
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(value.unwrap()["rows"].as_array().unwrap().len(), 1);
}

/// Run the filter on the real command, with `uname` and `ps` replaced by scripts.
#[cfg(unix)]
fn ps_as(system: &str, ps: &str, sort: &str) -> std::process::Output {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    for (name, body) in [("uname", format!("echo {system}")), ("ps", ps.to_owned())] {
        let file = dir.path().join(name);
        std::fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::process::Command::new("awk")
        .args([super::FILTER_PS_AWK, &super::ps_command(sort), "9", "", ""])
        .env(
            "PATH",
            format!(
                "{}:{}",
                dir.path().display(),
                std::env::var("PATH").unwrap()
            ),
        )
        .output()
        .unwrap()
}

#[cfg(unix)]
#[test]
fn ps_sorts_on_systems_without_the_sort_option() {
    // Like macOS: no `--sort`, and only `-r` and `-m` sort.
    let ps = r#"case "$*" in *--sort*) exit 1;; "aux -r") echo HEAD; echo by-cpu; exit;;
"aux -m") echo HEAD; echo by-memory; exit;; esac
echo HEAD
echo 'root 7 0 0 0 0 ?? Ss Thu07AM 1101:25.99 old'
echo 'root 42 0 0 0 0 ?? Ss Thu07AM 9:01.00 new'"#;
    for (sort, first) in [
        ("cpu", "by-cpu"),
        ("mem", "by-memory"),
        ("pid", "new"),
        ("time", "old"),
    ] {
        let output = ps_as("Darwin", ps, sort);
        assert!(output.status.success(), "{sort}");
        let text = String::from_utf8(output.stdout).unwrap();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines[0], "HEAD", "{sort}");
        assert!(lines[1].ends_with(first), "{sort}: {text}");
    }
    let linux = ps_as("Linux", "echo HEAD; echo \"$*\"", "time");
    assert_eq!(linux.stdout, b"HEAD\naux --sort -time\n");
}

#[cfg(unix)]
#[test]
fn ps_without_any_output_is_a_failure() {
    for system in ["Darwin", "Linux"] {
        // The `awk` of macOS reports a failed command as a success.
        assert!(!ps_as(system, "exit 0", "cpu").status.success(), "{system}");
        assert!(!ps_as(system, "exit 1", "pid").status.success(), "{system}");
    }
}
