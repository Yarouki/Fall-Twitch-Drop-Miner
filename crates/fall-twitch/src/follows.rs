//! The channels the signed-in account follows, read page by page.

use std::collections::HashSet;

use fall_model::{FallError, FollowedChannel, Result};
use fall_parse::follows::{FollowsPage, parse_follows_page};
use serde_json::Value;

use crate::gql::GqlTransport;
use crate::ops;

/// Which of the two requests reads the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    /// The persisted `ChannelFollows` operation the web client sends.
    Persisted,
    /// The raw `currentUser.follows` query.
    Raw,
}

impl Source {
    fn operation(self, cursor: Option<&str>) -> Value {
        match self {
            Self::Persisted => ops::persisted(ops::CHANNEL_FOLLOWS, Some(ops::channel_follows_vars(cursor))),
            Self::Raw => ops::raw(ops::FOLLOWS, ops::follows_vars(cursor)),
        }
    }
}

/// Every followed channel, newest follow first, each once. The persisted operation goes first;
/// when Twitch no longer knows its hash, or its answer has no list Fall can read, the raw query
/// reads the list from the start.
pub async fn fetch_followed(gql: &GqlTransport) -> Result<Vec<FollowedChannel>> {
    match collect(gql, Source::Persisted).await {
        Err(error) if falls_back(&error) => collect(gql, Source::Raw).await,
        answer => answer,
    }
}

/// A rotated hash or an answer of another shape. A 401 or a network failure would fail the
/// raw query the same way, so those are returned as they are.
fn falls_back(error: &FallError) -> bool {
    match error {
        FallError::Gql { messages, .. } => messages.iter().any(|message| message.contains("PersistedQueryNotFound")),
        FallError::Decode(_) => true,
        _ => false,
    }
}

/// Reads pages until Twitch names no next one, the next cursor is the one just sent (Twitch
/// ignored it and would repeat the page forever), or `FOLLOWS_MAX_PAGES` were read.
async fn collect(gql: &GqlTransport, source: Source) -> Result<Vec<FollowedChannel>> {
    let mut channels = Vec::new();
    let mut seen = HashSet::new();
    let mut cursor: Option<String> = None;
    for _ in 0..ops::FOLLOWS_MAX_PAGES {
        let data = gql.post_one(source.operation(cursor.as_deref())).await?;
        let FollowsPage { channels: page, next_cursor } = parse_follows_page(&data)
            .ok_or_else(|| FallError::Decode("the followed channels answer has no list of follows.".into()))?;
        channels.extend(page.into_iter().filter(|channel| seen.insert(key(channel))));
        if next_cursor.is_none() || next_cursor == cursor {
            break;
        }
        cursor = next_cursor;
    }
    Ok(channels)
}

/// The channel ID, or the login when an answer names no ID.
fn key(channel: &FollowedChannel) -> String {
    if channel.id.is_empty() { format!("login:{}", channel.login) } else { channel.id.clone() }
}
