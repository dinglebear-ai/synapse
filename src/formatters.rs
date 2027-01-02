//! Response formatting layer.
//!
//! Provides a [`ResponseFormat`] enum for selecting between markdown and JSON
//! output, plus per-domain free functions for rendering rich markdown.
//!
//! # Design
//!
//! - **No trait.** Two concrete render paths only:
//!   - `render_<domain>_<view>_markdown(&Value) -> String` — domain-specific markdown.
//!   - `serde_json::to_string_pretty(&value)` — JSON passthrough (no wrapper).
//! - **No cache.** JSON serialization is cheap; markdown is not in a hot loop.
//! - **`&serde_json::Value` inputs.** Service methods return `Result<Value>`; renderers
//!   consume the value by reference so the caller can still handle JSON mode.
//!
//! # Per-domain modules
//!
//! - [`container`] — `render_container_*_markdown`
//! - [`compose`]   — `render_compose_*_markdown`
//! - [`docker`]    — `render_docker_*_markdown`
//! - [`host`]      — `render_host_*_markdown`
//! - [`scout`]     — `render_scout_*_markdown`

use std::io::{self, Write};

pub mod compose;
pub mod container;
pub mod docker;
pub mod host;
pub mod scout;

const GENERIC_MARKDOWN_MAX_BYTES: usize = 16 * 1024;

// Unit tests live in a sidecar file — see src/formatters_tests.rs.
#[cfg(test)]
#[path = "formatters_tests.rs"]
mod tests;

/// Output format requested by the caller.
///
/// Parse from a JSON string arg with [`ResponseFormat::parse`] (shim-layer
/// responsibility). Absence of the arg → [`ResponseFormat::Markdown`] default.
/// An unrecognised string is an error — never a silent fallback.
///
/// # Examples
///
/// ```rust
/// use synapse::formatters::ResponseFormat;
///
/// assert_eq!(ResponseFormat::parse(None).unwrap(), ResponseFormat::Markdown);
/// assert_eq!(ResponseFormat::parse(Some("json")).unwrap(), ResponseFormat::Json);
/// assert_eq!(ResponseFormat::parse(Some("markdown")).unwrap(), ResponseFormat::Markdown);
/// assert!(ResponseFormat::parse(Some("xml")).is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResponseFormat {
    /// Rich markdown output (default).
    Markdown,
    /// Pretty-printed JSON (`serde_json::to_string_pretty`).
    Json,
}

impl ResponseFormat {
    /// Parse an optional string argument into a `ResponseFormat`.
    ///
    /// - `None` → `Ok(Markdown)` (the default)
    /// - `Some("markdown")` → `Ok(Markdown)`
    /// - `Some("json")` → `Ok(Json)`
    /// - any other value → `Err` with a clear message
    pub fn parse(value: Option<&str>) -> Result<Self, String> {
        match value {
            None => Ok(Self::Markdown),
            Some(s) => match s.trim().to_ascii_lowercase().as_str() {
                "markdown" | "md" => Ok(Self::Markdown),
                "json" => Ok(Self::Json),
                other => Err(format!(
                    "unknown response_format {other:?}; expected \"markdown\" or \"json\""
                )),
            },
        }
    }

    /// Returns `true` if this is the JSON variant.
    #[inline]
    pub fn is_json(self) -> bool {
        self == Self::Json
    }

    /// Render a `serde_json::Value` according to the format.
    ///
    /// - `Markdown` → delegates to the provided closure.
    /// - `Json` → `serde_json::to_string_pretty`.
    ///
    /// This helper lets call sites stay concise:
    ///
    /// ```rust,ignore
    /// let out = fmt.render(&value, |v| render_container_list_markdown(v));
    /// ```
    pub fn render<F>(&self, value: &serde_json::Value, markdown_fn: F) -> String
    where
        F: FnOnce(&serde_json::Value) -> String,
    {
        match self {
            Self::Markdown => markdown_fn(value),
            Self::Json => serde_json::to_string_pretty(value)
                .unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}")),
        }
    }
}

pub fn render_action_output(
    tool: &str,
    action: &str,
    subaction: Option<&str>,
    response_format: Option<&str>,
    value: &serde_json::Value,
) -> Result<String, String> {
    let format = ResponseFormat::parse(response_format)?;
    Ok(format.render(value, |v| match (tool, action, subaction) {
        (_, "help", _) => render_help_value(v),
        ("flux", "docker", Some("info")) => docker::render_docker_info_markdown(v),
        ("flux", "docker", Some("df")) => docker::render_docker_df_markdown(v),
        ("flux", "docker", Some("images")) => docker::render_docker_images_markdown(v),
        ("flux", "docker", Some("networks")) => docker::render_docker_networks_markdown(v),
        ("flux", "docker", Some("volumes")) => docker::render_docker_volumes_markdown(v),
        ("flux", "container", Some("list" | "search")) => {
            if bounded_pretty_json(v, GENERIC_MARKDOWN_MAX_BYTES).1 {
                // Too long with every detail: one line for each container.
                container::render_container_table_markdown(v)
            } else {
                let rendered = render_generic_markdown(v);
                match container::inventory_truncation_message(v) {
                    Some(notice) => format!("{notice}\n\n{rendered}"),
                    None => rendered,
                }
            }
        }
        ("flux", "container", Some("inspect")) => container::render_container_inspect_markdown(v),
        ("flux", "container", Some("logs")) => container::render_container_logs_markdown(v),
        ("flux", "container", Some("start")) => container::render_container_start_markdown(v),
        ("flux", "container", Some("stop")) => container::render_container_stop_markdown(v),
        ("flux", "container", Some("restart")) => container::render_container_restart_markdown(v),
        ("flux", "host", Some("status")) => host::render_host_status_markdown(v),
        ("flux", "host", Some("resources")) => host::render_host_resources_markdown(v),
        ("flux", "host", Some("ports")) => host::render_host_ports_markdown(v),
        ("flux", "compose", Some("list")) => compose::render_compose_list_markdown(v),
        ("flux", "compose", Some("status")) => compose::render_compose_status_markdown(v),
        ("flux", "compose", Some("up")) => compose::render_compose_up_markdown(v),
        ("flux", "compose", Some("down")) => compose::render_compose_down_markdown(v),
        ("flux", "compose", Some("restart")) => compose::render_compose_restart_markdown(v),
        ("flux", "compose", Some("logs")) => compose::render_compose_logs_markdown(v),
        ("scout", "nodes", _) => scout::render_scout_nodes_markdown(v),
        ("scout", "ps", _) => {
            let rendered = render_generic_markdown(v);
            match scout::ps_truncation_message(v) {
                Some(notice) => format!("{notice}\n\n{rendered}"),
                None => rendered,
            }
        }
        ("scout", "peek", _) => scout::render_scout_peek_markdown(v),
        ("scout", "df", _) => scout::render_scout_df_markdown(v),
        ("scout", "exec", _) => scout::render_scout_exec_markdown(v),
        ("scout", "logs", Some("syslog")) => scout::render_scout_syslog_markdown(v),
        ("scout", "logs", Some("journal")) => scout::render_scout_journal_markdown(v),
        ("scout", "logs", Some("dmesg")) => scout::render_scout_dmesg_markdown(v),
        ("scout", "logs", Some("auth")) => scout::render_scout_auth_markdown(v),
        _ => render_generic_markdown(v),
    }))
}

fn render_help_value(value: &serde_json::Value) -> String {
    value
        .as_str()
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| render_generic_markdown(value))
}

fn render_generic_markdown(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => "No result".to_owned(),
        serde_json::Value::Bool(v) => v.to_string(),
        serde_json::Value::Number(v) => v.to_string(),
        serde_json::Value::String(v) => v.clone(),
        serde_json::Value::Array(_) | serde_json::Value::Object(_) => {
            let (json, truncated) = bounded_pretty_json(value, GENERIC_MARKDOWN_MAX_BYTES);
            let notice = if truncated {
                "\n\nOutput truncated at 16 KiB. Use `response_format: \"json\"` for the full result."
            } else {
                ""
            };
            format!(
                "Result\n\n{}{notice}",
                markdown_code_block(Some("json"), &json)
            )
        }
    }
}

struct BoundedWriter {
    bytes: Vec<u8>,
    limit: usize,
    truncated: bool,
}

impl Write for BoundedWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let remaining = self.limit.saturating_sub(self.bytes.len());
        let written = remaining.min(buffer.len());
        self.bytes.extend_from_slice(&buffer[..written]);
        if written < buffer.len() {
            self.truncated = true;
            return Err(io::Error::other("formatted output limit reached"));
        }
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn bounded_pretty_json(value: &serde_json::Value, limit: usize) -> (String, bool) {
    let mut writer = BoundedWriter {
        bytes: Vec::with_capacity(limit.min(4096)),
        limit,
        truncated: false,
    };
    let result = serde_json::to_writer_pretty(&mut writer, value);
    if writer.truncated {
        return (
            serde_json::json!({
                "truncated": true,
                "message": "Structured result exceeded the Markdown rendering limit"
            })
            .to_string(),
            true,
        );
    }
    if result.is_err() {
        return ("Unable to serialize result".to_owned(), false);
    }
    (String::from_utf8_lossy(&writer.bytes).into_owned(), false)
}

pub(crate) fn markdown_code_block(language: Option<&str>, content: &str) -> String {
    let longest_run = content
        .split(|character| character != '`')
        .map(str::len)
        .max()
        .unwrap_or(0);
    let fence = "`".repeat(longest_run.saturating_add(1).max(3));
    let language = language.unwrap_or("");
    format!("{fence}{language}\n{content}\n{fence}")
}

/// Return the current UTC time formatted per STYLE.md §3.6.
///
/// Format: `As of (UTC): HH:MM:SS | MM/DD/YYYY`
pub(crate) fn format_timestamp() -> String {
    let now = jiff::Timestamp::now();
    format!(
        "As of (UTC): {} | {}",
        now.strftime("%H:%M:%S"),
        now.strftime("%m/%d/%Y")
    )
}

/// Format a byte count into a compact human-readable string.
///
/// Follows the SI prefix convention used in synapse-mcp (e.g. `1.5 GB`).
pub(crate) fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    const TB: u64 = GB * 1024;

    if bytes >= TB {
        format!("{:.1} TB", bytes as f64 / TB as f64)
    } else if bytes >= GB {
        format!("{:.1} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes as f64 / KB as f64)
    } else {
        format!("{bytes} B")
    }
}

/// Truncate a string to at most `max_chars` characters, appending `…` if truncated.
pub(crate) fn truncate(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        s.to_owned()
    } else {
        let truncated: String = chars[..max_chars.saturating_sub(1)].iter().collect();
        format!("{truncated}…")
    }
}

/// Get a string field from a JSON Value, returning `"—"` when absent.
pub(crate) fn str_field<'a>(v: &'a serde_json::Value, key: &str) -> &'a str {
    v.get(key).and_then(|f| f.as_str()).unwrap_or("—")
}

/// Lines naming the servers that didn't answer, from a fan-out result's
/// `errors` map (`host` -> message). Empty when every server answered.
pub(crate) fn host_error_lines(data: &serde_json::Value) -> Vec<String> {
    data.get("errors")
        .and_then(serde_json::Value::as_object)
        .map(|errors| {
            errors
                .iter()
                .map(|(host, error)| format!("✗ {host}: {}", error.as_str().unwrap_or("no answer")))
                .collect()
        })
        .unwrap_or_default()
}
