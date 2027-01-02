//! What Synapse takes for a secret and never reads out, whichever tool asks.
//!
//! Most of it goes by the name, so nothing has to be opened to know it. A name
//! can't tell everything: a password inside an ordinary settings file isn't
//! found. That is why people list the folders Synapse may read at all.

#[cfg(test)]
#[path = "secrets_tests.rs"]
mod tests;

/// Folders and files that hold keys or passwords by their whole name.
const NAMES: &[&str] = &[
    // Folders.
    ".1password",
    ".aws",
    ".azure",
    ".cloudflared",
    ".docker",
    ".gnupg",
    ".kube",
    ".password-store",
    ".ssh",
    ".storage",
    "dns-conf",
    // Files.
    ".boto",
    ".dev.vars",
    ".dockercfg",
    ".envrc",
    ".git-credentials",
    ".histfile",
    ".htpasswd",
    ".my.cnf",
    ".netrc",
    ".npmrc",
    ".passwd",
    ".pgpass",
    ".pypirc",
    ".s3cfg",
    ".smbcredentials",
    ".vault_pass",
    "_netrc",
    "acme.json",
    "admin.conf",
    "auth.db",
    "auth.json",
    "authorized_keys",
    "config.v2.json",
    "fish_history",
    "gshadow",
    "htpasswd",
    "k3s.yaml",
    "key3.db",
    "key4.db",
    "logins.json",
    "opasswd",
    "passdb.tdb",
    "rclone.conf",
    "service-account.json",
    "shadow",
    "smbpasswd",
    "tailscaled.state",
    "vault_pass",
    "vault_pass.txt",
    "wp-config.php",
];

/// Words that say what is in a file or folder: `secrets.yml`, `db_password` and
/// `jwt-secret.txt`, but not `tokens.css` or `password.rs`.
const WORDS: &[&str] = &[
    "credential",
    "credentials",
    "kubeconfig",
    "passphrase",
    "password",
    "passwords",
    "secret",
    "secrets",
    "token",
    "tokens",
];

/// What stands before `key` in the name of one that is secret: `api_key`.
const KEYS: &[&str] = &[
    "access",
    "api",
    "auth",
    "encryption",
    "master",
    "private",
    "secret",
    "signing",
    "ssh",
];

/// Endings of files that hold text or settings.
const SETTINGS: &[&str] = &[
    "cfg", "conf", "csv", "db", "ini", "json", "sqlite", "tdb", "toml", "txt", "xml", "yaml", "yml",
];

/// Endings of program code and documents, which are only about a secret.
const WRITTEN: &[&str] = &[
    "css", "go", "html", "js", "jsx", "md", "mjs", "py", "rs", "ts", "tsx",
];

/// Endings of files that hold keys.
const ENDINGS: &[&str] = &[
    ".agekey",
    ".jks",
    ".kdbx",
    ".key",
    ".keystore",
    ".keytab",
    ".ovpn",
    ".p12",
    ".p8",
    ".pem",
    ".pfx",
    ".ppk",
    ".tfstate",
    ".tfvars",
];

/// What people, editors and programs add to the name of a copy.
const COPIES: &[&str] = &[
    "~", "#", "-", ".", " ", " copy", " (copy)", ".1", ".backup", ".bak", ".bz2", ".gz", ".old",
    ".orig", ".save", ".swo", ".swp", ".tmp", ".xz", ".zip", ".zst",
];

/// What they put before it.
const COPIES_BEFORE: &[&str] = &["#", ".#", "._"];

/// Endings of examples, which have no secrets in them.
const EXAMPLES: &[&str] = &["dist", "example", "sample", "template"];

/// Whether any part of `path` names a secret.
pub(crate) fn is_secret_path(path: &str) -> bool {
    path.split('/')
        .filter(|part| !part.is_empty())
        .any(is_secret_name)
}

/// Whether a file or folder of this name holds secrets.
pub(crate) fn is_secret_name(name: &str) -> bool {
    // Some disks take a long s for an s.
    let lower = name.to_lowercase().replace('\u{17f}', "s");
    if is_short_name(&lower) {
        return true;
    }
    let mut name = lower.trim();
    while let Some(original) = COPIES
        .iter()
        .find_map(|end| name.strip_suffix(end))
        .or_else(|| COPIES_BEFORE.iter().find_map(|it| name.strip_prefix(it)))
    {
        name = original;
    }
    // An editor's copy of `id_rsa` is `.id_rsa.swp`.
    names_secret(name)
        || (name.len() < lower.len() && name.strip_prefix('.').is_some_and(names_secret))
}

/// Whether `name` is one like `CREDEN~1.JSO`, by which an old Windows disk also
/// finds a file with a longer name. It hides what the file is called.
fn is_short_name(name: &str) -> bool {
    let (stem, end) = name.split_once('.').unwrap_or((name, ""));
    let numbered = stem.split_once('~').is_some_and(|(start, number)| {
        !start.is_empty() && !number.is_empty() && number.bytes().all(|it| it.is_ascii_digit())
    });
    numbered && stem.len() <= 8 && end.len() <= 3
}

fn names_secret(name: &str) -> bool {
    if NAMES.contains(&name) || ENDINGS.iter().any(|end| name.ends_with(end)) {
        return true;
    }
    if name.starts_with('.') && name.ends_with("_history") {
        return true;
    }
    let bare = name.strip_prefix('.').unwrap_or(name);
    let (stem, end) = match bare.rsplit_once('.') {
        // `db.password` has no ending, and neither has `secrets.d`.
        Some((stem, end)) if !WORDS.contains(&end) && end != "d" => (stem, end),
        Some((stem, "d")) => (stem, ""),
        _ => (bare, ""),
    };
    let words: Vec<&str> = bare
        .split(|it: char| !it.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let is_example = words.last().is_some_and(|it| EXAMPLES.contains(it))
        || (!end.is_empty()
            && stem
                .rsplit('.')
                .next()
                .is_some_and(|it| EXAMPLES.contains(&it)));
    if !is_example && names_environment(name, end) {
        return true;
    }
    if !is_example && (end.is_empty() || SETTINGS.contains(&end)) {
        let stem: Vec<&str> = stem
            .split(|it: char| !it.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        // A folder's name ends with what is in it: `token-service` is none.
        let said = if end.is_empty() {
            stem.last().is_some_and(|it| WORDS.contains(it))
        } else {
            stem.iter().any(|it| WORDS.contains(it))
        };
        if said || names_key(&words) {
            return true;
        }
    }
    let is_key = ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519"]
        .iter()
        .filter_map(|key| name.strip_prefix(key))
        .any(|rest| !rest.starts_with(char::is_alphanumeric))
        || (name.starts_with("ssh_host_") && name.contains("_key"));
    is_key && end != "pub" && !WRITTEN.contains(&end)
}

/// `.env`, `.env.local`, `.env-prod`, `app.env` and `app.env.1`, but not the
/// code in `app.env.js`.
fn names_environment(name: &str, end: &str) -> bool {
    let is_env = |part: &str| {
        part.strip_prefix("env")
            .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
    };
    let found = name.split('.').skip(1).any(is_env);
    found && (name.starts_with(".env") || !WRITTEN.contains(&end))
}

/// `api_key`, `private-key.txt` and `privatekey-server`.
fn names_key(words: &[&str]) -> bool {
    let is_key = |word: &str| matches!(word, "key" | "keys");
    words
        .windows(2)
        .any(|two| KEYS.contains(&two[0]) && is_key(two[1]))
        || words.iter().any(|word| {
            KEYS.iter()
                .any(|it| word.strip_prefix(it).is_some_and(is_key))
        })
}

/// Whether `bytes` have a private key in them, whatever the file is called.
pub(crate) fn has_private_key(bytes: &[u8]) -> bool {
    // Windows writes some texts with two bytes for each letter.
    if matches!(bytes, [0xff, 0xfe, ..] | [0xfe, 0xff, ..]) {
        let text: Vec<u8> = bytes[2..].iter().copied().filter(|it| *it != 0).collect();
        return has_key(&text);
    }
    has_key(bytes)
}

fn has_key(bytes: &[u8]) -> bool {
    has_key_block(bytes)
        || has_marked_key(bytes)
        || has_named_key(bytes)
        // A file with nothing but a WireGuard key. A public one looks the same.
        || is_wireguard_key(bytes.trim_ascii())
}

/// A key that says what it is in its first letters.
fn has_marked_key(bytes: &[u8]) -> bool {
    [
        b"AGE-SECRET-KEY-1".as_slice(),
        b"PuTTY-User-Key-File-",
        b"client-key-data: ",
        b"\"client-key-data\": \"",
    ]
    .iter()
    .any(|mark| {
        let mut rest = bytes;
        while let Some(at) = find(rest, mark) {
            rest = &rest[at + mark.len()..];
            let is_key = |it: &u8| it.is_ascii_alphanumeric() || b"+/=:- ".contains(it);
            if rest.len() >= 12 && rest[..12].iter().all(is_key) {
                return true;
            }
        }
        false
    })
}

/// `-----BEGIN ... PRIVATE KEY-----` with a key behind it. A text that only
/// speaks of such a line is not one.
fn has_key_block(bytes: &[u8]) -> bool {
    const BEGIN: &[u8] = b"-----BEGIN ";
    const KEY: &[u8] = b"PRIVATE KEY";
    /// The longest kind of key in such a line, and some room.
    const LINE: usize = 64;
    let mut rest = bytes;
    while let Some(at) = find(rest, BEGIN) {
        rest = &rest[at + BEGIN.len()..];
        let line = &rest[..rest.len().min(LINE)];
        let Some(end) = find(line, b"-----") else {
            continue;
        };
        if find(&line[..end], KEY).is_none() {
            continue;
        }
        let mut key = &rest[end + 5..];
        // In JSON the line ends with the two letters `\n`.
        loop {
            key = key.trim_ascii_start();
            match key
                .strip_prefix(b"\\n".as_slice())
                .or_else(|| key.strip_prefix(b"\\r".as_slice()))
            {
                Some(next) => key = next,
                None => break,
            }
        }
        let is_key = |byte: &u8| byte.is_ascii_alphanumeric() || b"+/=:-, ".contains(byte);
        if key.len() >= 16 && key[..16].iter().all(is_key) {
            return true;
        }
    }
    false
}

/// `PrivateKey = <key>`, as WireGuard writes it, or `"privateKey": "<key>"`.
fn has_named_key(bytes: &[u8]) -> bool {
    const LONGEST: usize = "preshared_key".len();
    // `key` comes up less often than what stands before it.
    bytes.windows(3).enumerate().any(|(at, window)| {
        if !window.eq_ignore_ascii_case(b"key") {
            return false;
        }
        let end = at + 3;
        let name = &bytes[end.saturating_sub(LONGEST)..end];
        let named = [
            b"privatekey".as_slice(),
            b"private_key",
            b"presharedkey",
            b"preshared_key",
        ]
        .iter()
        .any(|it| name.len() >= it.len() && name[name.len() - it.len()..].eq_ignore_ascii_case(it));
        let rest = &bytes[end..];
        let skipped = rest
            .iter()
            .take(16)
            .take_while(|it| b" \t\"'\\:=".contains(it))
            .count();
        named
            && skipped > 0
            && rest
                .get(skipped..skipped + 44)
                .is_some_and(is_wireguard_key)
    })
}

/// 32 bytes in base64.
fn is_wireguard_key(text: &[u8]) -> bool {
    text.len() == 44
        && text[43] == b'='
        && text[..43]
            .iter()
            .all(|it| it.is_ascii_alphanumeric() || b"+/".contains(it))
}

fn find(bytes: &[u8], wanted: &[u8]) -> Option<usize> {
    bytes
        .windows(wanted.len())
        .position(|window| window == wanted)
}
