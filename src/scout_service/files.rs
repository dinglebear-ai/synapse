//! The folders of `scoutReadRoots` as a tree of files to look at, for the MCP
//! filesystems extension. Nothing here changes a file.
//!
//! An address is `synapse://files/<server>/<path>`. Only what lies in an allowed
//! folder has one. What looks like a secret (see [`crate::secrets`]) is left out
//! of listings and refused by its address, and no symlink is followed, so an
//! address can't lead out of its folder.

use std::time::Duration;

use crate::host_config::HostRepository;
use crate::secrets::{has_private_key, is_secret_name, is_secret_path};
use crate::ssh::SshExecutor;
use crate::synapse::{HostConfig, browsable, browsable_roots};

mod address;
mod disk;
mod listing;

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;

pub(crate) use address::ROOT;
use address::{Address, uri_of};
use disk::{Kind, Seen};
use listing::page_of;
pub(crate) use listing::{Folder, LeftOut};

/// The largest file that is sent. Gateways such as Labby take answers of up to
/// 10 MiB, and a file that isn't text grows by a third on its way.
pub(crate) const MAX_FILE_BYTES: usize = 7 * 1024 * 1024;

/// How long a server may take to answer.
const DEADLINE: Duration = Duration::from_secs(30);

/// Folders of the system that hold no files of anybody, and can hold secrets.
const SYSTEM: &[&str] = &["dev", "proc", "sys"];

/// A file or a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub uri: String,
    pub name: String,
    /// None for a folder.
    pub file: Option<FileFacts>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileFacts {
    pub size: u64,
    /// When it last changed, in nanoseconds since 1970.
    pub modified: i64,
    /// Another one as soon as the file changes.
    pub revision: String,
}

#[derive(Debug)]
pub(crate) struct Content {
    pub entry: Entry,
    pub bytes: Vec<u8>,
}

/// Why there is no answer.
#[derive(Debug)]
pub(crate) enum FileError {
    /// It isn't there, or Synapse may not look there. The two read the same.
    NotFound,
    /// The address is wrong, or not one of a folder.
    InvalidUri,
    InvalidCursor,
    /// It is there, and this is why it isn't shown.
    Refused(String),
    Failed(anyhow::Error),
}

type Result<T> = std::result::Result<T, FileError>;

/// Where an address leads, once it is allowed.
struct Place {
    host: HostConfig,
    /// The allowed folder, and the way from there.
    root: String,
    relative: String,
    path: String,
}

pub(crate) struct Files<'a> {
    pub hosts: &'a dyn HostRepository,
    pub ssh: &'a dyn SshExecutor,
}

impl Files<'_> {
    /// What is in a folder: the servers, the allowed folders of one, or the
    /// files and folders in one of those.
    pub async fn list(&self, uri: &str, cursor: Option<&str>) -> Result<Folder> {
        match Address::parse(uri)? {
            Address::Servers => page_of(self.servers()?, cursor),
            Address::Server(name) => {
                let host = self.host(&name)?;
                let roots = browsable_roots(&host).into_iter();
                let entries = roots.map(|root| folder(&name, &root, root.clone()));
                page_of(
                    Folder {
                        entries: entries.collect(),
                        left_out: LeftOut {
                            roots: host
                                .scout_read_roots
                                .iter()
                                .filter(|it| browsable(it).is_none())
                                .count(),
                            ..LeftOut::default()
                        },
                        ..Folder::default()
                    },
                    cursor,
                )
            }
            Address::Path { server, path } => {
                let place = self.place(&server, path)?;
                let seen = self
                    .in_time(&place, disk::list(self.ssh, &place.host, &place))
                    .await?;
                page_of(shown(&place, seen), cursor)
            }
        }
    }

    /// A file or folder, and what changes as soon as it does.
    pub async fn stat(&self, uri: &str) -> Result<(Entry, String)> {
        match Address::parse(uri)? {
            Address::Servers => {
                let root = Entry {
                    uri: ROOT.into(),
                    name: "files".into(),
                    file: None,
                };
                let names = self.servers()?.entries.into_iter().map(|one| one.name);
                Ok((root, digest(names)))
            }
            Address::Server(name) => {
                let host = self.host(&name)?;
                Ok((server(&name), digest(browsable_roots(&host).into_iter())))
            }
            Address::Path { server, path } => {
                let place = self.place(&server, path)?;
                let seen = self
                    .in_time(&place, disk::stat(self.ssh, &place.host, &place))
                    .await?;
                entry(&place, &place.path, name_of(&place.path), &seen)
                    .map(|entry| (entry, seen.revision()))
                    .ok_or(FileError::NotFound)
            }
        }
    }

    pub async fn read(&self, uri: &str) -> Result<Content> {
        let Address::Path { server, path } = Address::parse(uri)? else {
            return Err(FileError::InvalidUri);
        };
        let place = self.place(&server, path)?;
        let (seen, bytes) = self
            .in_time(&place, disk::read(self.ssh, &place.host, &place))
            .await?;
        if has_private_key(&bytes) {
            return Err(FileError::Refused(
                "there is a private key in this file, so Synapse doesn't show it".into(),
            ));
        }
        let entry = entry(&place, &place.path, name_of(&place.path), &seen);
        Ok(Content {
            entry: entry.ok_or(FileError::NotFound)?,
            bytes,
        })
    }

    fn servers(&self) -> Result<Folder> {
        let hosts = self.hosts.load_hosts().map_err(FileError::Failed)?;
        let (open, mut closed): (Vec<_>, Vec<_>) = hosts
            .into_iter()
            .partition(|host| !browsable_roots(host).is_empty());
        // This computer, when nobody named it, is only news if nothing else is there.
        if !open.is_empty() {
            closed.retain(|host| *host != HostConfig::local());
        }
        Ok(Folder {
            entries: open.iter().map(|host| server(&host.name)).collect(),
            left_out: LeftOut {
                servers: closed.into_iter().map(|host| host.name).collect(),
                ..LeftOut::default()
            },
            ..Folder::default()
        })
    }

    /// A server with at least one allowed folder.
    fn host(&self, name: &str) -> Result<HostConfig> {
        let hosts = self.hosts.load_hosts().map_err(FileError::Failed)?;
        hosts
            .into_iter()
            .find(|host| host.name == name && !browsable_roots(host).is_empty())
            .ok_or(FileError::NotFound)
    }

    /// Nothing on the server is touched before this has allowed it.
    fn place(&self, server: &str, path: String) -> Result<Place> {
        let host = self.host(server)?;
        let (root, relative) = browsable_roots(&host)
            .into_iter()
            .filter_map(|root| {
                let rest = path.strip_prefix(root.trim_end_matches('/'))?;
                let inside = rest.is_empty() || rest.starts_with('/');
                inside.then(|| (rest.trim_start_matches('/').to_owned(), root))
            })
            .map(|(relative, root)| (root, relative))
            .max_by_key(|(root, _)| root.len())
            .ok_or(FileError::NotFound)?;
        if is_system(&path) {
            return Err(FileError::NotFound);
        }
        if is_secret_path(&path) {
            return Err(FileError::Refused(
                "this looks like a key or a password, so Synapse doesn't show it".into(),
            ));
        }
        Ok(Place {
            host,
            root,
            relative,
            path,
        })
    }

    async fn in_time<T>(&self, place: &Place, work: impl Future<Output = Result<T>>) -> Result<T> {
        tokio::time::timeout(DEADLINE, work).await.map_err(|_| {
            FileError::Failed(anyhow::anyhow!(
                "{} took longer than {} seconds",
                place.host.name,
                DEADLINE.as_secs()
            ))
        })?
        .map_err(|error| match error {
            FileError::NotFound if place.relative.is_empty() => FileError::Refused(format!(
                "{} isn't there, or it is a link. Synapse's setting scoutReadRoots needs the folder's real path",
                place.path
            )),
            other => other,
        })
    }
}

fn digest(names: impl Iterator<Item = String>) -> String {
    use std::hash::{DefaultHasher, Hash as _, Hasher as _};
    let mut hasher = DefaultHasher::new();
    names.for_each(|name| name.hash(&mut hasher));
    format!("{:x}", hasher.finish())
}

fn is_system(path: &str) -> bool {
    path.split('/')
        .find(|part| !part.is_empty())
        .is_some_and(|first| SYSTEM.contains(&first))
}

fn name_of(path: &str) -> &str {
    match path.rsplit('/').next() {
        Some(name) if !name.is_empty() => name,
        _ => path,
    }
}

fn server(name: &str) -> Entry {
    Entry {
        uri: uri_of(name, ""),
        name: name.to_owned(),
        file: None,
    }
}

fn folder(server: &str, path: &str, name: String) -> Entry {
    Entry {
        uri: uri_of(server, path),
        name,
        file: None,
    }
}

/// What was seen at `path` as an entry. None: neither a file nor a folder.
fn entry(place: &Place, path: &str, name: &str, seen: &Seen) -> Option<Entry> {
    let file = match seen.kind {
        Kind::Folder => None,
        Kind::File => Some(FileFacts {
            size: seen.size,
            modified: seen.modified,
            revision: seen.revision(),
        }),
        Kind::Link | Kind::Other => return None,
    };
    Some(Entry {
        uri: uri_of(&place.host.name, path),
        name: name.to_owned(),
        file,
    })
}

/// A listing without what isn't shown, which is counted.
fn shown(place: &Place, seen: disk::Listing) -> Folder {
    let mut left_out = LeftOut {
        rest: seen.truncated,
        ..LeftOut::default()
    };
    let mut entries = Vec::with_capacity(seen.entries.len());
    for (name, one) in seen.entries {
        let path = format!("{}/{name}", place.path.trim_end_matches('/'));
        if is_system(&path) {
            left_out.others += 1;
        } else if is_secret_name(&name) {
            left_out.secrets += 1;
        } else if one.kind == Kind::Link {
            left_out.links += 1;
        } else if name.chars().any(char::is_control) {
            left_out.others += 1;
        } else {
            match entry(place, &path, &name, &one) {
                Some(entry) => entries.push(entry),
                None => left_out.others += 1,
            }
        }
    }
    left_out.others += seen.unnamed;
    Folder {
        entries,
        left_out,
        next: None,
    }
}
