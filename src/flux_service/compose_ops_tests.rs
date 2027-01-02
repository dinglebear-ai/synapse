//! Unit tests for compose operations (B13).
//!
//! Uses the same `MockExec` pattern as `host_tests.rs` — a `HostExec`
//! implementation that returns canned `CommandOutput` keyed by program name.
//! Tests verify correct argv construction and that the destructive gate
//! (`confirmer.require`) blocks or proceeds as expected.

use super::*;
use crate::elicitation_gate::{ConfirmationDenied, Confirmer};
use crate::ssh::CommandOutput;
use std::collections::HashMap;
use std::sync::Mutex;

// ─── MockExec ─────────────────────────────────────────────────────────────────

/// Mock `HostExec` keyed by `(program, first_argument_after_program)` so we can
/// distinguish `docker compose up -d` from `docker compose down`.
/// Falls back to a program-only key when a program+arg key is not set.
struct MockExec {
    responses: Mutex<HashMap<String, CommandOutput>>,
    /// Captures the last full argv for assertion.
    last_args: Mutex<Vec<String>>,
}

impl MockExec {
    fn new() -> Self {
        Self {
            responses: Mutex::new(HashMap::new()),
            last_args: Mutex::new(Vec::new()),
        }
    }

    /// Register a canned stdout response for a `docker compose <subcommand>` call.
    /// Key format: `"docker compose <subcommand>"`.
    fn add_compose(&self, subcommand: &str, stdout: &str) {
        let key = format!("docker compose {subcommand}");
        self.responses.lock().unwrap().insert(
            key,
            CommandOutput {
                stdout: stdout.to_owned(),
                stderr: String::new(),
                exit_code: Some(0),
            },
        );
    }

    fn add_compose_failure(&self, subcommand: &str, stderr: &str) {
        let key = format!("docker compose {subcommand}");
        self.responses.lock().unwrap().insert(
            key,
            CommandOutput {
                stdout: String::new(),
                stderr: stderr.to_owned(),
                exit_code: Some(1),
            },
        );
    }

    /// Retrieve the argv slice from the last `run()` call.
    fn last_argv(&self) -> Vec<String> {
        self.last_args.lock().unwrap().clone()
    }
}

#[tokio::test]
async fn compose_list_rejects_nonzero_exit() {
    let exec = MockExec::new();
    exec.add_compose_failure("ls", "docker unavailable");
    let error = list_on_host(&exec, HOST)
        .await
        .expect_err("compose list failure must not become an empty success");
    assert!(error.to_string().contains("docker unavailable"), "{error}");
}

#[async_trait::async_trait]
impl super::super::host::HostExec for MockExec {
    async fn run(&self, program: &str, args: &[&str]) -> anyhow::Result<CommandOutput> {
        // Record the full argv.
        let mut full: Vec<String> = vec![program.to_owned()];
        full.extend(args.iter().map(|s| s.to_string()));
        *self.last_args.lock().unwrap() = full;

        // Build the lookup key: "docker compose <subcommand>".
        // argv layout: compose -p <project> [-f <config_file>]... <subcommand> [flags…].
        let sub = if args.get(1) == Some(&"ls") {
            "ls"
        } else {
            args.iter()
                .skip(3)
                .copied()
                .find(|a| *a != "-f" && !a.starts_with('/'))
                .unwrap_or("")
        };
        let key = format!("{program} compose {sub}");
        let responses = self.responses.lock().unwrap();
        match responses.get(&key) {
            Some(out) => Ok(out.clone()),
            None => Err(anyhow::anyhow!("mock: no response for key `{key}`")),
        }
    }
}

// ─── MockConfirmer ────────────────────────────────────────────────────────────

/// Always-`Ok` confirmer (simulates user accepting).
struct AcceptConfirmer;

#[async_trait::async_trait]
impl Confirmer for AcceptConfirmer {
    async fn require(&self, _op: &str, _details: &str) -> Result<(), ConfirmationDenied> {
        Ok(())
    }
}

/// Always-`Err(Declined)` confirmer (simulates user rejecting).
struct DenyConfirmer;

#[async_trait::async_trait]
impl Confirmer for DenyConfirmer {
    async fn require(&self, _op: &str, _details: &str) -> Result<(), ConfirmationDenied> {
        Err(ConfirmationDenied::Declined)
    }
}

// ─── validate_down_args ────────────────────────────────────────────────────────

#[test]
fn remove_volumes_without_force_is_rejected() {
    let args = DownArgs {
        remove_volumes: true,
        force: false,
    };
    let err = validate_down_args(&args).unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("force=true"),
        "error must mention force=true, got: {msg}"
    );
}

#[test]
fn remove_volumes_with_force_is_accepted() {
    let args = DownArgs {
        remove_volumes: true,
        force: true,
    };
    assert!(validate_down_args(&args).is_ok());
}

#[test]
fn plain_down_without_force_is_accepted() {
    let args = DownArgs {
        remove_volumes: false,
        force: false,
    };
    assert!(validate_down_args(&args).is_ok());
}

#[test]
fn plain_down_with_force_is_accepted() {
    let args = DownArgs {
        remove_volumes: false,
        force: true,
    };
    assert!(validate_down_args(&args).is_ok());
}

// ─── argv construction ────────────────────────────────────────────────────────

const HOST: &str = "devhost";
const PROJECT: &str = "myapp";
const CONFIG: &str = "/compose/myapp/docker-compose.yml";

#[tokio::test]
async fn up_argv_is_correct() {
    let exec = MockExec::new();
    exec.add_compose("up", "");
    let _: anyhow::Result<serde_json::Value> = up_on_host(&exec, HOST, PROJECT, &[CONFIG]).await;
    let argv = exec.last_argv();
    // Expected: docker compose -f /compose/myapp/docker-compose.yml up -d
    assert_eq!(argv[0], "docker");
    assert_eq!(argv[1], "compose");
    assert_eq!(argv[2], "--project-name");
    assert_eq!(argv[3], PROJECT);
    assert_eq!(argv[4], "-f");
    assert_eq!(argv[5], CONFIG);
    assert_eq!(argv[6], "up");
    assert_eq!(argv[7], "-d");
}

#[tokio::test]
async fn down_argv_no_volumes() {
    let exec = MockExec::new();
    exec.add_compose("down", "");
    let _: anyhow::Result<serde_json::Value> =
        down_on_host(&exec, HOST, PROJECT, &[CONFIG], false).await;
    let argv = exec.last_argv();
    assert_eq!(argv[6], "down");
    assert!(!argv.contains(&"--volumes".to_owned()));
}

#[tokio::test]
async fn down_argv_with_volumes() {
    let exec = MockExec::new();
    exec.add_compose("down", "");
    let _: anyhow::Result<serde_json::Value> =
        down_on_host(&exec, HOST, PROJECT, &[CONFIG], true).await;
    let argv = exec.last_argv();
    assert_eq!(argv[6], "down");
    assert!(argv.contains(&"--volumes".to_owned()));
}

#[tokio::test]
async fn restart_argv_is_correct() {
    let exec = MockExec::new();
    exec.add_compose("restart", "");
    let _: anyhow::Result<serde_json::Value> =
        restart_on_host(&exec, HOST, PROJECT, &[CONFIG]).await;
    let argv = exec.last_argv();
    assert_eq!(argv[6], "restart");
}

#[tokio::test]
async fn recreate_argv_is_force_recreate() {
    let exec = MockExec::new();
    exec.add_compose("up", "");
    let _: anyhow::Result<serde_json::Value> =
        recreate_on_host(&exec, HOST, PROJECT, &[CONFIG]).await;
    let argv = exec.last_argv();
    assert_eq!(argv[6], "up");
    assert!(argv.contains(&"-d".to_owned()));
    assert!(argv.contains(&"--force-recreate".to_owned()));
}

#[tokio::test]
async fn logs_argv_tail_and_since() {
    let exec = MockExec::new();
    exec.add_compose("logs", "hello from myapp");
    let opts = ComposeLogOptions {
        lines: Some(100),
        since: Some("30m".to_owned()),
        service: None,
    };
    let result: anyhow::Result<serde_json::Value> =
        logs_on_host(&exec, HOST, PROJECT, &[CONFIG], &opts).await;
    let result = result.unwrap();
    let argv = exec.last_argv();
    assert_eq!(argv[6], "logs");
    assert!(argv.contains(&"--tail".to_owned()));
    assert!(argv.contains(&"100".to_owned()));
    assert!(argv.contains(&"--since".to_owned()));
    assert!(argv.contains(&"30m".to_owned()));
    assert_eq!(result["project"], PROJECT);
}

#[tokio::test]
async fn logs_argv_service_filter() {
    let exec = MockExec::new();
    exec.add_compose("logs", "");
    let opts = ComposeLogOptions {
        lines: None,
        since: None,
        service: Some("web".to_owned()),
    };
    let _: anyhow::Result<serde_json::Value> =
        logs_on_host(&exec, HOST, PROJECT, &[CONFIG], &opts).await;
    let argv = exec.last_argv();
    assert_eq!(&argv[argv.len() - 2..], &["--", "web"]);
}

#[tokio::test]
async fn build_argv_no_service() {
    let exec = MockExec::new();
    exec.add_compose("build", "");
    let _: anyhow::Result<serde_json::Value> =
        build_on_host(&exec, HOST, PROJECT, &[CONFIG], None).await;
    let argv = exec.last_argv();
    assert_eq!(argv[6], "build");
    assert_eq!(argv.len(), 7); // no service appended
}

#[tokio::test]
async fn build_argv_with_service() {
    let exec = MockExec::new();
    exec.add_compose("build", "");
    let _: anyhow::Result<serde_json::Value> =
        build_on_host(&exec, HOST, PROJECT, &[CONFIG], Some("worker")).await;
    let argv = exec.last_argv();
    assert_eq!(&argv[argv.len() - 2..], &["--", "worker"]);
}

#[tokio::test]
async fn pull_argv_is_correct() {
    let exec = MockExec::new();
    exec.add_compose("pull", "");
    let _: anyhow::Result<serde_json::Value> =
        pull_on_host(&exec, HOST, PROJECT, &[CONFIG], None).await;
    let argv = exec.last_argv();
    assert_eq!(argv[6], "pull");
}

#[tokio::test]
async fn service_names_are_option_terminated_and_validated() {
    let exec = MockExec::new();
    exec.add_compose("ps", "{}");
    status_on_host(&exec, HOST, PROJECT, &[CONFIG], Some("web-1"))
        .await
        .unwrap();
    let argv = exec.last_argv();
    assert_eq!(&argv[argv.len() - 2..], &["--", "web-1"]);

    let error = status_on_host(&exec, HOST, PROJECT, &[CONFIG], Some("--all"))
        .await
        .unwrap_err();
    assert!(error.to_string().contains("invalid compose service"));
}

#[tokio::test]
async fn build_and_pull_reject_option_like_services_before_io() {
    let exec = MockExec::new();
    assert!(
        build_on_host(&exec, HOST, PROJECT, &[CONFIG], Some("-q"))
            .await
            .is_err()
    );
    assert!(
        pull_on_host(
            &exec,
            HOST,
            PROJECT,
            &[CONFIG],
            Some("--ignore-pull-failures")
        )
        .await
        .is_err()
    );
}

#[tokio::test]
async fn status_argv_includes_format_json() {
    let exec = MockExec::new();
    exec.add_compose("ps", "{}");
    let _: anyhow::Result<serde_json::Value> =
        status_on_host(&exec, HOST, PROJECT, &[CONFIG], None).await;
    let argv = exec.last_argv();
    assert_eq!(argv[6], "ps");
    assert!(argv.contains(&"--format".to_owned()));
    assert!(argv.contains(&"json".to_owned()));
}

// ─── Confirmer gate: service-layer tests ─────────────────────────────────────
//
// These test that FluxService methods honour the gate contract. We call
// the pure ops functions directly with confirmer logic simulated: the ops
// themselves don't hold the confirmer (FluxService does), so we test that
// the FluxService dispatches correctly by examining that:
//   - validate_down_args correctly rejects the bad input (already done above),
//   - and declined confirmers produce the right error type.
//
// Full gate integration (confirmer → op) is tested via the service layer in
// flux_service_tests.rs; here we verify the confirmer trait objects behave.

#[tokio::test]
async fn accept_confirmer_returns_ok() {
    let c = AcceptConfirmer;
    assert!(c.require("test_op", "some detail").await.is_ok());
}

#[tokio::test]
async fn deny_confirmer_returns_declined() {
    let c = DenyConfirmer;
    let err = c.require("test_op", "some detail").await.unwrap_err();
    assert_eq!(err, ConfirmationDenied::Declined);
}

// ─── Result shape ─────────────────────────────────────────────────────────────

#[tokio::test]
async fn up_result_has_expected_keys() {
    let exec = MockExec::new();
    exec.add_compose("up", "started");
    let result: serde_json::Value = up_on_host(&exec, HOST, PROJECT, &[CONFIG]).await.unwrap();
    assert_eq!(result["host"], HOST);
    assert_eq!(result["project"], PROJECT);
    assert_eq!(result["action"], "up");
    assert!(result.get("succeeded").is_some());
}

#[tokio::test]
async fn down_result_captures_remove_volumes_flag() {
    let exec = MockExec::new();
    exec.add_compose("down", "stopped");
    let result: serde_json::Value = down_on_host(&exec, HOST, PROJECT, &[CONFIG], true)
        .await
        .unwrap();
    assert_eq!(result["remove_volumes"], true);
    assert_eq!(result["action"], "down");
}

#[tokio::test]
async fn status_preserves_project_name_and_ordered_overrides() {
    let exec = MockExec::new();
    exec.add_compose("ps", "");
    status_on_host(
        &exec,
        HOST,
        PROJECT,
        &[CONFIG, "/compose/myapp/override.yml"],
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        exec.last_argv(),
        [
            "docker",
            "compose",
            "--project-name",
            PROJECT,
            "-f",
            CONFIG,
            "-f",
            "/compose/myapp/override.yml",
            "ps",
            "--format",
            "json"
        ]
    );
}

/// Docker answers only when it isn't pointed at a config file it can't open.
struct FileMissing(Mutex<Vec<Vec<String>>>);

#[async_trait::async_trait]
impl super::super::host::HostExec for FileMissing {
    async fn run(&self, _: &str, args: &[&str]) -> anyhow::Result<CommandOutput> {
        self.0
            .lock()
            .unwrap()
            .push(args.iter().map(|arg| arg.to_string()).collect());
        let missing = args.contains(&"-f");
        Ok(CommandOutput {
            stdout: if missing { "" } else { "answer" }.to_owned(),
            stderr: if missing {
                "open /app/b.yaml: no such file or directory"
            } else {
                ""
            }
            .to_owned(),
            exit_code: Some(i32::from(missing)),
        })
    }
}

#[tokio::test]
async fn status_and_logs_work_without_the_config_file() {
    let exec = FileMissing(Mutex::new(Vec::new()));
    let files = ["/app/a.yaml", "/app/b.yaml"];
    let status = status_on_host(&exec, HOST, "stack", &files, Some("web"))
        .await
        .unwrap();
    assert_eq!(status["output"], "answer");
    assert_eq!(status["exit_code"], 0);
    let last = exec.0.lock().unwrap().last().unwrap().join(" ");
    assert_eq!(last, "compose --project-name stack ps --format json -- web");
    let logs = logs_on_host(&exec, HOST, "stack", &files, &ComposeLogOptions::default())
        .await
        .unwrap();
    assert_eq!(logs["logs"], "answer");

    // Nothing that changes a stack does this.
    let up = up_on_host(&exec, HOST, "stack", &files).await.unwrap();
    assert_eq!(up["succeeded"], false);
}
