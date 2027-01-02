//! Descriptor-bound Scout filesystem access.

use std::fs::File;
use std::os::fd::AsRawFd;
#[cfg(target_os = "linux")]
use std::os::fd::OwnedFd;
use std::path::Path;

use anyhow::{Context, Result, bail};
#[cfg(target_os = "linux")]
use rustix::fs::{Mode, OFlags, ResolveFlags, open, openat, openat2};

use crate::synapse::{HostConfig, scout_allowed_read_roots, validate_scout_read_path};

#[cfg(all(test, target_os = "linux"))]
#[path = "secure_path_tests.rs"]
mod tests;

pub(crate) struct BoundPath {
    file: File,
}

impl BoundPath {
    pub(crate) fn file(&self) -> &File {
        &self.file
    }

    pub(crate) fn into_file(self) -> File {
        self.file
    }

    pub(crate) fn proc_path(&self) -> String {
        format!("/proc/self/fd/{}", self.file.as_raw_fd())
    }
}

/// Open `path` below `dir` without following a symlink anywhere in it.
#[cfg(target_os = "linux")]
fn open_beneath(
    dir: &OwnedFd,
    path: &Path,
    flags: OFlags,
    mode: Mode,
) -> rustix::io::Result<OwnedFd> {
    let resolve = ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS;
    match openat2(dir, path, flags, mode, resolve) {
        // Some containers (LXC and Incus, for one) block openat2.
        Err(rustix::io::Errno::NOSYS) => open_beneath_by_part(dir, path, flags, mode),
        result => result,
    }
}

/// What [`open_beneath`] does where the system has no `openat2`: open one part
/// of the path at a time, each without following a symlink.
#[cfg(target_os = "linux")]
fn open_beneath_by_part(
    dir: &OwnedFd,
    path: &Path,
    flags: OFlags,
    mode: Mode,
) -> rustix::io::Result<OwnedFd> {
    use std::path::Component;

    let mut parts = Vec::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::Normal(name) => parts.push(name),
            // The same answer as openat2 gives for a path that leaves `dir`.
            _ => return Err(rustix::io::Errno::XDEV),
        }
    }
    let Some((last, parents)) = parts.split_last() else {
        return openat(dir, ".", flags, mode);
    };
    let mut current: Option<OwnedFd> = None;
    for parent in parents {
        let next = openat(
            current.as_ref().unwrap_or(dir),
            *parent,
            // It only has to let others through, not to be listed.
            OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        current = Some(next);
    }
    openat(
        current.as_ref().unwrap_or(dir),
        *last,
        flags | OFlags::NOFOLLOW,
        mode,
    )
}

/// Open `relative` below the folder `root` to look at it: a folder to list, or
/// a file to read. Neither may have a symlink anywhere in it, and nothing but a
/// folder or a regular file is opened, so a pipe can't keep the caller waiting.
#[cfg(target_os = "linux")]
pub(crate) fn open_for_browsing(root: &str, relative: &str) -> rustix::io::Result<OwnedFd> {
    use rustix::fs::{FileType, fstat};

    let slash = open(
        "/",
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let or_here = |path: &str| {
        let path = path.trim_matches('/');
        if path.is_empty() { "." } else { path }.to_owned()
    };
    let root = open_beneath(
        &slash,
        Path::new(&or_here(root)),
        OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let relative = or_here(relative);
    let opened = |flags: OFlags| {
        open_beneath(
            &root,
            Path::new(&relative),
            flags | OFlags::CLOEXEC,
            Mode::empty(),
        )
    };
    // O_PATH looks without opening, which a device or a pipe would notice.
    let kind = |fd: &OwnedFd| fstat(fd).map(|it| FileType::from_raw_mode(it.st_mode));
    let allowed = |kind: FileType| matches!(kind, FileType::Directory | FileType::RegularFile);
    if !allowed(kind(&opened(OFlags::PATH)?)?) {
        return Err(rustix::io::Errno::NODEV);
    }
    let fd = opened(OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY)?;
    // It may have been replaced in between.
    if !allowed(kind(&fd)?) {
        return Err(rustix::io::Errno::NODEV);
    }
    Ok(fd)
}

#[cfg(target_os = "linux")]
pub(crate) fn bind_read_path(host: &HostConfig, path: &str) -> Result<BoundPath> {
    validate_scout_read_path(host, path)?;
    let root = matching_root(host, path)
        .ok_or_else(|| anyhow::anyhow!("path is outside configured scout read roots"))?;
    let root_relative = root.trim_start_matches('/');
    let target_relative = Path::new(path)
        .strip_prefix(&root)
        .context("path is outside selected scout read root")?;

    let slash: OwnedFd = open(
        "/",
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let root_fd = open_beneath(
        &slash,
        Path::new(if root_relative.is_empty() {
            "."
        } else {
            root_relative
        }),
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let target = if target_relative.as_os_str().is_empty() {
        Path::new(".")
    } else {
        target_relative
    };
    let fd = open_beneath(
        &root_fd,
        target,
        OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .with_context(|| format!("securely open scout path {path}"))?;
    Ok(BoundPath { file: fd.into() })
}

#[cfg(target_os = "linux")]
pub(crate) fn bind_write_path(host: &HostConfig, path: &str) -> Result<BoundPath> {
    validate_scout_read_path(host, path)?;
    let root = matching_root(host, path)
        .ok_or_else(|| anyhow::anyhow!("path is outside configured scout read roots"))?;
    let root_relative = root.trim_start_matches('/');
    let target_relative = Path::new(path)
        .strip_prefix(&root)
        .context("path is outside selected scout read root")?;
    if target_relative.as_os_str().is_empty() {
        bail!("beam destination must name a file, not the read root itself");
    }

    let slash: OwnedFd = open(
        "/",
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let root_fd = open_beneath(
        &slash,
        Path::new(if root_relative.is_empty() {
            "."
        } else {
            root_relative
        }),
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let fd = open_beneath(
        &root_fd,
        target_relative,
        OFlags::WRONLY | OFlags::CREATE | OFlags::TRUNC | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::RUSR | Mode::WUSR,
    )
    .with_context(|| format!("securely open scout destination {path}"))?;
    Ok(BoundPath { file: fd.into() })
}

pub(crate) fn root_and_relative(host: &HostConfig, path: &str) -> Result<(String, String)> {
    validate_scout_read_path(host, path)?;
    let root = matching_root(host, path)
        .ok_or_else(|| anyhow::anyhow!("path is outside configured scout read roots"))?;
    let relative = Path::new(path)
        .strip_prefix(&root)
        .context("path is outside selected scout read root")?
        .to_string_lossy()
        .trim_start_matches('/')
        .to_owned();
    if relative.split('/').any(|part| part == "..") {
        bail!("path traversal is not allowed");
    }
    Ok((root, relative))
}

fn matching_root(host: &HostConfig, path: &str) -> Option<String> {
    scout_allowed_read_roots(host)
        .into_iter()
        .filter(|root| {
            root == "/"
                || path == root
                || path
                    .strip_prefix(root)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
        .max_by_key(String::len)
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn bind_read_path(_host: &HostConfig, _path: &str) -> Result<BoundPath> {
    bail!("local descriptor-confined file access is not supported on this platform")
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn bind_write_path(_host: &HostConfig, _path: &str) -> Result<BoundPath> {
    bail!("local descriptor-confined file access is not supported on this platform")
}
