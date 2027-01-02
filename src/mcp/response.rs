//! MCP tool response rendering and argument validation helpers.

use rmcp::{
    ErrorData,
    model::{CallToolResult, ContentBlock},
};
use serde_json::Value;

use crate::token_limit;

#[cfg(test)]
pub(super) fn tool_result_from_json(value: Value) -> Result<CallToolResult, ErrorData> {
    // Compact JSON (not pretty) recovers ~30-40% of the 40 KB token budget.
    let text = serde_json::to_string(&value)
        .map_err(|e| ErrorData::internal_error(format!("serialization error: {e}"), None))?;
    let text = token_limit::truncate_if_needed(&text);
    Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
}

pub(super) fn tool_result_from_text(text: String) -> Result<CallToolResult, ErrorData> {
    let text = token_limit::truncate_if_needed(&text);
    Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
}

/// Return the named operation's existing service value as structured content,
/// keeping text compatibility when both copies fit the response budget.
pub(super) fn typed_tool_result(text: String, value: Value) -> Result<CallToolResult, ErrorData> {
    let mut result = CallToolResult::success(vec![ContentBlock::text(
        token_limit::truncate_if_needed(&text),
    )]);
    result.structured_content = Some(serde_json::json!({"result":value,"truncated":false}));
    let fits = |result: &CallToolResult| {
        serde_json::to_vec(result)
            .is_ok_and(|encoded| encoded.len() <= token_limit::MAX_RESPONSE_BYTES)
    };
    if fits(&result) {
        return Ok(result);
    }
    result.content = vec![ContentBlock::text("See structuredContent for the result.")];
    if fits(&result) {
        return Ok(result);
    }
    let notice = "The operation completed but the result exceeds the response size limit. Narrow a read query; do not repeat a write just to retrieve its output.";
    result.structured_content = Some(serde_json::json!({"truncated":true,"notice":notice}));
    result.content = vec![
        ContentBlock::text(token_limit::truncate_if_needed(&text)),
        ContentBlock::text(notice),
    ];
    if !fits(&result) {
        result.content = vec![ContentBlock::text(notice)];
    }
    Ok(result)
}

pub(super) fn tool_error_result(action: &str, error: &str) -> CallToolResult {
    let payload = serde_json::json!({
        "error": {
            "kind": "execution_error",
            "action": action,
            "message": error,
            "retryable": false,
        }
    });
    let serialized = payload.to_string();
    let text = token_limit::truncate_if_needed(&serialized);
    let mut result = CallToolResult::error(vec![ContentBlock::text(text)]);
    result.structured_content = Some(payload);
    result
}

pub(super) fn render_mcp_tool_output(
    tool_name: &str,
    args: &Value,
    value: &Value,
) -> Result<String, String> {
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let subaction = args.get("subaction").and_then(Value::as_str);
    let response_format = if action == "help" {
        args.get("format").and_then(Value::as_str)
    } else {
        args.get("response_format").and_then(Value::as_str)
    };
    crate::formatters::render_action_output(tool_name, action, subaction, response_format, value)
}

pub(super) fn validate_response_format_arg(args: &Value) -> Result<(), ErrorData> {
    let Some(value) = args.get("response_format").and_then(Value::as_str) else {
        return Ok(());
    };
    crate::formatters::ResponseFormat::parse(Some(value))
        .map(|_| ())
        .map_err(|e| ErrorData::invalid_params(e, None))
}
