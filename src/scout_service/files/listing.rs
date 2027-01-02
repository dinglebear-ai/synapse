//! One page of a folder, and a sentence about what isn't in it.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};

use super::{Entry, FileError, Result};

/// How many entries one answer has.
pub(super) const PAGE: usize = 500;

/// How many servers the sentence names.
const NAMED: usize = 10;

#[derive(Debug, Default)]
pub(crate) struct Folder {
    pub entries: Vec<Entry>,
    pub left_out: LeftOut,
    /// Where the next page starts.
    pub next: Option<String>,
}

/// What is there and isn't shown.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct LeftOut {
    pub secrets: usize,
    pub links: usize,
    /// Pipes, devices, and names that can't be written.
    pub others: usize,
    /// Allowed folders that look like secrets or have no full path.
    pub roots: usize,
    /// Servers where no folder is allowed.
    pub servers: Vec<String>,
    /// The folder has more than Synapse looks at.
    pub rest: bool,
}

impl LeftOut {
    /// For the person who looks at the folder. None: everything is shown.
    pub fn note(&self) -> Option<String> {
        let count = |number: usize, one: &str, many: &str| match number {
            0 => None,
            1 => Some(format!("1 {one}")),
            number => Some(format!("{number} {many}")),
        };
        let things: Vec<String> = [
            count(
                self.secrets,
                "item that looks like a key or password",
                "items that look like keys or passwords",
            ),
            count(
                self.roots,
                "folder of scoutReadRoots, which looks like a key or password or isn't a full path",
                "folders of scoutReadRoots, which look like keys or passwords or aren't full paths",
            ),
            count(self.links, "link to another place", "links to other places"),
            count(self.others, "special file", "special files"),
        ]
        .into_iter()
        .flatten()
        .collect();
        let mut sentences = Vec::new();
        if let Some((last, others)) = things.split_last() {
            let list = if others.is_empty() {
                last.clone()
            } else {
                format!("{} and {last}", others.join(", "))
            };
            sentences.push(format!("Not shown: {list}."));
        }
        if !self.servers.is_empty() {
            let mut names = self.servers[..self.servers.len().min(NAMED)].join(", ");
            if self.servers.len() > NAMED {
                names.push_str(&format!(" and {} more", self.servers.len() - NAMED));
            }
            sentences.push(format!(
                "No folder is allowed yet on {names}. Synapse's setting scoutReadRoots lists the allowed folders."
            ));
        }
        if self.rest {
            sentences.push("This folder has too many files to show them all.".to_owned());
        }
        (!sentences.is_empty()).then(|| sentences.join(" "))
    }
}

/// Folders before files, then by name whatever its case. The name as it is comes
/// last, so that no two are equal.
#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub(super) struct Order(bool, String, String);

pub(super) fn order(entry: &Entry) -> Order {
    Order(
        entry.file.is_some(),
        entry.name.to_lowercase(),
        entry.name.clone(),
    )
}

/// The page of `folder` after `cursor`, which names the last entry before it. So
/// a file that comes or goes meanwhile moves no other one to a second page.
pub(super) fn page_of(mut folder: Folder, cursor: Option<&str>) -> Result<Folder> {
    folder.entries.sort_by_cached_key(order);
    if let Some(cursor) = cursor {
        let last: Order = URL_SAFE_NO_PAD
            .decode(cursor)
            .ok()
            .and_then(|json| serde_json::from_slice(&json).ok())
            .ok_or(FileError::InvalidCursor)?;
        folder.entries.retain(|entry| order(entry) > last);
    }
    if folder.entries.len() > PAGE {
        folder.entries.truncate(PAGE);
        let last = folder.entries.last().map(order);
        let json = serde_json::to_vec(&last).map_err(|error| FileError::Failed(error.into()))?;
        folder.next = Some(URL_SAFE_NO_PAD.encode(json));
    }
    Ok(folder)
}
