//! Looking at one folder or file, on this computer or over SSH. Both ways open
//! every part of the path from the allowed folder on without following a
//! symlink, and open nothing but folders and regular files.

use std::time::Duration;

use serde::Deserialize;
use tokio::sync::Semaphore;

use super::{FileError, MAX_FILE_BYTES, Place, Result};
use crate::ssh::SshExecutor;
use crate::synapse::HostConfig;

/// How much of a folder is looked at.
const MAX_ENTRIES: usize = 20_000;
/// The longest list that comes over SSH.
const MAX_LIST_BYTES: usize = 16 * 1024 * 1024;
/// How long the program on a server may run. The server also ends it by itself
/// then, which this can't do once the connection is gone.
const DEADLINE: Duration = Duration::from_secs(25);
/// How many folders and files of this computer are looked at at once. One on a
/// network disk that is gone can't be given up, so it must not take every thread.
static HERE: Semaphore = Semaphore::const_new(8);

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Kind {
    Folder,
    File,
    Link,
    Other,
}

/// What the system knows about a file or folder.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub(super) struct Seen {
    pub kind: Kind,
    pub size: u64,
    pub modified: i64,
    /// When anything about it last changed, which nobody can set back.
    changed: i64,
    inode: u64,
}

impl Seen {
    pub fn revision(&self) -> String {
        format!(
            "{:x}-{:x}-{:x}-{:x}",
            self.inode, self.size, self.modified, self.changed
        )
    }
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct Listing {
    pub entries: Vec<(String, Seen)>,
    /// How many have a name that isn't text.
    pub unnamed: usize,
    /// There is more than was looked at.
    pub truncated: bool,
}

pub(super) async fn list(ssh: &dyn SshExecutor, host: &HostConfig, at: &Place) -> Result<Listing> {
    if host.is_local() {
        return here(at, local::list).await;
    }
    let limit = MAX_ENTRIES.to_string();
    let bytes = there(ssh, host, at, "list", &limit, MAX_LIST_BYTES).await?;
    answer(host, &bytes).map(|(listing, _)| listing)
}

pub(super) async fn stat(ssh: &dyn SshExecutor, host: &HostConfig, at: &Place) -> Result<Seen> {
    if host.is_local() {
        return here(at, local::stat).await;
    }
    let bytes = there(ssh, host, at, "stat", "0", MAX_LIST_BYTES).await?;
    answer(host, &bytes).map(|(seen, _)| seen)
}

pub(super) async fn read(
    ssh: &dyn SshExecutor,
    host: &HostConfig,
    at: &Place,
) -> Result<(Seen, Vec<u8>)> {
    let (seen, bytes): (Seen, Vec<u8>) = if host.is_local() {
        here(at, local::read).await?
    } else {
        let limit = (MAX_FILE_BYTES + 1).to_string();
        let most = MAX_FILE_BYTES + 1024;
        let sent = there(ssh, host, at, "read", &limit, most).await?;
        answer(host, &sent).map(|(seen, rest)| (seen, rest.to_vec()))?
    };
    // It can have grown since its size was asked for.
    if seen.size > MAX_FILE_BYTES as u64 || bytes.len() > MAX_FILE_BYTES {
        return Err(FileError::Refused(format!(
            "this file is larger than {} MB, the most that Synapse sends",
            MAX_FILE_BYTES / 1024 / 1024
        )));
    }
    Ok((seen, bytes))
}

async fn here<T: Send + 'static>(
    at: &Place,
    look: fn(&str, &str) -> std::result::Result<T, Trouble>,
) -> Result<T> {
    let (root, relative, name) = (at.root.clone(), at.relative.clone(), at.host.name.clone());
    let turn = HERE.acquire().await;
    let turn = turn.map_err(|error| FileError::Failed(error.into()))?;
    let look = move || {
        let _turn = turn;
        look(&root, &relative)
    };
    tokio::task::spawn_blocking(look)
        .await
        .map_err(|error| FileError::Failed(error.into()))?
        .map_err(|trouble| trouble.on(&name))
}

async fn there(
    ssh: &dyn SshExecutor,
    host: &HostConfig,
    at: &Place,
    what: &str,
    limit: &str,
    most: usize,
) -> Result<Vec<u8>> {
    // An argument of a program can't be empty on every system's shell.
    let relative = format!("./{}", at.relative);
    ssh.run_python(
        host,
        PROGRAM,
        &[what, &at.root, &relative, limit],
        most,
        DEADLINE,
    )
    .await
    .map_err(FileError::Failed)
}

/// The first line says what was seen, or why nothing was; a file's content
/// comes behind it.
fn answer<'a, T: serde::de::DeserializeOwned>(
    host: &HostConfig,
    bytes: &'a [u8],
) -> Result<(T, &'a [u8])> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Said<T> {
        Trouble { trouble: Trouble },
        Seen(T),
    }
    let end = bytes.iter().position(|byte| *byte == b'\n');
    let end =
        end.ok_or_else(|| FileError::Failed(anyhow::anyhow!("{} sent nothing", host.name)))?;
    match serde_json::from_slice(&bytes[..end]) {
        Ok(Said::Seen(seen)) => Ok((seen, &bytes[end + 1..])),
        Ok(Said::Trouble { trouble }) => Err(trouble.on(&host.name)),
        Err(error) => Err(FileError::Failed(
            anyhow::Error::from(error)
                .context(format!("the answer of {} can't be read", host.name)),
        )),
    }
}

/// Why a folder or file can't be looked at.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Trouble {
    Missing,
    /// It is a file where a folder was asked for, or the other way round.
    Kind,
    Denied,
    #[serde(untagged)]
    Other(String),
}

impl Trouble {
    fn on(self, host: &str) -> FileError {
        match self {
            Self::Missing => FileError::NotFound,
            Self::Kind => FileError::InvalidUri,
            Self::Denied => FileError::Refused(format!(
                "the user that Synapse has on {host} may not open this"
            )),
            Self::Other(why) => FileError::Failed(anyhow::anyhow!("{host}: {why}")),
        }
    }
}

/// Runs on the server. Its arguments are what to do, the allowed folder, the way
/// from there, and a limit.
pub(super) const PROGRAM: &str = r#"import errno, json, os, signal, stat, sys
signal.alarm(25)
what, root, rel, limit = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
# A folder on the way only has to let others through, not to be listed.
FOLDER = getattr(os, 'O_PATH', os.O_RDONLY) | os.O_DIRECTORY | os.O_NOFOLLOW
def say(it):
    sys.stdout.buffer.write(json.dumps(it, ensure_ascii=False).encode('utf-8') + b'\n')
def seen(it):
    mode = it.st_mode
    kind = 'folder' if stat.S_ISDIR(mode) else 'file' if stat.S_ISREG(mode) else 'link' if stat.S_ISLNK(mode) else 'other'
    return {'kind': kind, 'size': it.st_size, 'modified': it.st_mtime_ns, 'changed': it.st_ctime_ns, 'inode': it.st_ino}
def of_system(it):
    # What the kernel shows there, such as the settings of running programs.
    try:
        with open('/proc/self/mountinfo') as all:
            rows = [one.split() for one in all]
    except OSError:
        return False
    kinds = ('proc', 'sysfs', 'securityfs', 'debugfs', 'tracefs')
    return any('-' in row and row[row.index('-') + 1] in kinds and row[2] == '%d:%d' % (os.major(it.st_dev), os.minor(it.st_dev)) for row in rows)
def main():
    if sys.version_info < (3, 7):
        return say({'trouble': 'this needs Python 3.7 or later there'})
    parts = [it for it in (root + '/' + rel).split('/') if it not in ('', '.')]
    if '..' in parts:
        return say({'trouble': 'missing'})
    fd = os.open('/', FOLDER)
    for part in parts[:-1]:
        fd = os.open(part, FOLDER, dir_fd=fd)
    if parts:
        before = os.stat(parts[-1], dir_fd=fd, follow_symlinks=False)
        if not (stat.S_ISDIR(before.st_mode) or stat.S_ISREG(before.st_mode)):
            return say({'trouble': 'missing'})
        fd = os.open(parts[-1], os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_NOCTTY, dir_fd=fd)
    else:
        fd = os.open('/', os.O_RDONLY | os.O_DIRECTORY)
    it = os.fstat(fd)
    if of_system(it):
        return say({'trouble': 'missing'})
    if what == 'stat':
        if not (stat.S_ISDIR(it.st_mode) or stat.S_ISREG(it.st_mode)):
            return say({'trouble': 'missing'})
        return say(seen(it))
    if what == 'list':
        if not stat.S_ISDIR(it.st_mode):
            return say({'trouble': 'kind'})
        entries, unnamed, truncated = [], 0, False
        with os.scandir(fd) as all:
            for one in all:
                if len(entries) + unnamed >= limit:
                    truncated = True
                    break
                try:
                    one.name.encode('utf-8')
                    entries.append((one.name, seen(one.stat(follow_symlinks=False))))
                except UnicodeError:
                    unnamed += 1
                except OSError:
                    continue
        return say({'entries': entries, 'unnamed': unnamed, 'truncated': truncated})
    if not stat.S_ISREG(it.st_mode):
        return say({'trouble': 'kind'})
    # What was seen is only said once all of it is read: nobody looks for an error behind it.
    read = []
    left = limit if it.st_size < limit else 0
    while left > 0:
        data = os.read(fd, min(left, 1 << 20))
        if not data:
            break
        left -= len(data)
        read.append(data)
    say(seen(it))
    for data in read:
        sys.stdout.buffer.write(data)
try:
    main()
except OSError as error:
    missing = (errno.ENOENT, errno.ENOTDIR, errno.ELOOP, errno.ENXIO)
    denied = (errno.EACCES, errno.EPERM)
    say({'trouble': 'missing' if error.errno in missing else 'denied' if error.errno in denied else error.strerror})
"#;

#[cfg(target_os = "linux")]
mod local {
    use std::io::Read as _;

    use std::os::fd::OwnedFd;

    use rustix::fs::{AtFlags, Dir, FileType, Stat, fstat, fstatfs, statat};
    use rustix::io::Errno;

    use super::{Kind, Listing, MAX_ENTRIES, MAX_FILE_BYTES, Seen, Trouble};
    use crate::secure_path::open_for_browsing;

    impl From<Errno> for Trouble {
        fn from(error: Errno) -> Self {
            match error {
                Errno::NOENT
                | Errno::NOTDIR
                | Errno::LOOP
                | Errno::XDEV
                | Errno::NODEV
                | Errno::NXIO => Self::Missing,
                Errno::ACCESS | Errno::PERM => Self::Denied,
                other => Self::Other(other.to_string()),
            }
        }
    }

    fn seen(it: &Stat) -> Seen {
        // Until the year 2262.
        let at = |seconds: i64, nanos: u64| {
            let nanos = i64::try_from(nanos).unwrap_or_default();
            seconds.saturating_mul(1_000_000_000).saturating_add(nanos)
        };
        Seen {
            kind: match FileType::from_raw_mode(it.st_mode) {
                FileType::Directory => Kind::Folder,
                FileType::RegularFile => Kind::File,
                FileType::Symlink => Kind::Link,
                _ => Kind::Other,
            },
            size: u64::try_from(it.st_size).unwrap_or_default(),
            modified: at(it.st_mtime, it.st_mtime_nsec),
            changed: at(it.st_ctime, it.st_ctime_nsec),
            inode: it.st_ino,
        }
    }

    /// What the kernel shows, such as the settings of running programs, is no
    /// file of anybody, wherever it is mounted.
    const OF_SYSTEM: [u64; 5] = [
        0x9fa0,      // proc
        0x6265_6572, // sysfs
        0x7363_6673, // securityfs
        0x6462_6720, // debugfs
        0x7472_6163, // tracefs
    ];

    fn open(root: &str, relative: &str) -> Result<OwnedFd, Trouble> {
        let fd = open_for_browsing(root, relative)?;
        if OF_SYSTEM.contains(&u64::try_from(fstatfs(&fd)?.f_type).unwrap_or_default()) {
            return Err(Trouble::Missing);
        }
        Ok(fd)
    }

    pub(super) fn stat(root: &str, relative: &str) -> Result<Seen, Trouble> {
        Ok(seen(&fstat(&open(root, relative)?)?))
    }

    pub(super) fn list(root: &str, relative: &str) -> Result<Listing, Trouble> {
        let folder = open(root, relative)?;
        if seen(&fstat(&folder)?).kind != Kind::Folder {
            return Err(Trouble::Kind);
        }
        let mut listing = Listing::default();
        for one in Dir::read_from(&folder)? {
            let one = one?;
            let name = one.file_name();
            if matches!(name.to_bytes(), b"." | b"..") {
                continue;
            }
            if listing.entries.len() + listing.unnamed >= MAX_ENTRIES {
                listing.truncated = true;
                break;
            }
            let Ok(text) = name.to_str() else {
                listing.unnamed += 1;
                continue;
            };
            // It may be gone again.
            if let Ok(it) = statat(&folder, name, AtFlags::SYMLINK_NOFOLLOW) {
                listing.entries.push((text.to_owned(), seen(&it)));
            }
        }
        Ok(listing)
    }

    pub(super) fn read(root: &str, relative: &str) -> Result<(Seen, Vec<u8>), Trouble> {
        let file = open(root, relative)?;
        let seen = seen(&fstat(&file)?);
        if seen.kind != Kind::File {
            return Err(Trouble::Kind);
        }
        let mut bytes = Vec::new();
        if seen.size <= MAX_FILE_BYTES as u64 {
            std::fs::File::from(file)
                .take(MAX_FILE_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|error| Trouble::Other(error.to_string()))?;
        }
        Ok((seen, bytes))
    }
}

#[cfg(not(target_os = "linux"))]
mod local {
    use super::{Listing, Seen, Trouble};

    fn unsupported<T>() -> Result<T, Trouble> {
        Err(Trouble::Other(
            "Synapse can show its own computer's files only on Linux".into(),
        ))
    }

    pub(super) fn stat(_: &str, _: &str) -> Result<Seen, Trouble> {
        unsupported()
    }

    pub(super) fn list(_: &str, _: &str) -> Result<Listing, Trouble> {
        unsupported()
    }

    pub(super) fn read(_: &str, _: &str) -> Result<(Seen, Vec<u8>), Trouble> {
        unsupported()
    }
}
