//! 実行ファイルを `--mcp` で起動し、標準入出力で MCP の初期化・ツールの一覧・呼び出しができることを確かめる。
//! 設定フォルダは XDG の環境変数で一時ディレクトリに向ける（Linux など unix のみ）。
#![cfg(unix)]

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const ID: &str = "io.github.laplusdestiny.lumiwake";

struct Server {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: BufReader<std::process::ChildStdout>,
}

impl Server {
    fn start(dir: &std::path::Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_lumiwake"))
            .arg("--mcp")
            .env("XDG_CONFIG_HOME", dir.join("config"))
            .env("XDG_DATA_HOME", dir.join("data"))
            .env("HOME", dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("--mcp で起動できる");
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Server { child, stdin, stdout }
    }

    fn send(&mut self, message: Value) {
        writeln!(self.stdin, "{message}").unwrap();
        self.stdin.flush().unwrap();
    }

    /// `id` の応答が来るまで読む（通知などは読み飛ばす）
    fn reply(&mut self, id: u64) -> Value {
        loop {
            let mut line = String::new();
            assert!(self.stdout.read_line(&mut line).unwrap() > 0, "応答の前に終了した");
            let v: Value = serde_json::from_str(&line).unwrap_or_else(|e| panic!("JSON ではない出力: {line:?}: {e}"));
            if v["id"] == json!(id) {
                return v;
            }
        }
    }

    fn call(&mut self, id: u64, name: &str, arguments: Value) -> Value {
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": arguments}}));
        self.reply(id)["result"].clone()
    }
}

#[test]
fn mcp_mode_lists_and_runs_tools_over_stdio() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("photos").join("風景");
    std::fs::create_dir_all(&folder).unwrap();
    let mut s = Server::start(dir.path());

    s.send(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}}));
    let init = s.reply(1);
    assert_eq!(init["result"]["serverInfo"]["name"], "lumiwake");
    assert!(init["result"]["instructions"].as_str().unwrap().contains("config.toml.bak"));
    s.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));

    s.send(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
    let tools = s.reply(2);
    let mut names: Vec<&str> =
        tools["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "add_target",
            "apply_keymap",
            "get_config",
            "get_usage",
            "list_keys",
            "remove_target",
            "reorder_targets",
            "set_action_key",
            "update_target"
        ]
    );

    let got = s.call(3, "get_config", json!({}));
    assert_ne!(got["isError"], json!(true));
    let text = got["content"][0]["text"].as_str().unwrap();
    let view: Value = serde_json::from_str(text).expect("設定は JSON で返す");
    assert!(view["targets"].as_array().unwrap().is_empty());

    let added = s.call(4, "add_target", json!({"path": folder.to_string_lossy(), "key": "1"}));
    assert_ne!(added["isError"], json!(true), "{added}");
    let config = std::fs::read_to_string(dir.path().join("config").join(ID).join("config.toml")).unwrap();
    assert!(config.contains("[[targets]]") && config.contains("風景"), "{config}");

    let missing = dir.path().join("missing").to_string_lossy().into_owned();
    let failed = s.call(5, "add_target", json!({"path": missing, "key": "2"}));
    assert_eq!(failed["isError"], json!(true));
    assert!(failed["content"][0]["text"].as_str().unwrap().contains("見つかりません"));

    // 標準入力を閉じたら終わる
    drop(s.stdin);
    let start = Instant::now();
    loop {
        if let Some(status) = s.child.try_wait().unwrap() {
            assert!(status.success(), "{status}");
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "標準入力を閉じても終わらない");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn closing_stdin_before_initialize_exits_with_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_lumiwake"))
        .arg("--mcp")
        .env("XDG_CONFIG_HOME", dir.path().join("config"))
        .env("XDG_DATA_HOME", dir.path().join("data"))
        .env("HOME", dir.path())
        .stdin(Stdio::null())
        .output()
        .expect("--mcp で起動できる");
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("MCP のクライアントとつなげません"), "{stderr}");
}
