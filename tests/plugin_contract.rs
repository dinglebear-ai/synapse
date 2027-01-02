use serde_json::Value;
use std::fs;
use std::process::Command;

use tempfile::tempdir;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

fn read(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_else(|err| panic!("failed to read {path}: {err}"))
}

fn json(path: &str) -> Value {
    serde_json::from_str(&read(path)).unwrap_or_else(|err| panic!("failed to parse {path}: {err}"))
}

#[test]
fn plugin_manifests_exist_for_all_supported_hosts() {
    for path in [
        "plugins/synapse/.claude-plugin/plugin.json",
        "plugins/synapse/.codex-plugin/plugin.json",
        "plugins/synapse/gemini-extension.json",
        "plugins/synapse/.mcp.json",
        "plugins/synapse/monitors/monitors.json",
        "plugins/synapse/skills/synapse/SKILL.md",
    ] {
        assert!(std::path::Path::new(path).exists(), "{path} should exist");
    }
}

#[test]
fn plugin_manifests_share_identity_and_connection_settings() {
    let claude = json("plugins/synapse/.claude-plugin/plugin.json");
    let codex = json("plugins/synapse/.codex-plugin/plugin.json");
    let gemini = json("plugins/synapse/gemini-extension.json");
    let mcp = json("plugins/synapse/.mcp.json");

    assert_eq!(claude["name"], "synapse");
    assert_eq!(codex["name"], "synapse");
    assert_eq!(gemini["name"], "synapse");

    let repository = claude["repository"].as_str().unwrap();
    assert!(
        repository.ends_with("/synapse"),
        "plugin repository must identify the Synapse repository: {repository}"
    );
    assert_eq!(codex["repository"], claude["repository"]);
    assert_eq!(gemini["repository"], claude["repository"]);

    let user_config = claude["userConfig"].as_object().unwrap();
    for key in [
        "server_url",
        "api_token",
        "synapse_hosts_config",
        "synapse_config_file",
    ] {
        assert!(
            user_config.contains_key(key),
            "Claude userConfig missing {key}"
        );
    }

    let gemini_settings: Vec<&str> = gemini["settings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|setting| setting["name"].as_str().unwrap())
        .collect();
    for key in [
        "server_url",
        "api_token",
        "synapse_hosts_config",
        "synapse_config_file",
    ] {
        assert!(
            gemini_settings.contains(&key),
            "Gemini settings missing {key}"
        );
    }

    assert_eq!(
        mcp["mcpServers"]["synapse"]["url"],
        "${user_config.server_url}/mcp"
    );
    assert_eq!(
        mcp["mcpServers"]["synapse"]["headers"]["Authorization"],
        "Bearer ${user_config.api_token}"
    );
    assert_eq!(
        gemini["mcpServers"]["synapse"]["url"],
        "${settings.server_url}/mcp"
    );
    assert_eq!(
        gemini["mcpServers"]["synapse"]["headers"]["Authorization"],
        "Bearer ${settings.api_token}"
    );
}

/// The plugin package ships no lifecycle hooks. Setup is an explicit operator
/// command (`synapse setup plugin-hook`), not something a `SessionStart` hook
/// runs. Guards against a hooks directory or manifest key creeping back in.
#[test]
fn plugin_package_ships_no_lifecycle_hooks() {
    assert!(
        !std::path::Path::new("plugins/synapse/hooks").exists(),
        "plugin package must not ship a hooks directory"
    );
    for path in [
        "plugins/synapse/.claude-plugin/plugin.json",
        "plugins/synapse/.codex-plugin/plugin.json",
        "plugins/synapse/gemini-extension.json",
    ] {
        assert!(
            json(path).get("hooks").is_none(),
            "{path} must not declare a hooks key"
        );
    }
}

/// Monitors must invoke the binary resolved from PATH. A wrapper script under
/// `hooks/` would reintroduce the shell layer that was deliberately removed.
#[test]
fn monitors_invoke_the_path_binary_directly() {
    let monitors = json("plugins/synapse/monitors/monitors.json");
    let entries = monitors.as_array().expect("monitors.json must be an array");
    assert!(!entries.is_empty(), "expected at least one monitor");
    for entry in entries {
        let command = entry["command"].as_str().unwrap();
        assert!(
            !command.contains("hooks/"),
            "monitor must not call a hooks/ wrapper script: {command}"
        );
        assert!(
            command.starts_with("synapse "),
            "monitor must invoke the PATH binary: {command}"
        );
        assert!(
            !command.contains("${user_config"),
            "Claude Code refuses plugin settings in a monitor command: {command}"
        );
        assert!(
            command.contains("--quiet-until-up"),
            "a server on another computer must not be reported as down: {command}"
        );
    }
}

#[test]
fn plugin_hook_standard_is_documented() {
    let plugins = read("docs/PLUGINS.md");
    let patterns = read("docs/PATTERNS.md");
    for doc in [plugins, patterns] {
        assert!(doc.contains("<binary> setup plugin-hook"));
        assert!(doc.contains("<binary> setup plugin-hook --no-repair"));
        assert!(doc.contains("exit_policy"));
        assert!(doc.contains("blocking_failures"));
        assert!(doc.contains("advisory_failures"));
        assert!(doc.contains("ran_repair"));
    }
}

fn synapse_bin() -> &'static str {
    // Cargo exposes integration-test binaries at compile time. Using a runtime
    // lookup with a target/debug fallback is unreliable for alternate target
    // directories such as cargo-llvm-cov's target/llvm-cov-target.
    env!("CARGO_BIN_EXE_synapse")
}

fn setup_command(data_dir: &std::path::Path) -> Command {
    let mut cmd = Command::new(synapse_bin());
    cmd.env_clear()
        .env("HOME", data_dir)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("CLAUDE_PLUGIN_DATA", data_dir)
        .env("SYNAPSE_MCP_PORT", "0")
        .env("SYNAPSE_MCP_TOKEN", "mcp-secret");
    cmd
}

#[test]
fn setup_plugin_hook_no_repair_emits_json_contract() {
    let dir = tempdir().unwrap();
    let mut cmd = setup_command(dir.path());
    let output = cmd
        .args(["setup", "plugin-hook", "--no-repair"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["exit_policy"], "advisory_failure");
    assert_eq!(json["ran_repair"], false);
    assert_eq!(json["no_repair"], true);
    assert!(json["blocking_failures"].as_array().unwrap().is_empty());
    assert!(
        json["advisory_failures"]
            .as_array()
            .unwrap()
            .iter()
            .any(|failure| failure["code"] == "env_file_missing")
    );
    assert!(!dir.path().join(".env").exists());
}

#[test]
fn setup_repair_creates_env_file_without_upstream_contact() {
    let dir = tempdir().unwrap();
    let missing = dir.path().join("appdata");
    let mut cmd = setup_command(&missing);
    let output = cmd.args(["setup", "repair"]).output().unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["exit_policy"], "success");
    assert_eq!(json["ran_repair"], true);
    assert_eq!(json["no_repair"], false);

    let env_file = std::fs::read_to_string(missing.join(".env")).unwrap();
    assert!(env_file.contains("SYNAPSE_MCP_HOST="));
    assert!(env_file.contains("SYNAPSE_MCP_TOKEN=mcp-secret"));
    assert_env_file_mode(missing.join(".env").as_path());
}

#[test]
fn setup_repair_updates_an_existing_env_file_and_makes_it_private() {
    let dir = tempdir().unwrap();
    let env_path = dir.path().join(".env");
    fs::write(&env_path, "# my notes\nSYNAPSE_MCP_ALLOWED_HOSTS=nas\n").unwrap();
    #[cfg(unix)]
    fs::set_permissions(&env_path, fs::Permissions::from_mode(0o644)).unwrap();

    let mut cmd = setup_command(dir.path());
    let output = cmd.args(["setup", "repair"]).output().unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let env_file = fs::read_to_string(&env_path).unwrap();
    assert!(env_file.starts_with("# my notes\nSYNAPSE_MCP_ALLOWED_HOSTS=nas\n"));
    assert!(env_file.contains("SYNAPSE_MCP_HOST="));
    assert_env_file_mode(&env_path);
}

fn assert_env_file_mode(path: &std::path::Path) {
    #[cfg(unix)]
    assert_eq!(
        fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

// ── OAuth setup validation (H12) ─────────────────────────────────────────────
//
// These helpers build a Command with OAuth mode enabled and all four OAuth
// credentials present, then selectively omit one field per test to confirm
// the expected blocking-failure code is reported by `setup plugin-hook
// --no-repair`.
//
// Notes:
//   - `setup_command` sets SYNAPSE_MCP_TOKEN, which normally selects bearer
//     mode.  We override that by adding SYNAPSE_MCP_AUTH_MODE=oauth.
//   - We omit SYNAPSE_MCP_TOKEN here so the setup logic enters the OAuth
//     credential-check branch (token takes precedence in bearer mode).
//   - Port is kept at 0 (from setup_command) to avoid mcp_port_in_use noise.

fn oauth_setup_command(data_dir: &std::path::Path) -> Command {
    let mut cmd = Command::new(synapse_bin());
    cmd.env_clear()
        .env("HOME", data_dir)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("CLAUDE_PLUGIN_DATA", data_dir)
        .env("SYNAPSE_MCP_PORT", "0")
        .env("SYNAPSE_MCP_AUTH_MODE", "oauth")
        .env("SYNAPSE_MCP_PUBLIC_URL", "https://mcp.synapse.test")
        .env("SYNAPSE_MCP_GOOGLE_CLIENT_ID", "test-client-id")
        .env("SYNAPSE_MCP_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .env("SYNAPSE_MCP_TOKEN_ENCRYPTION_KEY", "01".repeat(32))
        .env("SYNAPSE_MCP_AUTH_ADMIN_EMAIL", "admin@synapse.test");
    cmd
}

fn blocking_failure_codes(output: &std::process::Output) -> Vec<String> {
    let json: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout not JSON: {e}\nstdout: {}",
            String::from_utf8_lossy(&output.stdout)
        )
    });
    json["blocking_failures"]
        .as_array()
        .expect("blocking_failures should be an array")
        .iter()
        .map(|f| f["code"].as_str().unwrap_or("").to_string())
        .collect()
}

#[test]
fn oauth_missing_public_url_produces_blocking_failure() {
    let dir = tempdir().unwrap();
    let mut cmd = oauth_setup_command(dir.path());
    // Remove the public URL so the check fires.
    cmd.env_remove("SYNAPSE_MCP_PUBLIC_URL");
    let output = cmd
        .args(["setup", "plugin-hook", "--no-repair"])
        .output()
        .unwrap();

    // setup exits non-zero when there are blocking failures.
    assert!(
        !output.status.success(),
        "expected non-zero exit for blocking failure; stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let codes = blocking_failure_codes(&output);
    assert!(
        codes.contains(&"missing_oauth_public_url".to_string()),
        "expected missing_oauth_public_url in blocking_failures, got: {codes:?}"
    );
}

#[test]
fn oauth_missing_client_id_produces_blocking_failure() {
    let dir = tempdir().unwrap();
    let mut cmd = oauth_setup_command(dir.path());
    cmd.env_remove("SYNAPSE_MCP_GOOGLE_CLIENT_ID");
    let output = cmd
        .args(["setup", "plugin-hook", "--no-repair"])
        .output()
        .unwrap();

    assert!(
        !output.status.success(),
        "expected non-zero exit for blocking failure; stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let codes = blocking_failure_codes(&output);
    assert!(
        codes.contains(&"missing_oauth_client_id".to_string()),
        "expected missing_oauth_client_id in blocking_failures, got: {codes:?}"
    );
}

#[test]
fn oauth_missing_client_secret_produces_blocking_failure() {
    let dir = tempdir().unwrap();
    let mut cmd = oauth_setup_command(dir.path());
    cmd.env_remove("SYNAPSE_MCP_GOOGLE_CLIENT_SECRET");
    let output = cmd
        .args(["setup", "plugin-hook", "--no-repair"])
        .output()
        .unwrap();

    assert!(
        !output.status.success(),
        "expected non-zero exit for blocking failure; stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let codes = blocking_failure_codes(&output);
    assert!(
        codes.contains(&"missing_oauth_client_secret".to_string()),
        "expected missing_oauth_client_secret in blocking_failures, got: {codes:?}"
    );
}

#[test]
fn oauth_missing_admin_email_produces_blocking_failure() {
    let dir = tempdir().unwrap();
    let mut cmd = oauth_setup_command(dir.path());
    cmd.env_remove("SYNAPSE_MCP_AUTH_ADMIN_EMAIL");
    let output = cmd
        .args(["setup", "plugin-hook", "--no-repair"])
        .output()
        .unwrap();

    assert!(
        !output.status.success(),
        "expected non-zero exit for blocking failure; stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let codes = blocking_failure_codes(&output);
    assert!(
        codes.contains(&"missing_oauth_admin_email".to_string()),
        "expected missing_oauth_admin_email in blocking_failures, got: {codes:?}"
    );
}

// ── write_env OAuth branch (L28) ──────────────────────────────────────────────
//
// When `auth_mode = OAuth` with all OAuth fields set, `setup repair` must
// write a .env that includes SYNAPSE_MCP_AUTH_MODE=oauth and all required OAuth
// credential lines.

#[test]
fn setup_repair_oauth_writes_oauth_env_lines() {
    let dir = tempdir().unwrap();
    let data_dir = dir.path().join("appdata");
    let mut cmd = oauth_setup_command(&data_dir);
    let output = cmd.args(["setup", "repair"]).output().unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["exit_policy"], "success");
    assert_eq!(json["ran_repair"], true);

    let env_file = fs::read_to_string(data_dir.join(".env")).unwrap();
    assert!(
        env_file.contains("SYNAPSE_MCP_AUTH_MODE=oauth"),
        ".env should contain SYNAPSE_MCP_AUTH_MODE=oauth"
    );
    assert!(
        env_file.contains("SYNAPSE_MCP_PUBLIC_URL=https://mcp.synapse.test"),
        ".env should contain SYNAPSE_MCP_PUBLIC_URL"
    );
    assert!(
        env_file.contains("SYNAPSE_MCP_GOOGLE_CLIENT_ID=test-client-id"),
        ".env should contain SYNAPSE_MCP_GOOGLE_CLIENT_ID"
    );
    assert!(
        env_file.contains("SYNAPSE_MCP_GOOGLE_CLIENT_SECRET=test-client-secret"),
        ".env should contain SYNAPSE_MCP_GOOGLE_CLIENT_SECRET"
    );
    assert!(
        env_file.contains("SYNAPSE_MCP_AUTH_ADMIN_EMAIL=admin@synapse.test"),
        ".env should contain SYNAPSE_MCP_AUTH_ADMIN_EMAIL"
    );
    let expected = format!("SYNAPSE_MCP_TOKEN_ENCRYPTION_KEY={}", "01".repeat(32));
    assert!(env_file.contains(&expected));
    let output = oauth_setup_command(&data_dir)
        .env_remove("SYNAPSE_MCP_TOKEN_ENCRYPTION_KEY")
        .args(["setup", "repair"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(
        fs::read_to_string(data_dir.join(".env"))
            .unwrap()
            .contains(&expected)
    );
    assert_env_file_mode(&data_dir.join(".env"));
}

#[test]
fn native_plugin_packs_preserve_local_stdio_connection_and_skills() {
    let skill = read("plugins/synapse/skills/synapse/SKILL.md");
    for (client, hidden) in [("claude", ".claude"), ("codex", ".agents")] {
        let pack = format!("plugins/synapse/{client}");
        for file in ["plugin.json", &format!(".{client}-plugin/plugin.json")] {
            let manifest = json(&format!("{pack}/{file}"));
            assert_eq!(manifest["name"], "synapse");
            assert_eq!(manifest["license"], "AGPL-3.0-only");
            assert!(manifest.get("hooks").is_none());
            assert!(manifest.get("userConfig").is_none());
        }
        for file in ["mcp.json", ".mcp.json"] {
            let value = json(&format!("{pack}/{file}"));
            assert_eq!(
                value["mcpServers"]["synapse"],
                serde_json::json!({
                    "type":"stdio","command":"synapse","args":["mcp"]
                })
            );
        }
        assert_eq!(read(&format!("{pack}/skills/synapse/SKILL.md")), skill);
        assert_eq!(
            read(&format!("{pack}/{hidden}/skills/synapse/SKILL.md")),
            skill
        );
    }
}
