//! `synapse://files/<server>/<path>`, with every part percent-encoded.

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};

use super::FileError;

/// The folder that has the servers in it.
pub(crate) const ROOT: &str = "synapse://files";

/// Longer than any path that a system takes.
const MAX_BYTES: usize = 16 * 1024;

/// Stands for `/` where that is an allowed folder, as it has no name.
const WHOLE: &str = "%2F";

const ENCODED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Address {
    Servers,
    Server(String),
    Path {
        server: String,
        /// From `/`, without a `.` or `..` in it.
        path: String,
    },
}

impl Address {
    pub(super) fn parse(uri: &str) -> Result<Self, FileError> {
        let rest = uri
            .strip_prefix(ROOT)
            .filter(|rest| rest.is_empty() || rest.starts_with('/'))
            // A query or a fragment is no part of a file's address.
            .filter(|rest| uri.len() <= MAX_BYTES && !rest.contains(['?', '#']))
            .ok_or(FileError::InvalidUri)?;
        let rest = rest.strip_prefix('/').unwrap_or(rest);
        let rest = rest.strip_suffix('/').unwrap_or(rest);
        if rest.is_empty() {
            return Ok(Self::Servers);
        }
        let Some((server, path)) = rest.split_once('/') else {
            return Ok(Self::Server(part(rest)?));
        };
        let server = part(server)?;
        let path = if path == WHOLE {
            "/".to_owned()
        } else {
            let parts = path.split('/').map(part).collect::<Result<Vec<_>, _>>()?;
            format!("/{}", parts.join("/"))
        };
        Ok(Self::Path { server, path })
    }
}

/// One part of the address as it is called on the server. What would mean
/// another place there is no name.
fn part(encoded: &str) -> Result<String, FileError> {
    let name = percent_decode_str(encoded)
        .decode_utf8()
        .map_err(|_| FileError::InvalidUri)?;
    if matches!(name.as_ref(), "" | "." | "..") || name.contains(['/', '\0']) {
        return Err(FileError::InvalidUri);
    }
    Ok(name.into_owned())
}

/// The address of `path` on `server`. An empty path is the server itself.
pub(super) fn uri_of(server: &str, path: &str) -> String {
    let mut uri = format!("{ROOT}/{}", utf8_percent_encode(server, ENCODED));
    for part in path.split('/').filter(|part| !part.is_empty()) {
        uri.push('/');
        uri.extend(utf8_percent_encode(part, ENCODED));
    }
    if path == "/" {
        uri.push('/');
        uri.push_str(WHOLE);
    }
    uri
}
