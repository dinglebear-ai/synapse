//! `synapse watch` — health monitor for the MCP HTTP server.
//!
//! Polls `{url}/health` on a fixed interval and emits a single stdout line
//! whenever the server state changes. Stdout is the event stream; the plugin
//! monitor runtime delivers each line to Claude as a notification.
//!
//! States:
//!   UP       — /health returned 2xx
//!   DEGRADED — /health returned a non-2xx HTTP response
//!   DOWN     — connection refused / timeout / DNS failure
//!
//! Only state *changes* produce output, so Claude isn't spammed while the
//! server is stable. The initial state always emits one line, unless
//! `--quiet-until-up` is set: then nothing is said before the first UP.

use std::time::{Duration, Instant};

use anyhow::Result;

/// Server reachability state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ServerState {
    Up,
    Degraded(u16),
    Down,
}

impl std::fmt::Display for ServerState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ServerState::Up => write!(f, "UP"),
            ServerState::Degraded(code) => write!(f, "DEGRADED(HTTP {code})"),
            ServerState::Down => write!(f, "DOWN"),
        }
    }
}

/// Run the health watch loop. Exits only on CTRL+C or fatal error.
///
/// Each state change emits exactly one line to stdout. The first poll emits
/// regardless of state, or with `quiet_until_up` only once the server is up. All other output goes to stderr so it doesn't
/// pollute the event stream.
pub async fn run_watch(base_url: &str, interval_secs: u64, quiet_until_up: bool) -> Result<()> {
    if interval_secs == 0 {
        return Err(anyhow::anyhow!("interval must be at least 1 second"));
    }
    let health_url = format!("{}/health", base_url.trim_end_matches('/'));
    let interval = Duration::from_secs(interval_secs);

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()?;

    eprintln!(
        "[synapse watch] polling {} every {}s — emitting stdout on state change",
        health_url, interval_secs
    );

    let mut last_state: Option<ServerState> = None;
    let mut state_since = Instant::now();

    loop {
        let current = probe(&client, &health_url).await;

        if should_report(last_state, current, quiet_until_up) {
            let line = format_event(
                base_url,
                &current,
                last_state,
                state_since.elapsed(),
                interval_secs,
            );
            println!("{line}");
            state_since = Instant::now();
            last_state = Some(current);
        }

        tokio::time::sleep(interval).await;
    }
}

/// Whether a probe is news. `last` is the state that was reported last.
fn should_report(last: Option<ServerState>, current: ServerState, quiet_until_up: bool) -> bool {
    match last {
        Some(last) => last != current,
        None => !quiet_until_up || current == ServerState::Up,
    }
}

/// Probe the health endpoint and classify the result.
async fn probe(client: &reqwest::Client, url: &str) -> ServerState {
    match client.get(url).send().await {
        Ok(r) if r.status().is_success() => ServerState::Up,
        Ok(r) => ServerState::Degraded(r.status().as_u16()),
        Err(e) => {
            // Timeouts and connection refusals are expected transient DOWN states.
            // Anything else (TLS error, DNS failure, etc.) likely indicates a
            // configuration problem — log it to stderr so the operator can diagnose.
            if !e.is_timeout() && !e.is_connect() {
                eprintln!("[synapse watch] probe error (may indicate config issue): {e}");
            }
            ServerState::Down
        }
    }
}

#[cfg(test)]
#[path = "watch_tests.rs"]
mod tests;

/// Format a state-change event line for the monitor stream.
fn format_event(
    base_url: &str,
    current: &ServerState,
    prev: Option<ServerState>,
    prev_duration: Duration,
    interval_secs: u64,
) -> String {
    match (current, prev) {
        // Recovery — bind prev_state so we avoid unwrap and display it cleanly.
        (ServerState::Up, Some(prev_state @ (ServerState::Down | ServerState::Degraded(_)))) => {
            format!(
                "[synapse] UP — {} recovered after {}s (was {})",
                base_url,
                prev_duration.as_secs(),
                prev_state,
            )
        }
        // Initial healthy state
        (ServerState::Up, _) => format!("[synapse] UP — {} is healthy", base_url),
        // Went down
        (ServerState::Down, _) => format!(
            "[synapse] DOWN — {} is unreachable (retrying every {}s)",
            base_url, interval_secs
        ),
        // Degraded (non-2xx)
        (ServerState::Degraded(code), _) => {
            format!("[synapse] DEGRADED — {} returned HTTP {code}", base_url)
        }
    }
}
