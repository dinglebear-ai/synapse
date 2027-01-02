//! The MCP filesystems extension (`io.modelcontextprotocol/resource-operations`),
//! for looking only: the wire format of [`crate::scout_service::files`].
//!
//! It is a draft:
//! <https://github.com/modelcontextprotocol/experimental-ext-filesystems/blob/386ba00c1dc25e6f94753a237e430b16381ac086/docs/proposals/resource-operations.md>

use base64::Engine as _;
use rmcp::ErrorData;
use rmcp::model::{
    Annotations, CacheScope, ErrorCode, JsonObject, ListResourcesResult, MetaObject, Resource,
    ResourceContents, ServerCapabilities,
};
use serde_json::{Value, json};

use crate::scout_service::files::{Content, Entry, FileError, Folder, ROOT};
use crate::server::AppState;

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;

const EXTENSION_KEY: &str = "io.modelcontextprotocol/resource-operations";
const SKILLS_KEY: &str = "io.modelcontextprotocol/skills";
const REVISION_META: &str = "io.modelcontextprotocol/resource-revision";
/// A sentence for the person who looks at a folder, such as what isn't shown.
const NOTE_META: &str = "ai.dinglebear/note";
/// What a folder stands for, when that is more than a folder: `server`.
const KIND_META: &str = "ai.dinglebear/kind";
const FOLDER_TYPE: &str = "inode/directory";
/// Provisional code of the draft.
const NOT_SUPPORTED: ErrorCode = ErrorCode(-32011);

pub(super) const STAT: &str = "resources/stat";

/// Whether `uri` is one of a file or folder on a server.
pub(super) fn owns(uri: &str) -> bool {
    uri.strip_prefix(ROOT)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// What Synapse tells a client that it can do.
pub(super) fn announce(capabilities: &mut ServerCapabilities) {
    let extensions = capabilities.extensions.get_or_insert_default();
    extensions.insert(
        EXTENSION_KEY.to_owned(),
        JsonObject::from_iter([("directoryRead".to_owned(), true.into())]),
    );
    extensions.remove(SKILLS_KEY);
}

/// Let the SDK hand over `resources/directory/read`. It knows the method from
/// Skills alone and refuses it unless the server says that it has Skills.
/// Synapse has none, so this must never reach a client: see [`announce`].
pub(super) fn open_directory_read(capabilities: &mut ServerCapabilities) {
    let extensions = capabilities.extensions.get_or_insert_default();
    extensions.insert(
        SKILLS_KEY.to_owned(),
        JsonObject::from_iter([("directoryRead".to_owned(), true.into())]),
    );
}

/// Where a client starts.
pub(super) fn root_resource() -> Resource {
    Resource::new(ROOT, "files")
        .with_title("Files on your servers")
        .with_description(
            "The folders of your servers that Synapse may read, to look at with resources/directory/read",
        )
        .with_mime_type(FOLDER_TYPE)
}

pub(super) async fn list(
    state: &AppState,
    uri: &str,
    cursor: Option<&str>,
) -> Result<ListResourcesResult, ErrorData> {
    let listed = state.service.scout().files().list(uri, cursor).await;
    let Folder {
        entries,
        left_out,
        next,
    } = listed.map_err(|error| wire_error(uri, error))?;
    let mut result =
        ListResourcesResult::with_all_items(entries.iter().map(resource).collect::<Vec<_>>())
            .with_ttl_ms(0)
            .with_cache_scope(CacheScope::Private);
    result.next_cursor = next;
    if let Some(note) = left_out.note() {
        result.meta = Some(meta(NOTE_META, note));
    }
    Ok(result)
}

pub(super) async fn stat(state: &AppState, uri: &str) -> Result<Value, ErrorData> {
    let found = state.service.scout().files().stat(uri).await;
    let (entry, revision) = found.map_err(|error| wire_error(uri, error))?;
    Ok(json!({
        "resource": resource(&entry),
        "revision": revision,
        "ttlMs": 0,
        "cacheScope": "private",
    }))
}

pub(super) async fn read(state: &AppState, uri: &str) -> Result<ResourceContents, ErrorData> {
    let content = state.service.scout().files().read(uri).await;
    content
        .map(contents)
        .map_err(|error| wire_error(uri, error))
}

/// `resources/write` and `resources/delete`, which a server with this extension
/// has to answer.
pub(super) fn read_only(uri: &str) -> ErrorData {
    wire_error(
        uri,
        FileError::Refused("Synapse only shows files and doesn't change them this way".into()),
    )
}

fn meta(key: &str, value: String) -> MetaObject {
    MetaObject(JsonObject::from_iter([(key.to_owned(), value.into())]))
}

fn resource(entry: &Entry) -> Resource {
    let mut resource = Resource::new(&entry.uri, &entry.name);
    let Some(file) = &entry.file else {
        if is_server(&entry.uri) {
            resource.meta = Some(meta(KIND_META, "server".into()));
        }
        return resource.with_mime_type(FOLDER_TYPE);
    };
    resource.mime_type = type_of(&entry.name).map(str::to_owned);
    resource.size = Some(file.size);
    resource.meta = Some(meta(REVISION_META, file.revision.clone()));
    if let Ok(at) = jiff::Timestamp::from_nanosecond(file.modified.into()) {
        let mut annotations = Annotations::default();
        annotations.last_modified = Some(at.to_string());
        resource.annotations = Some(annotations);
    }
    resource
}

/// Whether a folder stands for a whole server.
fn is_server(uri: &str) -> bool {
    uri.strip_prefix(ROOT)
        .and_then(|rest| rest.strip_prefix('/'))
        .is_some_and(|name| !name.is_empty() && !name.contains('/'))
}

/// Gateways such as Labby take answers of up to 10 MiB. This leaves some room.
const MAX_TEXT_BYTES: usize = 9 * 1024 * 1024 + 512 * 1024;

/// How long `text` is in JSON, where a control character takes six bytes.
fn length_in_json(text: &str) -> usize {
    let more = text.bytes().map(|byte| match byte {
        b'"' | b'\\' | b'\n' | b'\r' | b'\t' | 0x08 | 0x0c => 1,
        0..0x20 => 5,
        _ => 0,
    });
    text.len() + more.sum::<usize>()
}

/// Text as text, and everything else in base64, as is text that grows too much.
fn contents(Content { entry, bytes }: Content) -> ResourceContents {
    let known = type_of(&entry.name);
    let text = match String::from_utf8(bytes) {
        Ok(text) if !text.contains('\0') && length_in_json(&text) <= MAX_TEXT_BYTES => Ok(text),
        Ok(text) => Err(text.into_bytes()),
        Err(error) => Err(error.into_bytes()),
    };
    let (contents, other) = match text {
        Ok(text) => (ResourceContents::text(text, entry.uri), "text/plain"),
        Err(bytes) => (
            ResourceContents::blob(
                base64::engine::general_purpose::STANDARD.encode(bytes),
                entry.uri,
            ),
            "application/octet-stream",
        ),
    };
    let contents = contents.with_mime_type(known.unwrap_or(other));
    match entry.file {
        Some(file) => contents.with_meta(meta(REVISION_META, file.revision)),
        None => contents,
    }
}

/// What a file is by its name, where that is certain.
fn type_of(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "dockerfile" | "makefile" | "justfile" | "caddyfile" | "license" | "readme"
    ) {
        return Some("text/plain");
    }
    let (_, end) = lower.rsplit_once('.')?;
    Some(match end {
        "txt" | "log" | "conf" | "cfg" | "cnf" | "ini" | "properties" | "service" | "timer"
        | "socket" | "mount" | "rules" | "list" | "repo" | "nfo" | "srt" | "diff" | "patch"
        | "rs" | "go" | "py" | "rb" | "php" | "pl" | "lua" | "c" | "h" | "cpp" | "java" | "ts"
        | "tsx" | "jsx" | "sql" | "ps1" | "bat" | "plg" | "page" => "text/plain",
        "md" | "markdown" => "text/markdown",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "json" => "application/json",
        "yml" | "yaml" => "application/yaml",
        "toml" => "application/toml",
        "xml" => "application/xml",
        "sh" | "bash" | "zsh" => "application/x-sh",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "gz" | "tgz" => "application/gzip",
        "tar" => "application/x-tar",
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "mp4" => "video/mp4",
        "mkv" => "video/x-matroska",
        _ => return None,
    })
}

fn wire_error(uri: &str, error: FileError) -> ErrorData {
    let with = |code, message: String, reason: &str| {
        ErrorData::new(code, message, Some(json!({ "reason": reason, "uri": uri })))
    };
    match error {
        FileError::NotFound => with(
            ErrorCode::INVALID_PARAMS,
            "there is nothing at this address that Synapse may show".into(),
            "notFound",
        ),
        FileError::InvalidUri => with(
            ErrorCode::INVALID_PARAMS,
            "this address doesn't fit what was asked for, such as a file's where a folder is needed"
                .into(),
            "invalidUri",
        ),
        FileError::InvalidCursor => {
            ErrorData::invalid_params("this cursor is not one from Synapse", None)
        }
        FileError::Refused(why) => with(NOT_SUPPORTED, why, "notSupported"),
        FileError::Failed(error) => ErrorData::internal_error(format!("{error:#}"), None),
    }
}
