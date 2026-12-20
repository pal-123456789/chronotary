//! The synchronous LSP message loop and the open-document store.

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Result, anyhow};
use chronotary_core::{Runtime, Severity, ZoneSpec};
use lsp_server::{Connection, ErrorCode, Message, Notification, Request, Response};
use lsp_types::{Diagnostic, DiagnosticSeverity, Position, Range};
use serde_json::{Value, json};

use crate::docs;

/// Maximum size of one stored document in bytes.
pub(crate) const MAX_DOCUMENT_BYTES: usize = 1_048_576;
/// Maximum number of documents kept in memory.
pub(crate) const MAX_DOCUMENTS: usize = 200;

/// Server settings read from `initializationOptions`.
#[derive(Clone, Debug)]
pub(crate) struct Settings {
    /// Runtime assumed for crontab documents.
    pub(crate) runtime_crontab: Runtime,
    /// Zone assumed for Kubernetes `CronJobs` without `timeZone`.
    pub(crate) assume_k8s_zone: Option<ZoneSpec>,
    /// Lowest severity shown in hover lint notes.
    pub(crate) fail_on: Severity,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            runtime_crontab: Runtime::Cronie,
            assume_k8s_zone: None,
            fail_on: Severity::Warning,
        }
    }
}

impl Settings {
    /// Read the supported `initializationOptions` keys, ignoring unknown values.
    pub(crate) fn from_init(initialization: &Value) -> Self {
        let mut settings = Self::default();
        let Some(options) = initialization
            .get("initializationOptions")
            .and_then(Value::as_object)
        else {
            return settings;
        };
        if let Some(label) = options.get("runtimeCrontab").and_then(Value::as_str) {
            if let Some(runtime) = runtime_from_label(label) {
                settings.runtime_crontab = runtime;
            } else {
                eprintln!("chronotary-lsp: ignoring unknown runtimeCrontab `{label}`");
            }
        }
        if let Some(label) = options.get("assumeK8sZone").and_then(Value::as_str) {
            if let Some(zone) = zone_from_label(label) {
                settings.assume_k8s_zone = Some(zone);
            } else {
                eprintln!("chronotary-lsp: ignoring unknown assumeK8sZone `{label}`");
            }
        }
        if let Some(label) = options.get("failOn").and_then(Value::as_str) {
            if let Some(severity) = severity_from_label(label) {
                settings.fail_on = severity;
            } else {
                eprintln!("chronotary-lsp: ignoring unknown failOn `{label}`");
            }
        }
        settings
    }
}

fn runtime_from_label(label: &str) -> Option<Runtime> {
    match label {
        "cronie" => Some(Runtime::Cronie),
        "debian" => Some(Runtime::Debian),
        "vixie4" => Some(Runtime::Vixie4),
        "posix" => Some(Runtime::Posix),
        "gha" => Some(Runtime::Gha),
        "robfig" => Some(Runtime::Robfig),
        "k8s" => Some(Runtime::K8s),
        "quartz" => Some(Runtime::Quartz),
        "eventbridge-rule" => Some(Runtime::EventbridgeRule),
        "eventbridge-scheduler" => Some(Runtime::EventbridgeScheduler),
        "spring" => Some(Runtime::Spring),
        "systemd" => Some(Runtime::Systemd),
        _ => None,
    }
}

fn severity_from_label(label: &str) -> Option<Severity> {
    match label {
        "error" => Some(Severity::Error),
        "warning" => Some(Severity::Warning),
        "note" => Some(Severity::Note),
        _ => None,
    }
}

fn zone_from_label(label: &str) -> Option<ZoneSpec> {
    chronotary_core::tz::lookup(label)
        .ok()
        .map(|(zone, _)| zone.spec().clone())
}

/// The capabilities advertised in the `initialize` response.
pub(crate) fn capabilities() -> Value {
    json!({
        "positionEncoding": "utf-16",
        "textDocumentSync": 1,
        "hoverProvider": true,
        "codeActionProvider": { "codeActionKinds": ["quickfix"] }
    })
}

struct Docs {
    map: BTreeMap<String, String>,
}

impl Docs {
    fn new() -> Self {
        Self {
            map: BTreeMap::new(),
        }
    }

    fn text(&self, uri: &str) -> Option<&str> {
        self.map.get(uri).map(String::as_str)
    }
}

/// Run the server loop until `shutdown`/`exit` or a disconnected client.
pub(crate) fn run(connection: &Connection, settings: &Settings) -> Result<()> {
    let mut docs = Docs::new();
    while let Ok(message) = connection.receiver.recv() {
        match message {
            Message::Request(request) => {
                if connection.handle_shutdown(&request)? {
                    return Ok(());
                }
                handle_request(connection, &mut docs, settings, request)?;
            }
            Message::Notification(notification) => {
                if notification.method == "exit" {
                    break;
                }
                handle_notification(connection, &mut docs, settings, &notification);
            }
            Message::Response(_) => {}
        }
    }
    Ok(())
}

fn handle_notification(
    connection: &Connection,
    docs: &mut Docs,
    settings: &Settings,
    notification: &Notification,
) {
    let method = notification.method.as_str();
    match method {
        "textDocument/didOpen" => match did_open_params(&notification.params) {
            Some((uri, text)) => open_document(connection, docs, settings, &uri, text),
            None => log_malformed(method),
        },
        "textDocument/didChange" => match did_change_params(&notification.params) {
            Some((uri, text)) => change_document(connection, docs, settings, &uri, text),
            None => log_malformed(method),
        },
        "textDocument/didSave" => match document_uri(&notification.params) {
            Some(uri) => save_document(connection, docs, settings, &uri),
            None => log_malformed(method),
        },
        "textDocument/didClose" => match document_uri(&notification.params) {
            Some(uri) => close_document(connection, docs, &uri),
            None => log_malformed(method),
        },
        _ => {}
    }
}

fn open_document(
    connection: &Connection,
    docs: &mut Docs,
    settings: &Settings,
    uri: &str,
    text: String,
) {
    if text.len() > MAX_DOCUMENT_BYTES {
        docs.map.remove(uri);
        let diagnostics = docs::diagnostics(uri, &text, settings, now_seconds());
        publish(connection, uri, &diagnostics);
        return;
    }
    if !docs.map.contains_key(uri) && docs.map.len() >= MAX_DOCUMENTS {
        publish(connection, uri, &[document_limit_diagnostic()]);
        return;
    }
    docs.map.insert(uri.to_string(), text);
    republish(connection, docs, settings, uri);
}

fn change_document(
    connection: &Connection,
    docs: &mut Docs,
    settings: &Settings,
    uri: &str,
    text: String,
) {
    if text.len() > MAX_DOCUMENT_BYTES {
        docs.map.remove(uri);
        let diagnostics = docs::diagnostics(uri, &text, settings, now_seconds());
        publish(connection, uri, &diagnostics);
        return;
    }
    if !docs.map.contains_key(uri) && docs.map.len() >= MAX_DOCUMENTS {
        publish(connection, uri, &[document_limit_diagnostic()]);
        return;
    }
    docs.map.insert(uri.to_string(), text);
    republish(connection, docs, settings, uri);
}

fn save_document(connection: &Connection, docs: &Docs, settings: &Settings, uri: &str) {
    if docs.map.contains_key(uri) {
        republish(connection, docs, settings, uri);
    } else {
        publish(connection, uri, &[]);
    }
}

fn close_document(connection: &Connection, docs: &mut Docs, uri: &str) {
    docs.map.remove(uri);
    publish(connection, uri, &[]);
}

fn republish(connection: &Connection, docs: &Docs, settings: &Settings, uri: &str) {
    let Some(text) = docs.text(uri) else {
        return;
    };
    let diagnostics = docs::diagnostics(uri, text, settings, now_seconds());
    publish(connection, uri, &diagnostics);
}

fn handle_request(
    connection: &Connection,
    docs: &mut Docs,
    settings: &Settings,
    request: Request,
) -> Result<()> {
    match request.method.as_str() {
        "textDocument/hover" => handle_hover(connection, docs, settings, request),
        "textDocument/codeAction" => handle_code_action(connection, docs, settings, request),
        _ => {
            let message = format!("unknown method `{}`", request.method);
            let response = Response::new_err(request.id, ErrorCode::MethodNotFound as i32, message);
            send_response(connection, response)
        }
    }
}

fn handle_hover(
    connection: &Connection,
    docs: &Docs,
    settings: &Settings,
    request: Request,
) -> Result<()> {
    let Some((uri, position)) = hover_params(&request.params) else {
        return invalid_params(connection, request, "textDocument/hover");
    };
    let result = docs
        .text(&uri)
        .and_then(|text| docs::hover(&uri, text, position, settings, now_seconds()));
    send_response(connection, Response::new_ok(request.id, result))
}

fn handle_code_action(
    connection: &Connection,
    docs: &Docs,
    settings: &Settings,
    request: Request,
) -> Result<()> {
    let Some((uri, range)) = code_action_params(&request.params) else {
        return invalid_params(connection, request, "textDocument/codeAction");
    };
    let actions = docs.text(&uri).map_or_else(Vec::new, |text| {
        docs::code_actions(&uri, text, range, settings, now_seconds())
    });
    send_response(connection, Response::new_ok(request.id, actions))
}

fn invalid_params(connection: &Connection, request: Request, method: &str) -> Result<()> {
    log_malformed(method);
    let response = Response::new_err(
        request.id,
        ErrorCode::InvalidParams as i32,
        format!("invalid params for {method}"),
    );
    send_response(connection, response)
}

fn send_response(connection: &Connection, response: Response) -> Result<()> {
    connection
        .sender
        .send(Message::Response(response))
        .map_err(|_| anyhow!("client disconnected"))
}

fn publish(connection: &Connection, uri: &str, diagnostics: &[Diagnostic]) {
    let params = json!({ "uri": uri, "diagnostics": diagnostics });
    let notification = Notification {
        method: "textDocument/publishDiagnostics".to_string(),
        params,
    };
    if connection
        .sender
        .send(Message::Notification(notification))
        .is_err()
    {
        eprintln!("chronotary-lsp: client disconnected while publishing diagnostics");
    }
}

fn log_malformed(method: &str) {
    eprintln!("chronotary-lsp: malformed params for {method}; message ignored");
}

fn document_limit_diagnostic() -> Diagnostic {
    Diagnostic::new(
        Range::default(),
        Some(DiagnosticSeverity::INFORMATION),
        None,
        Some("chronotary".to_string()),
        "document limit reached".to_string(),
        None,
        None,
    )
}

fn did_open_params(params: &Value) -> Option<(String, String)> {
    let document = params.get("textDocument")?;
    let uri = document.get("uri")?.as_str()?.to_string();
    let text = document.get("text")?.as_str()?.to_string();
    Some((uri, text))
}

fn did_change_params(params: &Value) -> Option<(String, String)> {
    let uri = document_uri(params)?;
    let changes = params.get("contentChanges")?.as_array()?;
    let text = changes.last()?.get("text")?.as_str()?.to_string();
    Some((uri, text))
}

fn document_uri(params: &Value) -> Option<String> {
    params
        .get("textDocument")?
        .get("uri")?
        .as_str()
        .map(str::to_string)
}

fn hover_params(params: &Value) -> Option<(String, Position)> {
    let uri = document_uri(params)?;
    let position = position_of(params.get("position")?)?;
    Some((uri, position))
}

fn code_action_params(params: &Value) -> Option<(String, Range)> {
    let uri = document_uri(params)?;
    let range = params.get("range")?;
    let start = position_of(range.get("start")?)?;
    let end = position_of(range.get("end")?)?;
    Some((uri, Range { start, end }))
}

fn position_of(value: &Value) -> Option<Position> {
    let line = u32::try_from(value.get("line")?.as_u64()?).ok()?;
    let character = u32::try_from(value.get("character")?.as_u64()?).ok()?;
    Some(Position { line, character })
}

fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}
