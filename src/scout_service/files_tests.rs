use std::os::unix::fs::symlink;
use std::path::Path;

use anyhow::bail;
use async_trait::async_trait;

use super::address::{Address, uri_of};
use super::*;
use crate::ssh::CommandOutput;
use crate::synapse::HostProtocol;

/// Runs the program for a server on this computer, as SSH would there.
struct ThisComputer;

#[async_trait]
impl SshExecutor for ThisComputer {
    async fn exec(&self, _: &HostConfig, _: &str, _: &[&str]) -> anyhow::Result<CommandOutput> {
        bail!("the file browser runs no other command")
    }

    async fn run_python(
        &self,
        _: &HostConfig,
        program: &'static str,
        args: &[&str],
        max_bytes: usize,
        _: std::time::Duration,
    ) -> anyhow::Result<Vec<u8>> {
        let done = tokio::process::Command::new("python3")
            .arg("-c")
            .arg(program)
            .args(args)
            .output()
            .await?;
        anyhow::ensure!(
            done.status.success(),
            "{}",
            String::from_utf8_lossy(&done.stderr)
        );
        anyhow::ensure!(done.stdout.len() <= max_bytes, "too long");
        Ok(done.stdout)
    }
}

struct Hosts(Vec<HostConfig>);

impl HostRepository for Hosts {
    fn load_hosts(&self) -> anyhow::Result<Vec<HostConfig>> {
        Ok(self.0.clone())
    }
}

/// `local` and `nas`, which are the same disk, one looked at each way.
fn both(root: &Path) -> Hosts {
    let mut here = HostConfig::local();
    here.scout_read_roots = vec![root.to_str().unwrap().into()];
    let mut nas = here.clone();
    (nas.name, nas.protocol) = ("nas".into(), HostProtocol::Ssh);
    Hosts(vec![here, nas])
}

const BOTH: [&str; 2] = ["local", "nas"];

fn files(hosts: &Hosts) -> Files<'_> {
    Files {
        hosts,
        ssh: &ThisComputer,
    }
}

fn at(server: &str, path: &Path) -> String {
    uri_of(server, path.to_str().unwrap())
}

fn names(folder: &Folder) -> Vec<&str> {
    folder.entries.iter().map(|one| one.name.as_str()).collect()
}

#[test]
fn an_address_says_the_same_both_ways() {
    for path in ["/", "/srv", "/srv/My films (2)/\u{e9} #1?.mkv", "/a/%2e%2e"] {
        let uri = uri_of("my nas", path);
        let expected = Address::Path {
            server: "my nas".into(),
            path: path.into(),
        };
        assert_eq!(Address::parse(&uri).unwrap(), expected, "{uri}");
    }
    assert_eq!(Address::parse("synapse://files").unwrap(), Address::Servers);
    assert_eq!(
        Address::parse("synapse://files/").unwrap(),
        Address::Servers
    );
}

#[test]
fn an_address_that_means_another_place_is_refused() {
    for uri in [
        "synapse://files/nas/srv/../etc",
        "synapse://files/nas/srv/%2e%2e/etc",
        "synapse://files/nas/srv/%2E./etc",
        "synapse://files/nas/srv/..%2fetc",
        "synapse://files/nas/srv/%2Fetc",
        "synapse://files/nas/srv//etc",
        "synapse://files/nas/srv/./x",
        "synapse://files/nas/srv/a%00b",
        "synapse://files/nas/srv/%ff",
        "synapse://files/nas/srv?x=/etc",
        "synapse://filesystem",
        "synapse://hosts",
        "file:///etc",
    ] {
        assert!(Address::parse(uri).is_err(), "{uri}");
    }
}

#[tokio::test]
async fn servers_show_only_with_an_allowed_folder() {
    let mut closed = HostConfig::local();
    closed.name = "closed".into();
    closed.scout_read_roots.clear();
    // Synapse looks for Compose projects there, which opens it to nobody.
    closed.compose_search_paths = vec!["/srv/compose".into()];
    let mut open = HostConfig::local();
    open.scout_read_roots = vec!["/srv/b/".into(), "/srv/a".into(), "/srv/secrets".into()];
    let hosts = Hosts(vec![closed, open]);

    let servers = files(&hosts).list(ROOT, None).await.unwrap();
    assert_eq!(names(&servers), ["local"]);
    let note = servers.left_out.note().unwrap();
    assert!(
        note.contains("closed") && note.contains("scoutReadRoots"),
        "{note}"
    );

    // The `/tmp` of a computer without settings was nobody's choice.
    let hosts_without = Hosts(vec![HostConfig::local()]);
    let servers = files(&hosts_without).list(ROOT, None).await.unwrap();
    assert!(servers.entries.is_empty() && servers.left_out.note().is_some());
    // Beside servers that somebody did set up, it is no news.
    let mut nas = HostConfig::local();
    nas.name = "nas".into();
    let beside = Hosts(vec![HostConfig::local(), nas]);
    let servers = files(&beside).list(ROOT, None).await.unwrap();
    assert_eq!((servers.entries.len(), servers.left_out.note()), (1, None));

    let folders = files(&hosts).list("synapse://files/local", None).await;
    assert_eq!(names(&folders.unwrap()), ["/srv/a", "/srv/b"]);
    for uri in [
        "synapse://files/closed",
        "synapse://files/closed/srv/compose",
    ] {
        let refused = files(&hosts).list(uri, None).await;
        assert!(matches!(refused, Err(FileError::NotFound)), "{uri}");
    }
}

#[tokio::test]
async fn a_folder_lists_files_and_says_what_it_leaves_out() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("zoo")).unwrap();
    std::fs::create_dir(dir.path().join(".ssh")).unwrap();
    for name in ["b.txt", "A file (1).md", "\u{e9}.log", ".env", "server.key"] {
        std::fs::write(dir.path().join(name), "hello").unwrap();
    }
    symlink(outside.path(), dir.path().join("link")).unwrap();
    symlink("b.txt", dir.path().join("link.txt")).unwrap();
    rustix::fs::mkfifoat(rustix::fs::CWD, dir.path().join("pipe"), 0o600.into()).unwrap();
    let hosts = both(dir.path());

    let mut seen = Vec::new();
    for server in BOTH {
        let folder = files(&hosts)
            .list(&at(server, dir.path()), None)
            .await
            .unwrap();
        assert_eq!(
            names(&folder),
            ["zoo", "A file (1).md", "b.txt", "\u{e9}.log"],
            "{server}"
        );
        assert_eq!(
            folder.left_out,
            LeftOut {
                secrets: 3,
                links: 2,
                others: 1,
                ..LeftOut::default()
            },
            "{server}"
        );
        assert!(folder.next.is_none());
        let facts: Vec<_> = folder.entries.into_iter().map(|one| one.file).collect();
        assert!(facts[0].is_none());
        assert_eq!(facts[1].as_ref().unwrap().size, 5);
        seen.push(facts);
    }
    assert_eq!(
        seen[0], seen[1],
        "both ways see the same size, time and revision"
    );
}

#[tokio::test]
async fn a_file_is_read_whole_and_changes_its_revision() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("My notes.bin");
    let bytes: Vec<u8> = (0..=255).cycle().take(300_000).collect();
    std::fs::write(&path, &bytes).unwrap();
    let hosts = both(dir.path());
    for server in BOTH {
        let uri = at(server, &path);
        let content = files(&hosts).read(&uri).await.unwrap();
        assert_eq!(content.bytes, bytes, "{server}");
        let (entry, revision) = files(&hosts).stat(&uri).await.unwrap();
        assert_eq!(entry, content.entry);
        assert_eq!(entry.file.unwrap().revision, revision);
        std::fs::write(&path, &bytes).unwrap();
        let (_, now) = files(&hosts).stat(&uri).await.unwrap();
        assert_ne!(now, revision, "{server}");
    }
}

#[test]
fn a_disk_that_fails_halfway_gives_no_half_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("x.txt"), "hello").unwrap();
    // The second read fails.
    let failing = "import os\nreal, count = os.read, [0]\ndef read(fd, size):\n    count[0] += 1\n    if count[0] > 1:\n        raise OSError(5, 'Input/output error')\n    return real(fd, size)\nos.read = read\n";
    let done = std::process::Command::new("python3")
        .arg("-c")
        .arg(format!("{failing}{}", disk::PROGRAM))
        .args(["read", dir.path().to_str().unwrap(), "./x.txt", "100"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&done.stdout),
        "{\"trouble\": \"Input/output error\"}\n"
    );
}

#[tokio::test]
async fn nothing_outside_the_allowed_folder_is_reached() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("open");
    let beside = dir.path().join("open-not");
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(&beside).unwrap();
    std::fs::write(beside.join("x.txt"), "no").unwrap();
    symlink(&beside, root.join("folder")).unwrap();
    symlink(beside.join("x.txt"), root.join("x.txt")).unwrap();
    let hosts = both(&root);
    for server in BOTH {
        for path in [
            beside.join("x.txt"),
            beside.clone(),
            dir.path().to_owned(),
            root.join("folder"),
            root.join("folder/x.txt"),
            root.join("x.txt"),
            root.join("missing"),
            "/etc/hostname".into(),
        ] {
            let uri = at(server, &path);
            let (listed, read, stat) = (
                files(&hosts).list(&uri, None).await,
                files(&hosts).read(&uri).await,
                files(&hosts).stat(&uri).await,
            );
            assert!(matches!(listed, Err(FileError::NotFound)), "{uri}");
            assert!(matches!(read, Err(FileError::NotFound)), "{uri}");
            assert!(matches!(stat, Err(FileError::NotFound)), "{uri}");
        }
    }
}

#[tokio::test]
async fn an_allowed_folder_that_became_a_link_is_not_followed() {
    let dir = tempfile::tempdir().unwrap();
    let (real, root) = (dir.path().join("real"), dir.path().join("root"));
    std::fs::create_dir(&real).unwrap();
    symlink(&real, &root).unwrap();
    let hosts = both(&root);
    for server in BOTH {
        let listed = files(&hosts).list(&at(server, &root), None).await;
        let Err(FileError::Refused(why)) = listed else {
            panic!("{server} followed it")
        };
        assert!(why.contains("real path"), "{why}");
    }
}

#[tokio::test]
async fn an_allowed_folder_can_be_written_in_any_way() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("My films");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("x.txt"), "x").unwrap();
    let mut hosts = both(&root);
    for host in &mut hosts.0 {
        let written = format!("{}//./My films/", dir.path().display());
        host.scout_read_roots = vec![written, "films".into(), "/srv/.ssh".into()];
    }
    for server in BOTH {
        let uri = format!("synapse://files/{server}");
        let roots = files(&hosts).list(&uri, None).await.unwrap();
        assert_eq!(names(&roots), [root.to_str().unwrap()]);
        assert_eq!(roots.left_out.roots, 2);
        let listed = files(&hosts).list(&roots.entries[0].uri, None).await;
        assert_eq!(names(&listed.unwrap()), ["x.txt"], "{server}");
    }
}

#[tokio::test]
async fn what_the_kernel_shows_is_no_file_wherever_it_is() {
    let hosts = both(Path::new("/"));
    for host in &hosts.0 {
        // As if `/proc` of another system were mounted in an allowed folder.
        let place = Place {
            host: host.clone(),
            root: "/proc".into(),
            relative: "self/environ".into(),
            path: "/host/proc/self/environ".into(),
        };
        let read = disk::read(&ThisComputer, host, &place).await;
        // `self` is a link, so go by the number too.
        assert!(matches!(read, Err(FileError::NotFound)), "{}", host.name);
        let relative = format!("{}/environ", std::process::id());
        let place = Place { relative, ..place };
        let read = disk::read(&ThisComputer, host, &place).await;
        assert!(matches!(read, Err(FileError::NotFound)), "{}", host.name);
    }
}

#[tokio::test]
async fn secrets_are_refused_by_name_and_by_what_is_in_them() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".ssh")).unwrap();
    std::fs::write(dir.path().join(".ssh/config"), "Host x").unwrap();
    std::fs::write(dir.path().join("app.env"), "KEY=1").unwrap();
    std::fs::write(
        dir.path().join("notes.txt"),
        "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAABG5vbmU=\n",
    )
    .unwrap();
    let hosts = both(dir.path());
    for server in BOTH {
        for name in [".ssh/config", "app.env", "notes.txt", "missing.key"] {
            let read = files(&hosts)
                .read(&at(server, &dir.path().join(name)))
                .await;
            assert!(
                matches!(read, Err(FileError::Refused(_))),
                "{server} {name}"
            );
        }
        let listed = files(&hosts)
            .list(&at(server, &dir.path().join(".ssh")), None)
            .await;
        assert!(matches!(listed, Err(FileError::Refused(_))), "{server}");
    }
}

#[tokio::test]
async fn what_is_no_plain_file_is_refused_and_keeps_nobody_waiting() {
    let dir = tempfile::tempdir().unwrap();
    let pipe = dir.path().join("pipe");
    rustix::fs::mkfifoat(rustix::fs::CWD, &pipe, 0o600.into()).unwrap();
    std::fs::write(dir.path().join("file.txt"), "x").unwrap();
    let large = std::fs::File::create(dir.path().join("large.iso")).unwrap();
    large.set_len(MAX_FILE_BYTES as u64 + 1).unwrap();
    let hosts = both(dir.path());
    for server in BOTH {
        let files = files(&hosts);
        let read = files.read(&at(server, &pipe)).await;
        assert!(
            matches!(read, Err(FileError::NotFound)),
            "{server} {read:?}"
        );
        let folder = files.read(&at(server, dir.path())).await;
        assert!(matches!(folder, Err(FileError::InvalidUri)), "{server}");
        let file = files
            .list(&at(server, &dir.path().join("file.txt")), None)
            .await;
        assert!(matches!(file, Err(FileError::InvalidUri)), "{server}");
        let large = files.read(&at(server, &dir.path().join("large.iso"))).await;
        let Err(FileError::Refused(why)) = large else {
            panic!("{server} sent it")
        };
        assert!(why.contains("7 MB"), "{why}");
    }
}

#[tokio::test]
async fn a_whole_disk_hides_what_the_system_keeps_there() {
    let hosts = both(Path::new("/"));
    for server in BOTH {
        let folder = files(&hosts)
            .list(&at(server, Path::new("/")), None)
            .await
            .unwrap();
        assert!(names(&folder).contains(&"usr"), "{server}");
        assert!(!names(&folder).contains(&"proc"), "{server}");
        let read = files(&hosts)
            .read(&format!("synapse://files/{server}/proc/self/environ"))
            .await;
        assert!(matches!(read, Err(FileError::NotFound)), "{server}");
    }
}

#[tokio::test]
async fn a_large_folder_comes_in_pages_that_bear_changes() {
    let dir = tempfile::tempdir().unwrap();
    for number in 0..listing::PAGE + 3 {
        std::fs::write(dir.path().join(format!("{number:04}")), "").unwrap();
    }
    let hosts = both(dir.path());
    let uri = at("local", dir.path());
    let first = files(&hosts).list(&uri, None).await.unwrap();
    assert_eq!(first.entries.len(), listing::PAGE);
    std::fs::remove_file(dir.path().join("0000")).unwrap();
    let next = files(&hosts)
        .list(&uri, first.next.as_deref())
        .await
        .unwrap();
    assert_eq!(names(&next), ["0500", "0501", "0502"]);
    assert!(next.next.is_none());
    let wrong = files(&hosts).list(&uri, Some("nonsense")).await;
    assert!(matches!(wrong, Err(FileError::InvalidCursor)));
}

#[test]
fn what_is_left_out_is_said_in_words() {
    let note = |left_out: LeftOut| left_out.note();
    assert_eq!(note(LeftOut::default()), None);
    assert_eq!(
        note(LeftOut {
            secrets: 2,
            links: 1,
            ..LeftOut::default()
        })
        .unwrap(),
        "Not shown: 2 items that look like keys or passwords and 1 link to another place."
    );
}
