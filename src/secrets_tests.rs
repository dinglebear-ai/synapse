use super::*;

#[test]
fn names_of_secrets_are_known_in_any_case_and_as_copies() {
    for name in [
        ".env",
        ".ENV",
        ".env.local",
        ".env.bak",
        ".env.2027-01-02",
        "app.env",
        "app.env~",
        ".ssh",
        "id_rsa",
        "id_ed25519_work",
        ".id_rsa.swp",
        "ssh_host_ed25519_key",
        "server.key",
        "privkey1.pem",
        "site.pfx",
        "secrets",
        "secrets.yaml",
        "credentials.json.old",
        ".bash_history",
        "shadow",
        "shadow.bak",
        "acme.json",
        ".htpasswd",
        ".credentials.json",
        "auth.json",
        "client_secret_123.json",
        ".env-prod",
        ".env copy",
        "#.env#",
        "._.env",
        ".env.js",
        ".envrc",
        "stack.env.gz",
        "db_password.txt",
        "db_password",
        "jwt_secret",
        "db.password",
        "api_key.txt",
        "my-secrets.yaml",
        ".secret",
        ".token",
        "secrets.d",
        "shadow-",
        "shadow.",
        "CREDEN~1.JSO",
        ".\u{17f}sh",
        "terraform.tfstate",
        "terraform.tfstate.backup",
        "prod-kubeconfig.yaml",
        "krb5.keytab",
        "privatekey-server",
        "server.key.gz",
        "id_rsa.txt",
    ] {
        assert!(is_secret_name(name), "{name} should be kept back");
    }
}

#[test]
fn ordinary_names_are_shown() {
    for name in [
        ".env.example",
        "app.env.sample",
        "env",
        "environment.yml",
        "docker-compose.yml",
        "id_rsa.pub",
        "id_ed25519.pub",
        "known_hosts",
        "keys.md",
        "monkey",
        "tokenizer.json",
        "tokens.css",
        "password.rs",
        "history.txt",
        "secrets.yml.example",
        "passwd",
        "app.env.js",
        "vite.env.d.ts",
        "environment-setup",
        "id_rsa_notes.md",
        "id_rsa-notes.html",
        "id_rsafoo",
        "token-service",
        "publickey-server",
        "secrets.example.yml",
        ".env-example",
        "keyboard.json",
        "access-log.txt",
        "notes~1.markdown",
        "---",
        "~",
        ".",
    ] {
        assert!(!is_secret_name(name), "{name} should be shown");
    }
}

#[test]
fn a_secret_folder_keeps_back_all_that_is_in_it() {
    assert!(is_secret_path("/home/me/.ssh/config"));
    assert!(is_secret_path("/run/secrets/db"));
    assert!(!is_secret_path("/srv/app/config.yml"));
    assert!(!is_secret_path("/"));
}

#[test]
fn a_private_key_is_found_under_any_name() {
    let body = "MIIEvQIBADANBgkqhkiG9w0BAQEFAASC";
    for text in [
        format!("-----BEGIN PRIVATE KEY-----\n{body}\n"),
        format!("x\r\n-----BEGIN OPENSSH PRIVATE KEY-----\r\n{body}"),
        format!("-----BEGIN RSA PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\n\n{body}"),
        format!("-----BEGIN PGP PRIVATE KEY BLOCK-----\n\n{body}"),
        format!(r#"{{"private_key": "-----BEGIN PRIVATE KEY-----\n{body}\n"}}"#),
        "[Interface]\nPrivateKey = yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=\n".to_owned(),
        "PrivateKey = yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk= # home".to_owned(),
        r#"{"privateKey":"yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk="}"#.to_owned(),
        "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=\n".to_owned(),
        "# public key: age1x\nAGE-SECRET-KEY-1QQQQQQQQQQQQQQQQQQQQ\n".to_owned(),
        "PuTTY-User-Key-File-3: ssh-ed25519\n".to_owned(),
        "    client-key-data: LS0tLS1CRUdJTiBSU0E=\n".to_owned(),
    ] {
        assert!(has_private_key(text.as_bytes()), "missed: {text}");
    }
}

#[test]
fn a_private_key_is_found_in_a_text_of_windows() {
    let text = "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASC\n";
    let wide = |bytes: fn(u16) -> [u8; 2]| -> Vec<u8> {
        let all = std::iter::once(0xfeff).chain(text.encode_utf16());
        all.flat_map(bytes).collect()
    };
    assert!(has_private_key(&wide(u16::to_le_bytes)));
    assert!(has_private_key(&wide(u16::to_be_bytes)));
}

#[test]
fn a_text_about_keys_is_no_key() {
    for text in [
        "-----BEGIN CERTIFICATE-----\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASC\n",
        "Look for `-----BEGIN PRIVATE KEY-----` at the top.",
        "PrivateKey = <your key>",
        "PublicKey = yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=",
        "client-key-data: <base64>",
        "-----BEGIN ",
        "",
    ] {
        assert!(!has_private_key(text.as_bytes()), "wrong: {text}");
    }
}
