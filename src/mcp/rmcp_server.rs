//! `SynapseRmcpServer` — the `ServerHandler` implementation.
//!
//! This is the adapter between the rmcp crate and your application. It:
//!   - Advertises tools, resources, and prompts to MCP clients
//!   - Enforces auth scopes on every call
//!   - Delegates business logic to `tools.rs` → `app.rs` → `synapse.rs`
//!
//! **Template**: rename `SynapseRmcpServer`. Update action metadata in
//! `src/actions.rs` to keep schemas, scope rules, and dispatch in sync.

use std::{borrow::Cow, sync::Arc, time::Instant};

use lab_auth::AuthContext;
use rmcp::{
    ErrorData, RoleServer, ServerHandler,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, CustomRequest, CustomResult,
        DiscoverResult, GetPromptRequestParams, GetPromptResponse, Implementation,
        InitializeRequestParams, InitializeResult, ListPromptsResult, ListResourcesResult,
        ListToolsResult, PaginatedRequestParams, ReadResourceDirectoryRequestParams,
        ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult, ServerCapabilities,
        ServerConfig, Tool,
    },
    service::{Peer, RequestContext},
};
use serde_json::{Map, Value};

use crate::actions::{SynapseAction, required_scope_for_parsed_action};

use crate::server::{AppState, AuthPolicy};

use super::{
    atomic, files, prompts, resources,
    response::{
        render_mcp_tool_output, tool_error_result, tool_result_from_text,
        validate_response_format_arg,
    },
    tools::execute_tool,
};

#[cfg(test)]
use super::response::tool_result_from_json;

// ── server ────────────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct SynapseRmcpServer {
    state: AppState,
}

pub fn rmcp_server(state: AppState) -> SynapseRmcpServer {
    SynapseRmcpServer { state }
}

impl ServerHandler for SynapseRmcpServer {
    // ── tools ─────────────────────────────────────────────────────────────────

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        require_auth_context(&self.state, &context)?;
        let tools = rmcp_tool_definitions();
        tracing::debug!(tool_count = tools.len(), "MCP tools listed");
        Ok(ListToolsResult {
            tools,
            ..Default::default()
        })
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let tool_name = request.name.to_string();
        let mut arguments = request
            .arguments
            .map(Value::Object)
            .unwrap_or_else(|| Value::Object(Map::new()));
        let activity_action = activity_action_name(&tool_name, &arguments);

        let auth = match require_auth_context(&self.state, &context) {
            Ok(auth) => auth,
            Err(error) => {
                self.state
                    .activity
                    .record("mcp", &activity_action, false, Some("forbidden"));
                return Err(error);
            }
        };
        let tool_name = atomic::bind(&tool_name, &mut arguments)
            .map_err(|message| {
                self.state
                    .activity
                    .record("mcp", &activity_action, false, Some("invalid request"));
                ErrorData::invalid_params(message, None)
            })?
            .to_owned();
        let activity_action = activity_action_name(&tool_name, &arguments);

        // Extract action before scope check so a missing action returns the
        // more useful "action is required" validation error, not DENY_SCOPE.
        let action_opt: Option<String> = arguments
            .get("action")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);

        let parsed_action = if action_opt.is_some() {
            match parse_mcp_action(&tool_name, &arguments) {
                Ok(action) => Some(action),
                Err(error) if auth.is_some() => {
                    self.state.activity.record(
                        "mcp",
                        &activity_action,
                        false,
                        Some("invalid request"),
                    );
                    return Err(error);
                }
                Err(_) => {
                    self.state.activity.record(
                        "mcp",
                        &activity_action,
                        false,
                        Some("invalid request"),
                    );
                    return Err(ErrorData::invalid_request("invalid request", None));
                }
            }
        } else {
            None
        };

        // SECURITY FIX: Before auth succeeds, return generic error for both unknown
        // actions and missing scopes. This prevents unauthenticated probes from
        // enumerating valid action names.
        if let Some(auth_ctx) = auth {
            // Authenticated: safe to return specific errors
            if let Some(parsed_action) = parsed_action.as_ref()
                && let Some(required_scope) = required_scope_for_parsed_action(parsed_action)
                && let Err(error) = check_scope(auth_ctx, required_scope, parsed_action.name())
            {
                self.state
                    .activity
                    .record("mcp", &activity_action, false, Some("forbidden"));
                return Err(error);
            }
        } else {
            // Unauthenticated local/trusted-gateway mode: still validate action
            // but don't leak information before scope check
            if let Some(parsed_action) = parsed_action.as_ref()
                && let Some(required_scope) = required_scope_for_parsed_action(parsed_action)
                && required_scope != crate::actions::READ_SCOPE
                && required_scope != crate::actions::WRITE_SCOPE
            {
                self.state
                    .activity
                    .record("mcp", &activity_action, false, Some("invalid request"));
                return Err(ErrorData::invalid_request("invalid request", None));
            }
        }

        let action: String = action_opt.unwrap_or_default();
        if let Err(error) = validate_response_format_arg(&arguments) {
            self.state
                .activity
                .record("mcp", &activity_action, false, Some("invalid request"));
            return Err(error);
        }

        // Clone the peer so we can pass it to the tool dispatcher.
        // The peer is needed for elicitation (asking the client for user input).
        let peer: Peer<RoleServer> = context.peer.clone();

        let started = Instant::now();
        tracing::info!(tool = %tool_name, action = %action, "MCP tool execution started");

        let render_args = arguments.clone();
        let outcome: Result<CallToolResult, ErrorData> =
            match execute_tool(&self.state, &tool_name, arguments, &peer).await {
                Ok(result) => {
                    tracing::info!(
                        tool = %tool_name,
                        elapsed_ms = started.elapsed().as_millis(),
                        "MCP tool execution completed"
                    );
                    let text = match render_mcp_tool_output(&tool_name, &render_args, &result) {
                        Ok(text) => text,
                        Err(error) => {
                            self.state.activity.record(
                                "mcp",
                                &activity_action,
                                false,
                                Some("execution failed"),
                            );
                            return Err(ErrorData::internal_error(
                                format!("render error: {error}"),
                                None,
                            ));
                        }
                    };
                    let result = tool_result_from_text(text);
                    self.state
                        .activity
                        .record("mcp", &activity_action, result.is_ok(), None);
                    result
                }
                Err(error) if crate::actions::is_confirmation_denied(&error) => {
                    self.state.activity.record(
                        "mcp",
                        &activity_action,
                        false,
                        Some("confirmation denied"),
                    );
                    tracing::warn!(
                        tool = %tool_name,
                        elapsed_ms = started.elapsed().as_millis(),
                        "MCP tool destructive op not confirmed"
                    );
                    Err(ErrorData::invalid_request(error.to_string(), None))
                }
                Err(error) if crate::actions::is_validation_error(&error) => {
                    self.state.activity.record(
                        "mcp",
                        &activity_action,
                        false,
                        Some(&error.to_string()),
                    );
                    tracing::warn!(
                        tool = %tool_name,
                        elapsed_ms = started.elapsed().as_millis(),
                        "MCP tool rejected invalid params"
                    );
                    Err(ErrorData::invalid_params(error.to_string(), None))
                }
                Err(error) => {
                    // With its causes: the outermost message alone often names
                    // only the step that failed.
                    let message = format!("{error:#}");
                    self.state
                        .activity
                        .record("mcp", &activity_action, false, Some(&message));
                    tracing::error!(
                        tool = %tool_name,
                        elapsed_ms = started.elapsed().as_millis(),
                        error = %message,
                        "MCP tool execution failed"
                    );
                    Ok(tool_error_result(&activity_action, &message))
                }
            };
        outcome.map(Into::into)
    }

    // ── resources ─────────────────────────────────────────────────────────────

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        require_auth_context(&self.state, &context)?;
        Ok(ListResourcesResult {
            resources: resources::all_resources(),
            ..Default::default()
        })
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        let auth = require_auth_context(&self.state, &context)?;
        if resources::requires_read_scope(&request.uri)
            && let Some(auth) = auth
        {
            check_scope(auth, crate::actions::READ_SCOPE, &request.uri)?;
        }
        if files::owns(&request.uri) {
            let contents = files::read(&self.state, &request.uri).await;
            self.note_files("files.read", &request.uri, contents.as_ref().err());
            return Ok(ReadResourceResult::new(vec![contents?]).into());
        }
        let contents = resources::read_resource(&request.uri, &self.state)
            .await
            .map_err(|e| {
                if e.to_string().contains("unknown resource") {
                    ErrorData::invalid_params(e.to_string(), None)
                } else {
                    ErrorData::internal_error(format!("resource read failed: {e}"), None)
                }
            })?;
        Ok(ReadResourceResult::new(vec![contents]).into())
    }

    // ── files on servers ──────────────────────────────────────────────────────

    async fn read_resource_directory(
        &self,
        request: ReadResourceDirectoryRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        self.require_files_scope(&context)?;
        let listed = files::list(&self.state, &request.uri, request.cursor.as_deref()).await;
        self.note_files("files.list", &request.uri, listed.as_ref().err());
        listed
    }

    async fn on_custom_request(
        &self,
        request: CustomRequest,
        context: RequestContext<RoleServer>,
    ) -> Result<CustomResult, ErrorData> {
        let method = request.method.as_str();
        if !matches!(method, files::STAT | "resources/write" | "resources/delete") {
            return Err(ErrorData::new(
                rmcp::model::ErrorCode::METHOD_NOT_FOUND,
                method.to_owned(),
                None,
            ));
        }
        self.require_files_scope(&context)?;
        let uri = request
            .params
            .as_ref()
            .and_then(|params| params.get("uri"))
            .and_then(Value::as_str)
            .ok_or_else(|| ErrorData::invalid_params("uri is required", None))?;
        if method != files::STAT {
            return Err(files::read_only(uri));
        }
        let found = files::stat(&self.state, uri).await;
        self.note_files("files.stat", uri, found.as_ref().err());
        found.map(CustomResult::new)
    }

    // ── prompts ───────────────────────────────────────────────────────────────

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        require_auth_context(&self.state, &context)?;
        Ok(prompts::list_prompts())
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, ErrorData> {
        require_auth_context(&self.state, &context)?;
        prompts::get_prompt(request)
            .map(Into::into)
            .map_err(|e| ErrorData::invalid_params(e.to_string(), None))
    }

    // ── server info ───────────────────────────────────────────────────────────

    /// What the SDK checks requests against, which is wider than what clients
    /// are told: see [`files::open_directory_read`].
    fn get_info(&self) -> ServerConfig {
        let mut info = ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .enable_prompts()
                .build(),
        )
        .with_server_info(
            Implementation::new(
                self.state.config.server_name.clone(),
                env!("CARGO_PKG_VERSION"),
            )
            .with_icons(super::icons::server_icons()),
        );
        files::open_directory_read(&mut info.capabilities);
        info
    }

    async fn initialize(
        &self,
        request: InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, ErrorData> {
        context.peer.set_peer_info(request.clone());
        let mut result = self.negotiate_initialize(&request)?;
        files::announce(&mut result.capabilities);
        Ok(result)
    }

    async fn discover(
        &self,
        _context: RequestContext<RoleServer>,
    ) -> Result<DiscoverResult, ErrorData> {
        let mut info = self.get_info();
        files::announce(&mut info.capabilities);
        Ok(DiscoverResult::from_server_info(
            self.supported_protocol_versions().into_owned(),
            info,
        ))
    }
}

impl SynapseRmcpServer {
    fn require_files_scope(&self, context: &RequestContext<RoleServer>) -> Result<(), ErrorData> {
        match require_auth_context(&self.state, context)? {
            Some(auth) => check_scope(auth, crate::actions::READ_SCOPE, "files"),
            None => Ok(()),
        }
    }

    /// Keep track of who looked at what.
    fn note_files(&self, action: &str, uri: &str, error: Option<&ErrorData>) {
        let why = error.map(|error| error.message.as_ref());
        self.state
            .activity
            .record("mcp", action, error.is_none(), why);
        tracing::info!(action, uri, error = why, "file on a server asked for");
    }
}

// ── tool definition conversion ────────────────────────────────────────────────

fn rmcp_tool_definitions() -> Vec<Tool> {
    atomic::catalog()
        .iter()
        .map(|op| {
            Tool::new_with_raw(
                Cow::Owned(op.name.clone()),
                Some(Cow::Owned(op.description.clone())),
                Arc::new(op.schema.clone()),
            )
            .with_icons(super::icons::tool_icons(&op.name))
            .with_annotations(
                rmcp::model::ToolAnnotations::new()
                    .read_only(op.read_only())
                    .destructive(op.spec.destructive)
                    .idempotent(false)
                    .open_world(true),
            )
        })
        .collect()
}

#[cfg(test)]
fn reject_unknown_action_before_scope(action: &str) -> Result<(), ErrorData> {
    if crate::actions::is_known_action(action) {
        return Ok(());
    }
    Err(ErrorData::invalid_params(
        crate::actions::ValidationError::UnknownAction {
            action: action.to_owned(),
        }
        .to_string(),
        None,
    ))
}

fn parse_mcp_action(tool_name: &str, arguments: &Value) -> Result<SynapseAction, ErrorData> {
    match tool_name {
        "flux" => SynapseAction::from_flux_args(arguments),
        "scout" => SynapseAction::from_scout_args(arguments),
        _ => unreachable!("tool name validated before parse_mcp_action"),
    }
    .map_err(|error| ErrorData::invalid_params(error.to_string(), None))
}

fn activity_action_name(tool_name: &str, arguments: &Value) -> String {
    let action = arguments
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    match arguments.get("subaction").and_then(Value::as_str) {
        Some(subaction) => format!("{tool_name}.{action}.{subaction}"),
        None => format!("{tool_name}.{action}"),
    }
}

// ── auth helpers ──────────────────────────────────────────────────────────────

fn require_auth_context<'a>(
    state: &AppState,
    ctx: &'a RequestContext<RoleServer>,
) -> Result<Option<&'a AuthContext>, ErrorData> {
    match &state.auth_policy {
        AuthPolicy::LoopbackDev | AuthPolicy::TrustedGatewayUnscoped => Ok(None),
        AuthPolicy::Mounted { .. } => {
            let parts = ctx
                .extensions
                .get::<axum::http::request::Parts>()
                .ok_or_else(|| {
                    tracing::error!(
                        "rmcp HTTP Parts extension absent — middleware ordering may be broken"
                    );
                    ErrorData::invalid_request("forbidden: missing http context", None)
                })?;
            let auth = parts.extensions.get::<AuthContext>().ok_or_else(|| {
                tracing::warn!("AuthContext absent — AuthLayer may not be mounted");
                ErrorData::invalid_request("forbidden: missing auth context", None)
            })?;
            Ok(Some(auth))
        }
    }
}

fn check_scope(auth: &AuthContext, required_scope: &str, action: &str) -> Result<(), ErrorData> {
    if scope_satisfied(&auth.scopes, required_scope) {
        return Ok(());
    }
    tracing::warn!(
        subject = %auth.sub,
        action = %action,
        required_scope = %required_scope,
        "MCP tool denied: insufficient scope"
    );
    Err(ErrorData::invalid_request(
        format!("forbidden: requires scope: {required_scope}"),
        None,
    ))
}

fn scope_satisfied(token_scopes: &[String], required: &str) -> bool {
    crate::actions::scopes_satisfy(token_scopes, required)
}

#[cfg(test)]
#[path = "rmcp_server_tests.rs"]
mod tests;
