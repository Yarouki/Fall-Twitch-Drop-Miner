//! Frames Twitch sends, decoded into events. Pure.
//!
//! Payloads are read through `serde_json::Value` rather than typed structs: Twitch sends some
//! IDs as numbers and others as strings, and the unverified shapes (`points-spent` and
//! `prediction-result`, not yet confirmed by a live message) must turn missing fields into
//! "no event" instead of a decode error.

use chrono::{DateTime, Utc};
use fall_model::points::{
    PointsEarned, PredictionEvent, PredictionOutcome, PredictionResult, PredictionResultKind, PredictionStatus,
    PredictionUpdateKind,
};
use fall_model::{FallError, PubSubEvent, Result, Topic};
use serde_json::Value;

/// The outer frame `{"type", "data": {"topic", "message"}}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    /// `MESSAGE`; `message` is the inner JSON string, not yet parsed.
    Message { topic: String, message: String },
    /// `RESPONSE`; `error` is empty on success. Fall logs a non-empty error at WARNING.
    Response { nonce: String, error: String },
    /// `RECONNECT`. Twitch sends it before it drops the socket, so Fall reconnects at once.
    Reconnect,
    /// Any other type, including JSON `PONG`. Ignored.
    Other(String),
}

/// Reads the outer frame.
pub fn decode_frame(text: &str) -> Result<Frame> {
    let frame = parse_object(text, "frame")?;
    let frame = match text_at(&frame, &["type"]).unwrap_or_default().as_str() {
        "MESSAGE" => Frame::Message {
            topic: text_at(&frame, &["data", "topic"]).unwrap_or_default(),
            message: text_at(&frame, &["data", "message"]).unwrap_or_default(),
        },
        "RESPONSE" => Frame::Response {
            nonce: text_at(&frame, &["nonce"]).unwrap_or_default(),
            error: text_at(&frame, &["error"]).unwrap_or_default(),
        },
        "RECONNECT" => Frame::Reconnect,
        other => Frame::Other(other.to_owned()),
    };
    Ok(frame)
}

/// Decodes the inner message of a topic into at most one event. `Ok(None)` for payload
/// types Fall ignores; `Err` for a payload that fails to decode (logged, socket stays up).
/// The channel ID comes from the topic suffix; a payload `channel_id` is only a fallback.
/// `now` stamps events whose payload has no usable time.
pub fn decode_message(topic: &Topic, message: &str, now: DateTime<Utc>) -> Result<Option<PubSubEvent>> {
    let payload = parse_object(message, topic.prefix())?;
    let kind = text_at(&payload, &["type"]).unwrap_or_default();
    match topic {
        Topic::UserDropEvents(_) => drop_event(&kind, &payload),
        Topic::OnsiteNotifications(_) => notification(&kind, &payload),
        Topic::VideoPlayback(channel_id) => Ok(stream_state(&kind, &payload, channel_id)),
        Topic::BroadcastSettings(channel_id) => Ok(broadcast_settings(&kind, &payload, channel_id)),
        Topic::CommunityPointsUser(_) => community_points(&kind, &payload, now),
        Topic::PredictionsChannel(channel_id) => prediction(&kind, &payload, channel_id),
        Topic::PredictionsUser(_) => Ok(prediction_result(&kind, &payload)),
    }
}

/// Characters of one Twitch value a description keeps.
const DESCRIBED_CHARS: usize = 40;

/// One line on a `user-drop-events` message for the CALL log: its type, and for a
/// `drop-progress` the drop and its minutes. It shows whether this source talks at
/// all. Twitch's text is Debug-escaped and cut, so it cannot forge or flood a log line.
pub fn describe_drop_event(message: &str) -> String {
    let Ok(payload) = parse_object(message, "user-drop-events") else {
        return "a message that is not a JSON object".to_owned();
    };
    let quote = |text: String| format!("{:?}", text.chars().take(DESCRIBED_CHARS).collect::<String>());
    let kind = text_at(&payload, &["type"]).unwrap_or_default();
    if kind != "drop-progress" {
        return format!("type {}", quote(kind));
    }
    format!(
        "type {}, drop {}, {}/{} min",
        quote(kind),
        quote(text_at(&payload, &["data", "drop_id"]).unwrap_or_default()),
        int_at(&payload, &["data", "current_progress_min"]).unwrap_or(0),
        int_at(&payload, &["data", "required_progress_min"]).unwrap_or(0)
    )
}

fn drop_event(kind: &str, payload: &Value) -> Result<Option<PubSubEvent>> {
    let event = match kind {
        "drop-progress" => PubSubEvent::DropProgress {
            drop_id: required(payload, &["data", "drop_id"], kind)?,
            current_minutes: int_at(payload, &["data", "current_progress_min"]).unwrap_or(0),
            required_minutes: int_at(payload, &["data", "required_progress_min"]).unwrap_or(0),
        },
        "drop-claim" => PubSubEvent::DropClaim {
            drop_id: required(payload, &["data", "drop_id"], kind)?,
            drop_instance_id: required(payload, &["data", "drop_instance_id"], kind)?,
        },
        _ => return Ok(None),
    };
    Ok(Some(event))
}

fn notification(kind: &str, payload: &Value) -> Result<Option<PubSubEvent>> {
    if kind != "create-notification" {
        return Ok(None);
    }
    Ok(Some(PubSubEvent::Notification {
        id: required(payload, &["data", "notification", "id"], kind)?,
        kind: text_at(payload, &["data", "notification", "type"]).unwrap_or_default(),
    }))
}

fn stream_state(kind: &str, payload: &Value, channel_id: &str) -> Option<PubSubEvent> {
    let channel_id = channel_id.to_owned();
    match kind {
        "stream-up" => Some(PubSubEvent::StreamUp { channel_id }),
        "stream-down" => Some(PubSubEvent::StreamDown { channel_id }),
        "viewcount" => Some(PubSubEvent::ViewCount { channel_id, viewers: int_at(payload, &["viewers"]).unwrap_or(0) }),
        _ => None,
    }
}

fn broadcast_settings(kind: &str, payload: &Value, channel_id: &str) -> Option<PubSubEvent> {
    if kind != "broadcast_settings_update" {
        return None;
    }
    let channel_id = non_empty(channel_id.to_owned()).or_else(|| text_at(payload, &["channel_id"])).unwrap_or_default();
    Some(PubSubEvent::GameChanged {
        channel_id,
        game_id: text_at(payload, &["game_id"]).unwrap_or_default(),
        game_name: text_at(payload, &["game"]).unwrap_or_default(),
    })
}

/// The topic ID is the user ID here, so every channel comes from the payload.
fn community_points(kind: &str, payload: &Value, now: DateTime<Utc>) -> Result<Option<PubSubEvent>> {
    let event = match kind {
        "claim-available" => PubSubEvent::ClaimAvailable {
            channel_id: required(payload, &["data", "claim", "channel_id"], kind)?,
            claim_id: required(payload, &["data", "claim", "id"], kind)?,
        },
        "points-earned" => {
            let channel_id = first_text(
                payload,
                &[&["data", "channel_id"], &["data", "point_gain", "channel_id"], &["data", "balance", "channel_id"]],
            )
            .ok_or_else(|| missing(kind, "channel_id"))?;
            PubSubEvent::PointsEarned(PointsEarned {
                channel_id,
                total_points: int_at(payload, &["data", "point_gain", "total_points"]).unwrap_or(0),
                reason_code: text_at(payload, &["data", "point_gain", "reason_code"]).unwrap_or_default(),
                balance: int_at(payload, &["data", "balance", "balance"]),
                at: time_at(payload, &["data", "timestamp"]).unwrap_or(now),
            })
        }
        // Unverified shape: without a balance and a channel there is nothing to apply.
        "points-spent" => {
            let channel = first_text(payload, &[&["data", "balance", "channel_id"], &["data", "channel_id"]]);
            match (channel, int_at(payload, &["data", "balance", "balance"])) {
                (Some(channel_id), Some(balance)) => PubSubEvent::PointsSpent { channel_id, balance },
                _ => return Ok(None),
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(event))
}

fn prediction(kind: &str, payload: &Value, channel_id: &str) -> Result<Option<PubSubEvent>> {
    let kind = match kind {
        "event-created" => PredictionUpdateKind::Created,
        "event-updated" => PredictionUpdateKind::Updated,
        "event-locked" => PredictionUpdateKind::Locked,
        "event-ended" => PredictionUpdateKind::Ended,
        other => PredictionUpdateKind::Other(other.to_owned()),
    };
    let Some(event) = at(payload, &["data", "event"]).filter(|event| event.is_object()) else {
        return match kind {
            PredictionUpdateKind::Other(_) => Ok(None),
            _ => Err(missing("prediction message", "event")),
        };
    };
    let id = text_at(event, &["id"]).ok_or_else(|| missing("prediction event", "id"))?;
    let outcomes = at(event, &["outcomes"]).and_then(Value::as_array).map(|list| list.iter().map(outcome).collect());
    let event = PredictionEvent {
        id,
        channel_id: channel_id.to_owned(),
        title: text_at(event, &["title"]).unwrap_or_default(),
        status: PredictionStatus::from_wire(&text_at(event, &["status"]).unwrap_or_default()),
        created_at: time_at(event, &["created_at"]),
        window_seconds: int_at(event, &["prediction_window_seconds"]),
        outcomes: outcomes.unwrap_or_default(),
        winning_outcome_id: first_text(event, &[&["winning_outcome_id"]])
            .or_else(|| first_text(payload, &[&["data", "winning_outcome_id"]])),
    };
    Ok(Some(PubSubEvent::Prediction { kind, event }))
}

fn outcome(value: &Value) -> PredictionOutcome {
    PredictionOutcome {
        id: text_at(value, &["id"]).unwrap_or_default(),
        title: text_at(value, &["title"]).unwrap_or_default(),
        total_points: int_at(value, &["total_points"]).unwrap_or(0),
        total_users: int_at(value, &["total_users"]).unwrap_or(0),
        badge_version: text_at(value, &["badge", "version"]).unwrap_or_default(),
    }
}

/// Unverified shape: anything missing or unknown is no event.
fn prediction_result(kind: &str, payload: &Value) -> Option<PubSubEvent> {
    if kind != "prediction-result" {
        return None;
    }
    let prediction = at(payload, &["data", "prediction"])?;
    let result_kind = match text_at(prediction, &["result", "type"])?.as_str() {
        "WIN" => PredictionResultKind::Win,
        "LOSE" => PredictionResultKind::Lose,
        "REFUND" => PredictionResultKind::Refund,
        _ => return None,
    };
    Some(PubSubEvent::PredictionResult(PredictionResult {
        event_id: first_text(prediction, &[&["event_id"]])?,
        kind: result_kind,
        points_won: int_at(prediction, &["result", "points_won"]),
    }))
}

fn parse_object(text: &str, what: &str) -> Result<Value> {
    let value: Value = serde_json::from_str(text).map_err(|err| FallError::Decode(format!("decode {what}: {err}")))?;
    if value.is_object() { Ok(value) } else { Err(FallError::Decode(format!("decode {what}: not a JSON object"))) }
}

fn missing(what: &str, field: &str) -> FallError {
    FallError::Decode(format!("{what} without {field}"))
}

fn required(value: &Value, path: &[&str], what: &str) -> Result<String> {
    first_text(value, &[path]).ok_or_else(|| missing(what, path.last().copied().unwrap_or_default()))
}

fn at<'a>(value: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(value, |node, key| node.get(key))
}

/// A string, or a number read as text. Null and other types are absent.
fn text_at(value: &Value, path: &[&str]) -> Option<String> {
    match at(value, path)? {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// The first non-empty text among several paths.
fn first_text(value: &Value, paths: &[&[&str]]) -> Option<String> {
    paths.iter().find_map(|path| text_at(value, path).and_then(non_empty))
}

fn non_empty(text: String) -> Option<String> {
    (!text.is_empty()).then_some(text)
}

/// An integer, from a JSON number or a numeric string.
fn int_at(value: &Value, path: &[&str]) -> Option<i64> {
    match at(value, path)? {
        Value::Number(number) => number.as_i64().or_else(|| number.as_f64().map(|float| float as i64)),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// RFC 3339; chrono reads Twitch's nine fractional digits.
fn time_at(value: &Value, path: &[&str]) -> Option<DateTime<Utc>> {
    let text = text_at(value, path)?;
    DateTime::parse_from_rfc3339(&text).ok().map(|time| time.with_timezone(&Utc))
}
