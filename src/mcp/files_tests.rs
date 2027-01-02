use rmcp::model::{ClientRequest, CustomRequest, ReadResourceRequestParams, ServerResult};
use rmcp::{RoleClient, ServiceExt, service::RunningService};

use super::*;

/// A client of a Synapse that may read `root` on this computer.
async fn connected(root: &std::path::Path) -> RunningService<RoleClient, ()> {
    let hosts = json!([{
        "name": "nas", "host": "localhost", "protocol": "local", "scoutReadRoots": [root],
    }]);
    let mut state = crate::testing::loopback_state();
    state.service = state.service.with_host_repo(std::sync::Arc::new(
        crate::host_config::FileHostRepository::for_test(Some(hosts.to_string()), vec![], None),
    ));
    let (client, server) = tokio::io::duplex(1 << 20);
    tokio::spawn(async move {
        let server = crate::mcp::rmcp_server(state).serve(server).await.unwrap();
        server.waiting().await.ok();
    });
    ().serve(client).await.unwrap()
}

async fn ask(
    client: &RunningService<RoleClient, ()>,
    method: &str,
    uri: &str,
) -> Result<Value, ErrorData> {
    let request = CustomRequest::new(method, Some(json!({ "uri": uri })));
    match client
        .send_request(ClientRequest::CustomRequest(request))
        .await
    {
        Ok(ServerResult::CustomResult(result)) => Ok(result.0),
        Ok(other) => Ok(serde_json::to_value(other).unwrap()),
        Err(rmcp::ServiceError::McpError(error)) => Err(error),
        Err(other) => panic!("{other}"),
    }
}

#[tokio::test]
async fn a_client_is_told_of_files_and_not_of_skills() {
    let dir = tempfile::tempdir().unwrap();
    let client = connected(dir.path()).await;
    let info = client.peer_info().unwrap();
    let extensions = info.capabilities.extensions.clone().unwrap();
    assert_eq!(extensions[EXTENSION_KEY]["directoryRead"], true);
    assert!(!extensions.contains_key(SKILLS_KEY));
    let listed = client.list_all_resources().await.unwrap();
    let root = listed.iter().find(|one| one.uri == ROOT).unwrap();
    assert_eq!(root.mime_type.as_deref(), Some(FOLDER_TYPE));
}

#[tokio::test]
async fn a_client_walks_from_the_root_to_a_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("my notes.md"), "# Hi").unwrap();
    std::fs::write(dir.path().join(".env"), "A=1").unwrap();
    std::fs::write(dir.path().join("raw"), [0xff, 0]).unwrap();
    let client = connected(dir.path()).await;

    let mut uri = ROOT.to_owned();
    for kind in [json!("server"), json!(null)] {
        let folder = ask(&client, "resources/directory/read", &uri)
            .await
            .unwrap();
        let first = &folder["resources"][0];
        assert_eq!(first["mimeType"], FOLDER_TYPE);
        assert_eq!(first["_meta"][KIND_META], kind);
        uri = first["uri"].as_str().unwrap().to_owned();
    }
    let folder = ask(&client, "resources/directory/read", &uri)
        .await
        .unwrap();
    let note = folder["_meta"][NOTE_META].as_str().unwrap();
    assert!(note.contains("1 item that looks like a key"), "{note}");
    let notes = &folder["resources"][0];
    assert_eq!(
        (&notes["name"], &notes["size"]),
        (&json!("my notes.md"), &json!(4))
    );
    assert_eq!(notes["mimeType"], "text/markdown");
    assert!(notes["annotations"]["lastModified"].is_string());

    let uri = notes["uri"].as_str().unwrap();
    let stat = ask(&client, STAT, uri).await.unwrap();
    assert_eq!(stat["revision"], notes["_meta"][REVISION_META]);
    let read = client
        .read_resource(ReadResourceRequestParams::new(uri))
        .await;
    let read = serde_json::to_value(read.unwrap()).unwrap();
    assert_eq!(read["contents"][0]["text"], "# Hi");
    assert_eq!(
        read["contents"][0]["_meta"][REVISION_META],
        stat["revision"]
    );

    let raw = folder["resources"][1]["uri"].as_str().unwrap();
    let read = client
        .read_resource(ReadResourceRequestParams::new(raw))
        .await;
    let read = serde_json::to_value(read.unwrap()).unwrap();
    assert_eq!(read["contents"][0]["blob"], "/wA=");
    assert_eq!(read["contents"][0]["mimeType"], "application/octet-stream");
}

#[tokio::test]
async fn refusals_use_the_reasons_of_the_draft() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "a").unwrap();
    let client = connected(dir.path()).await;
    let base = format!("{ROOT}/nas{}", dir.path().display());
    let file = format!("{base}/a.txt");
    for (method, uri, code, reason) in [
        (STAT, format!("{base}/b.txt"), -32602, "notFound"),
        (STAT, format!("{ROOT}/nas/etc/passwd"), -32602, "notFound"),
        (
            "resources/directory/read",
            file.clone(),
            -32602,
            "invalidUri",
        ),
        (STAT, format!("{base}/.env"), -32011, "notSupported"),
        ("resources/write", file.clone(), -32011, "notSupported"),
        ("resources/delete", file.clone(), -32011, "notSupported"),
    ] {
        let error = ask(&client, method, &uri).await.unwrap_err();
        assert_eq!(error.code.0, code, "{method} {uri}");
        let data = error.data.unwrap();
        assert_eq!(
            (&data["reason"], &data["uri"]),
            (&json!(reason), &json!(uri))
        );
    }
    assert!(dir.path().join("a.txt").exists());
    assert_eq!(
        ask(&client, "resources/move", &file)
            .await
            .unwrap_err()
            .code
            .0,
        -32601
    );
}

#[test]
fn a_text_that_grows_too_much_in_json_is_sent_in_base64() {
    let content = |bytes: Vec<u8>| Content {
        entry: Entry {
            uri: format!("{ROOT}/nas/x.log"),
            name: "x.log".into(),
            file: None,
        },
        bytes,
    };
    let sent = |bytes| serde_json::to_string(&contents(content(bytes))).unwrap();
    let odd = sent(vec![1; crate::scout_service::files::MAX_FILE_BYTES]);
    assert!(odd.contains("\"blob\"") && odd.len() < 10 * 1024 * 1024);
    let plain = sent("one line\n".repeat(100_000).into_bytes());
    assert!(plain.contains("\"text\"") && !plain.contains("\"blob\""));
}
