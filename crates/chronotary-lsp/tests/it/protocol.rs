//! In-memory protocol tests over `lsp_server::Connection::memory()`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::server;
use chronotary_scan::{ScanOptions, render_sarif, scan};
use lsp_server::{Connection, Message, Notification, Request, RequestId, Response};
use serde_json::{Value, json};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

const WORKFLOW: &str =
    "on:\n  schedule:\n    - cron: '30 2 * * *'\n      timezone: America/New_York\n";
const WORKFLOW_URI: &str = "file:///repo/.github/workflows/nightly.yml";

struct Harness {
    client: Connection,
    server: JoinHandle<()>,
    next_id: i32,
}

impl Harness {
    fn start() -> Self {
        let (server_connection, client_connection) = Connection::memory();
        let server = thread::spawn(move || {
            let initialization = server_connection
                .initialize(server::capabilities())
                .expect("initialize handshake");
            let settings = server::Settings::from_init(&initialization);
            server::run(&server_connection, &settings).expect("server loop");
        });
        let mut harness = Self {
            client: client_connection,
            server,
            next_id: 1,
        };
        let response = harness.send_request(
            "initialize",
            json!({
                "processId": null,
                "rootUri": null,
                "capabilities": {},
                "initializationOptions": {
                    "runtimeCrontab": "cronie",
                    "assumeK8sZone": "UTC",
                    "failOn": "warning"
                }
            }),
        );
        assert!(response.response_result.is_ok(), "initialize failed");
        harness.notify("initialized", json!({}));
        harness
    }

    fn notify(&mut self, method: &str, params: Value) {
        let notification = Notification {
            method: method.to_string(),
            params,
        };
        self.client
            .sender
            .send(Message::Notification(notification))
            .expect("send notification");
    }

    fn send_request(&mut self, method: &str, params: Value) -> Response {
        let id = RequestId::from(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        let request = Request {
            id: id.clone(),
            method: method.to_string(),
            params,
        };
        self.client
            .sender
            .send(Message::Request(request))
            .expect("send request");
        loop {
            match self.receive() {
                Message::Response(response) => {
                    assert_eq!(response.id, id, "response id");
                    return response;
                }
                Message::Notification(_) => {}
                Message::Request(other) => panic!("unexpected request {other:?}"),
            }
        }
    }

    fn result(&mut self, method: &str, params: Value) -> Value {
        let response = self.send_request(method, params);
        response.response_result.expect("successful response")
    }

    fn receive(&self) -> Message {
        self.client
            .receiver
            .recv_timeout(Duration::from_secs(10))
            .expect("server message")
    }

    fn next_publish(&self, uri: &str) -> Vec<Value> {
        loop {
            match self.receive() {
                Message::Notification(notification)
                    if notification.method == "textDocument/publishDiagnostics" =>
                {
                    let got = notification
                        .params
                        .get("uri")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if got != uri {
                        continue;
                    }
                    return notification
                        .params
                        .get("diagnostics")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                }
                Message::Notification(_) => {}
                Message::Request(other) => panic!("expected publishDiagnostics, got {other:?}"),
                Message::Response(other) => panic!("expected publishDiagnostics, got {other:?}"),
            }
        }
    }

    fn open(&mut self, uri: &str, text: &str) -> Vec<Value> {
        self.notify(
            "textDocument/didOpen",
            json!({
                "textDocument": {
                    "uri": uri,
                    "languageId": "plaintext",
                    "version": 1,
                    "text": text
                }
            }),
        );
        self.next_publish(uri)
    }

    fn change(&mut self, uri: &str, text: &str) -> Vec<Value> {
        self.notify(
            "textDocument/didChange",
            json!({
                "textDocument": { "uri": uri, "version": 2 },
                "contentChanges": [{ "text": text }]
            }),
        );
        self.next_publish(uri)
    }

    fn close(&mut self, uri: &str) -> Vec<Value> {
        self.notify(
            "textDocument/didClose",
            json!({ "textDocument": { "uri": uri } }),
        );
        self.next_publish(uri)
    }

    fn hover(&mut self, uri: &str, line: u32, character: u32) -> Value {
        self.result(
            "textDocument/hover",
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character }
            }),
        )
    }

    fn code_actions(&mut self, uri: &str) -> Vec<Value> {
        let result = self.result(
            "textDocument/codeAction",
            json!({
                "textDocument": { "uri": uri },
                "range": {
                    "start": { "line": 0, "character": 0 },
                    "end": { "line": 0, "character": 0 }
                },
                "context": { "diagnostics": [] }
            }),
        );
        result.as_array().cloned().unwrap_or_default()
    }

    fn shutdown(mut self) {
        let response = self.send_request("shutdown", json!(null));
        assert!(response.response_result.is_ok(), "shutdown failed");
        self.notify("exit", json!(null));
        self.server.join().expect("server thread");
    }
}

fn code(diagnostic: &Value) -> &str {
    diagnostic.get("code").and_then(Value::as_str).unwrap_or("")
}

fn message(diagnostic: &Value) -> &str {
    diagnostic
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("")
}

fn start_position(diagnostic: &Value) -> (u64, u64) {
    let start = diagnostic.pointer("/range/start").expect("range start");
    (
        start.get("line").and_then(Value::as_u64).expect("line"),
        start
            .get("character")
            .and_then(Value::as_u64)
            .expect("character"),
    )
}

fn temp_repo(name: &str) -> PathBuf {
    let unique = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
    let mut path = std::env::temp_dir();
    path.push(format!(
        "chronotary-lsp-{}-{}-{unique}",
        std::process::id(),
        name
    ));
    std::fs::create_dir_all(&path).expect("temp repo");
    path
}

fn write_file(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("parent directory");
    }
    std::fs::write(path, text).expect("write file");
}

fn sarif_region(root: &Path, relative: &str) -> (u64, u64, u64, u64) {
    let options = ScanOptions {
        now: "2026-12-18T18:00:00Z"
            .parse::<jiff::Timestamp>()
            .expect("fixed clock")
            .as_second(),
        ..ScanOptions::default()
    };
    let report = scan(root, &options, None).expect("scan succeeds");
    let sarif = render_sarif(&report, "0.1.0");
    let value: Value = serde_json::from_str(&sarif).expect("valid SARIF JSON");
    let results = value
        .pointer("/runs/0/results")
        .and_then(Value::as_array)
        .expect("results array");
    let result = results
        .iter()
        .find(|result| result.get("ruleId").and_then(Value::as_str) == Some("CP001"))
        .unwrap_or_else(|| panic!("CP001 result for {relative}"));
    let region = result
        .pointer("/locations/0/physicalLocation/region")
        .expect("region");
    (
        region
            .get("startLine")
            .and_then(Value::as_u64)
            .expect("startLine"),
        region
            .get("startColumn")
            .and_then(Value::as_u64)
            .expect("startColumn"),
        region
            .get("endLine")
            .and_then(Value::as_u64)
            .expect("endLine"),
        region
            .get("endColumn")
            .and_then(Value::as_u64)
            .expect("endColumn"),
    )
}

/// EC-LSP-001: the editor range of CP001 equals the SARIF range for the same workflow.
#[test]
fn t_22_001_lsp_cp001_range_matches_sarif() {
    let root = temp_repo("sarif");
    write_file(&root, ".github/workflows/nightly.yml", WORKFLOW);
    let (start_line, start_column, end_line, end_column) =
        sarif_region(&root, ".github/workflows/nightly.yml");
    let _ = std::fs::remove_dir_all(&root);

    let mut harness = Harness::start();
    let diagnostics = harness.open(WORKFLOW_URI, WORKFLOW);
    let cp001 = diagnostics
        .iter()
        .find(|diagnostic| code(diagnostic) == "CP001")
        .expect("CP001 diagnostic");
    let (line, character) = start_position(cp001);
    assert_eq!(
        line.saturating_add(1),
        start_line,
        "start line matches SARIF"
    );
    assert_eq!(
        character.saturating_add(1),
        start_column,
        "start column matches SARIF"
    );
    let end = cp001.pointer("/range/end").expect("range end");
    assert_eq!(
        end.get("line").and_then(Value::as_u64).expect("end line") + 1,
        end_line
    );
    assert_eq!(
        end.get("character")
            .and_then(Value::as_u64)
            .expect("end character")
            + 1,
        end_column
    );
    harness.shutdown();
}

/// EC-LSP-002: hovering the cron value renders the explanation and the next five runs.
#[test]
fn t_22_002_hover_lists_the_next_five_runs() {
    let mut harness = Harness::start();
    let diagnostics = harness.open(WORKFLOW_URI, WORKFLOW);
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| code(diagnostic) == "CP001")
    );
    let hover = harness.hover(WORKFLOW_URI, 2, 15);
    let value = hover
        .pointer("/contents/value")
        .and_then(Value::as_str)
        .expect("markdown hover");
    assert!(value.contains("Next 5:"), "{value}");
    assert_eq!(value.matches(" · ").count(), 4, "five rows: {value}");
    assert!(
        value.contains("Evidence: exact (period proof; tzdata 2026f; from "),
        "{value}"
    );
    assert!(value.contains("CP001"), "{value}");
    harness.shutdown();
}

/// EC-LSP-003: a 2 MiB buffer yields one SC002 diagnostic and never crashes the server.
#[test]
fn t_22_003_two_mib_document_yields_one_sc002() {
    let mut harness = Harness::start();
    let large = "x".repeat(2 * 1024 * 1024);
    let diagnostics = harness.open("file:///repo/large.yaml", &large);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    let diagnostic = &diagnostics[0];
    assert_eq!(code(diagnostic), "SC002");
    assert!(
        message(diagnostic).contains("file too large"),
        "{diagnostic:?}"
    );
    assert_eq!(
        diagnostic.get("severity").and_then(Value::as_u64),
        Some(3),
        "SC002 is a note"
    );
    let follow_up = harness.open("file:///repo/small.yaml", "kind: ConfigMap\n");
    assert!(follow_up.is_empty());
    harness.shutdown();
}

/// EC-LSP-004: an astral emoji before the cron value keeps the UTF-16 start at character 24.
#[test]
fn t_22_004_emoji_before_cron_keeps_utf16_range() {
    let mut harness = Harness::start();
    let yaml = "on:\n  schedule:\n  - {note: \"\u{1F552}\", cron: \"60 * * * *\"}\n";
    let diagnostics = harness.open("file:///repo/.github/workflows/emoji.yml", yaml);
    let diagnostic = diagnostics
        .iter()
        .find(|diagnostic| code(diagnostic) == "SC008")
        .expect("SC008 diagnostic");
    let (line, character) = start_position(diagnostic);
    assert_eq!(line, 2);
    assert_eq!(character, 24);
    harness.shutdown();
}

/// EC-LSP-005: malformed messages are logged, answered when they are requests, and do not stop the server.
#[test]
fn t_22_005_malformed_request_logs_and_continues() {
    let mut harness = Harness::start();
    harness.notify("textDocument/didOpen", json!({ "textDocument": {} }));
    let diagnostics = harness.open("file:///repo/user.crontab", "0 0 * * * /bin/job\n");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let malformed = harness.send_request(
        "textDocument/hover",
        json!({ "textDocument": { "uri": "file:///repo/user.crontab" } }),
    );
    match malformed.response_result {
        Ok(value) => panic!("expected InvalidParams, got {value:?}"),
        Err(error) => assert_eq!(error.code, -32602),
    }
    let hover = harness.hover("file:///repo/user.crontab", 0, 0);
    assert!(hover.is_object(), "server continued: {hover}");
    harness.shutdown();
}

/// EC-LSP-006: didClose removes the buffer and publishes an empty diagnostic list.
#[test]
fn t_22_006_did_close_publishes_empty_diagnostics() {
    let mut harness = Harness::start();
    let diagnostics = harness.open(WORKFLOW_URI, WORKFLOW);
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| code(diagnostic) == "CP001")
    );
    let closed = harness.close(WORKFLOW_URI);
    assert!(closed.is_empty(), "{closed:?}");
    let hover = harness.hover(WORKFLOW_URI, 2, 15);
    assert!(hover.is_null(), "closed buffer is not stored: {hover}");
    harness.shutdown();
}

/// EC-LSP-007: the 201st open document is not stored and gets one Information diagnostic.
#[test]
fn t_22_007_two_hundred_first_document_is_not_stored() {
    let mut harness = Harness::start();
    for index in 0..200 {
        let uri = format!("file:///repo/doc{index}.yaml");
        let diagnostics = harness.open(&uri, "kind: ConfigMap\n");
        assert!(diagnostics.is_empty(), "{uri}: {diagnostics:?}");
    }
    let uri = "file:///repo/overflow.crontab";
    let diagnostics = harness.open(uri, "0 0 * * * /bin/job\n");
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    let diagnostic = &diagnostics[0];
    assert_eq!(message(diagnostic), "document limit reached");
    assert_eq!(
        diagnostic.get("severity").and_then(Value::as_u64),
        Some(3),
        "Information severity"
    );
    let hover = harness.hover(uri, 0, 0);
    assert!(hover.is_null(), "overflow document was not stored: {hover}");
    harness.shutdown();
}

/// EC-LSP-008: hovering outside every extracted cron value returns null.
#[test]
fn t_22_008_hover_outside_a_cron_value_is_null() {
    let mut harness = Harness::start();
    let _ = harness.open(WORKFLOW_URI, WORKFLOW);
    let hover = harness.hover(WORKFLOW_URI, 0, 0);
    assert!(hover.is_null(), "{hover}");
    harness.shutdown();
}

/// EC-LSP-009: CP004 offers a proved portable edit in a `CronJob` but only a diagnostic in a crontab.
#[test]
fn t_22_009_cp004_action_only_for_kubernetes_manifest() {
    let manifest = "apiVersion: batch/v1\nkind: CronJob\nmetadata:\n  name: odd\nspec:\n  schedule: \"0 0 */2 * 1\"\n";
    let manifest_uri = "file:///repo/deploy/odd.yaml";
    let crontab = "0 0 */2 * 1 /bin/job\n";
    let crontab_uri = "file:///repo/user.crontab";

    let mut harness = Harness::start();
    let manifest_diagnostics = harness.open(manifest_uri, manifest);
    assert!(
        manifest_diagnostics
            .iter()
            .any(|diagnostic| code(diagnostic) == "CP004"),
        "{manifest_diagnostics:?}"
    );
    let actions = harness.code_actions(manifest_uri);
    assert_eq!(actions.len(), 1, "{actions:?}");
    let action = &actions[0];
    assert_eq!(
        action.get("title").and_then(Value::as_str),
        Some("Make the OR portable: 1-31/2")
    );
    let changes = action
        .pointer("/edit/changes")
        .and_then(Value::as_object)
        .expect("workspace edit changes");
    let edits = changes
        .values()
        .next()
        .and_then(Value::as_array)
        .expect("one edit list");
    assert_eq!(edits.len(), 1);
    assert_eq!(
        edits[0].get("newText").and_then(Value::as_str),
        Some("1-31/2")
    );

    let crontab_diagnostics = harness.open(crontab_uri, crontab);
    assert!(
        crontab_diagnostics
            .iter()
            .any(|diagnostic| code(diagnostic) == "CP004"),
        "{crontab_diagnostics:?}"
    );
    let crontab_actions = harness.code_actions(crontab_uri);
    assert!(crontab_actions.is_empty(), "{crontab_actions:?}");
    harness.shutdown();
}

/// didChange replaces the full text and didSave republishes the stored buffer.
#[test]
fn did_change_and_did_save_republish_the_document() {
    let mut harness = Harness::start();
    let opened = harness.open(WORKFLOW_URI, WORKFLOW);
    assert!(opened.iter().any(|diagnostic| code(diagnostic) == "CP001"));
    let changed = harness.change(
        WORKFLOW_URI,
        "on:\n  schedule:\n    - cron: '30 3 * * *'\n      timezone: America/New_York\n",
    );
    assert!(
        !changed.iter().any(|diagnostic| code(diagnostic) == "CP001"),
        "{changed:?}"
    );
    harness.notify(
        "textDocument/didSave",
        json!({ "textDocument": { "uri": WORKFLOW_URI } }),
    );
    let saved = harness.next_publish(WORKFLOW_URI);
    assert!(
        !saved.iter().any(|diagnostic| code(diagnostic) == "CP001"),
        "{saved:?}"
    );
    harness.shutdown();
}

/// EC-LSP-010: an unknown request method returns `MethodNotFound` and the server keeps running.
#[test]
fn t_22_010_unknown_request_gets_method_not_found() {
    let mut harness = Harness::start();
    let response = harness.send_request("workspace/unknownMethod", json!({}));
    match response.response_result {
        Ok(value) => panic!("expected MethodNotFound, got {value:?}"),
        Err(error) => assert_eq!(error.code, -32601),
    }
    let hover = harness.hover("file:///repo/missing.yaml", 0, 0);
    assert!(hover.is_null(), "{hover}");
    harness.shutdown();
}
