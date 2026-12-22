//! Classifying and repairing GraphQL answers. Pure, no I/O.

use serde_json::Value;

use super::OperationAnswer;

/// Messages that earn the one 5 s retry.
pub const RETRYABLE_MESSAGES: [&str; 2] = ["service error", "PersistedQueryNotFound"];
/// Messages that back off and retry like a 5xx.
pub const TRANSIENT_MESSAGES: [&str; 4] =
    ["service timeout", "request cancelled", "service unavailable", "context deadline exceeded"];
/// An operation whose every error has this message keeps its partial data.
pub const SERVER_ERROR_MESSAGE: &str = "server error";

/// How an HTTP 200 body should be handled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BodyClass {
    /// Use the body.
    Usable,
    /// Some operation has a retryable message.
    Retryable,
    /// Some operation has a transient message (carried for the error text).
    Transient(String),
}

/// Classifies a decoded answer array.
pub fn classify(answers: &[Value]) -> BodyClass {
    if error_messages(answers).any(|message| RETRYABLE_MESSAGES.contains(&message)) {
        return BodyClass::Retryable;
    }
    match first_transient(answers) {
        Some((_, message)) => BodyClass::Transient(message),
        None => BodyClass::Usable,
    }
}

/// The index of the first answer with a transient message, and that message. The transport
/// needs this apart from [`classify`]: once the one retry is spent, a body that is both
/// retryable and transient is handled as transient.
pub(crate) fn first_transient(answers: &[Value]) -> Option<(usize, String)> {
    answers.iter().enumerate().find_map(|(index, answer)| {
        messages_of(answer).find(|message| TRANSIENT_MESSAGES.contains(message)).map(|m| (index, m.to_owned()))
    })
}

/// The name of answer `index`: `extensions.operationName`, else the request name.
pub(crate) fn answer_name(answers: &[Value], request_names: &[&str], index: usize) -> String {
    let echoed = answers
        .get(index)
        .and_then(|answer| answer.pointer("/extensions/operationName"))
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty());
    echoed.or_else(|| request_names.get(index).copied()).unwrap_or_default().to_owned()
}

/// Decodes the answer array into one [`OperationAnswer`] per request, naming each by
/// `extensions.operationName` or the request name at the same index, then applies
/// [`resolve_server_errors`].
pub fn decode(answers: &[Value], request_names: &[&str]) -> Vec<OperationAnswer> {
    answers
        .iter()
        .enumerate()
        .map(|(index, answer)| {
            let mut data = answer.get("data").cloned().unwrap_or(Value::Null);
            let error_objects = answer.get("errors").and_then(Value::as_array).cloned().unwrap_or_default();
            let errors = if resolve_server_errors(&mut data, &error_objects) {
                Vec::new()
            } else {
                error_objects.iter().map(|error| message(error).to_owned()).collect()
            };
            OperationAnswer { name: answer_name(answers, request_names, index), data, errors }
        })
        .collect()
}

/// When every error of an operation says `server error`, sets each error `path` to null in
/// `data` (map traversal only; a list index stops the walk) and clears the errors.
pub fn resolve_server_errors(data: &mut Value, errors: &[Value]) -> bool {
    if errors.is_empty() || errors.iter().any(|error| message(error) != SERVER_ERROR_MESSAGE) {
        return false;
    }
    for error in errors {
        let path: Vec<String> = error
            .get("path")
            .and_then(Value::as_array)
            .map(|segments| segments.iter().map(path_segment).collect())
            .unwrap_or_default();
        nullify_path(data, &path);
    }
    true
}

/// Every path segment is read as a map key, so a list index `0` becomes the key `"0"`.
fn path_segment(segment: &Value) -> String {
    match segment {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn nullify_path(data: &mut Value, path: &[String]) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let mut node = data;
    for key in parents {
        match node.get_mut(key.as_str()) {
            Some(next) if next.is_object() => node = next,
            _ => return,
        }
    }
    if let Some(map) = node.as_object_mut() {
        map.insert(last.clone(), Value::Null);
    }
}

fn message(error: &Value) -> &str {
    error.get("message").and_then(Value::as_str).unwrap_or_default()
}

fn messages_of(answer: &Value) -> impl Iterator<Item = &str> {
    answer.get("errors").and_then(Value::as_array).into_iter().flatten().map(message)
}

fn error_messages(answers: &[Value]) -> impl Iterator<Item = &str> {
    answers.iter().flat_map(messages_of)
}
