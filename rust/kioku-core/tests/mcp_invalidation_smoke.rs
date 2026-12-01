use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

#[test]
fn mcp_process_invalidates_markdown_lesson() {
    let directory = tempfile::tempdir().expect("temporary kioku directory");
    let project_dir = directory.path().join(".kioku");
    let evidence = "- Command: npm run build (Exit 1 -> 0)";
    let saved_output = Command::new(env!("CARGO_BIN_EXE_kioku-core"))
        .arg("save-lesson")
        .arg("--dir")
        .arg(&project_dir)
        .arg("--title")
        .arg("Use the supported package entry point")
        .arg("--outcome")
        .arg("failure")
        .arg("--cause")
        .arg("The internal module moved")
        .arg("--lesson")
        .arg("Import from the public package entry point")
        .arg("--evidence")
        .arg(evidence)
        .arg("--trigger")
        .arg("MODULE_NOT_FOUND")
        .output()
        .expect("save lesson");
    assert!(saved_output.status.success());
    let saved: Value = serde_json::from_slice(&saved_output.stdout).expect("parse saved lesson");
    let id = saved["meta"]["id"].as_str().expect("lesson id");
    assert_eq!(saved["evidence"], evidence);

    let mut child = Command::new(env!("CARGO_BIN_EXE_kioku-core"))
        .arg("mcp")
        .arg("--project-dir")
        .arg(&project_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn kioku-core");
    let request = json!({
        "jsonrpc":"2.0",
        "id":1,
        "method":"tools/call",
        "params":{
            "name":"invalidate_lesson",
            "arguments":{"id":id,"reason":"superseded"}
        }
    });
    let mut stdin = child.stdin.take().expect("child stdin");
    writeln!(
        stdin,
        "{}",
        serde_json::to_string(&request).expect("serialize request")
    )
    .expect("send MCP request");
    drop(stdin);

    let output = child.wait_with_output().expect("wait for kioku-core");
    assert!(
        output.status.success(),
        "kioku-core failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let response: Value = serde_json::from_slice(&output.stdout).expect("parse MCP response");
    assert_eq!(response["id"], 1);
    assert_eq!(response["result"]["isError"], false);
    let body: Value = serde_json::from_str(
        response["result"]["content"][0]["text"]
            .as_str()
            .expect("MCP text response"),
    )
    .expect("parse invalidation response");
    assert_eq!(body["success"], true);
    assert_eq!(body["archived"], true);
    assert_eq!(
        std::fs::read_dir(project_dir.join("archive"))
            .expect("archive")
            .count(),
        1
    );
}
