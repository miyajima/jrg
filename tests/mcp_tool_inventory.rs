//! Keep disabled tool descriptions out of model context.
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn advertised(mode: &str) -> Vec<String> {
    let root = tempfile::tempdir().unwrap();
    let mut server = Command::new(env!("CARGO_BIN_EXE_jrg"))
        .args(["--mcp", "--root"])
        .arg(root.path())
        .args(["--history-mode", mode])
        .env_remove("JRG_HISTORY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = server.stdin.take().unwrap();
    for request in [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
    ] {
        writeln!(input, "{request}").unwrap();
    }
    drop(input);
    let result = server.wait_with_output().unwrap();
    assert!(result.status.success());
    let list = String::from_utf8(result.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .find(|response| response["id"] == 2)
        .unwrap();
    list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn only_disable_history_tools_when_server_history_is_off() {
    assert_eq!(advertised("off"), ["retrieve"]);
    assert_eq!(advertised("auto"), ["retrieve", "feedback", "history"]);
    assert_eq!(advertised("record"), ["retrieve", "feedback", "history"]);
}
