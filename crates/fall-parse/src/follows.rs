//! The channels an account follows, one page at a time.
//!
//! Two answers carry them. The persisted `ChannelFollows` operation nests the list under
//! `user`; the raw query Fall falls back to asks for `currentUser`. Both have
//! `follows.edges[]` with a `cursor` and a `node`, and `pageInfo`.
//!
//! Neither answer says which channels are live: the persisted one carried no `stream` in a
//! live read on 2026-12-21. A `users(logins:)` query answers that, and
//! [`parse_live_viewers`] reads it.

use std::collections::HashMap;

use fall_model::channel::normalize_login;
use fall_model::{ChannelFace, FollowedChannel, Profile};
use serde_json::Value;

use crate::value::{int_of, object_at, objects, text};

/// One page of followed channels and where the next one starts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FollowsPage {
    pub channels: Vec<FollowedChannel>,
    /// The cursor of the last edge when Twitch says another page follows. Without a
    /// `pageInfo` the last cursor is kept, and the caller stops when a page brings nothing new.
    pub next_cursor: Option<String>,
}

/// Reads one page, or `None` when the answer has no `follows` object under `user` or
/// `currentUser`, which is how a query of the wrong shape or a refused token answers. A node
/// whose login is not a Twitch login is skipped; the login is lowercased. `live` is false; the
/// caller sets it from [`parse_live_viewers`].
pub fn parse_follows_page(data: &Value) -> Option<FollowsPage> {
    let follows = object_at(data, &["user", "follows"]).or_else(|| object_at(data, &["currentUser", "follows"]))?;
    let edges: Vec<&Value> = objects(follows, "edges").collect();
    let channels = edges
        .iter()
        .filter_map(|edge| object_at(edge, &["node"]))
        .filter_map(|node| {
            let raw = text(node, "login");
            // `normalize_login` also accepts a channel address; a login Twitch sends must
            // already be the bare login, so anything it had to cut away is refused.
            let login = normalize_login(&raw).filter(|login| *login == raw.to_lowercase())?;
            Some(FollowedChannel {
                id: text(node, "id"),
                display_name: non_empty(text(node, "displayName")).unwrap_or_else(|| login.clone()),
                login,
                profile_image_url: text(node, "profileImageURL"),
                live: false,
                viewers: 0,
            })
        })
        .collect();
    let last_cursor = edges.last().map(|edge| text(edge, "cursor")).and_then(non_empty);
    let has_next = object_at(follows, &["pageInfo"])
        .and_then(|info| info.get("hasNextPage"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    Some(FollowsPage { channels, next_cursor: last_cursor.filter(|_| has_next) })
}

/// The viewer count of every user of a `users(logins:)` answer that carries a `stream` object,
/// keyed by lowercase login, or `None` when the answer has no `users` list. Twitch answers
/// `null` in place of a login it does not know, such as a renamed or banned channel, so those
/// entries are skipped. A stream without a count is live with 0 viewers.
pub fn parse_live_viewers(data: &Value) -> Option<HashMap<String, i64>> {
    let users = data.get("users")?.as_array()?;
    let live = users
        .iter()
        .filter_map(|user| {
            let stream = object_at(user, &["stream"])?;
            Some((text(user, "login").to_lowercase(), int_of(&stream["viewersCount"]).max(0)))
        })
        .filter(|(login, _)| !login.is_empty())
        .collect();
    Some(live)
}

/// Every channel of the two `users` lists of a faces answer, each once, or `None` when it has
/// neither. Twitch answers `null` in place of a channel it does not know, so those are skipped.
pub fn parse_channel_faces(data: &Value) -> Option<Vec<ChannelFace>> {
    let lists = [data.get("byId"), data.get("byLogin")].map(|list| list.and_then(Value::as_array));
    if lists.iter().all(Option::is_none) {
        return None;
    }
    let mut faces: Vec<ChannelFace> = Vec::new();
    for user in lists.into_iter().flatten().flatten().filter(|user| user.is_object()) {
        let login = text(user, "login");
        let face = ChannelFace {
            id: text(user, "id"),
            display_name: non_empty(text(user, "displayName")).unwrap_or_else(|| login.clone()),
            login: login.to_lowercase(),
            profile_image_url: text(user, "profileImageURL"),
        };
        if !face.id.is_empty() && !faces.iter().any(|known| known.id == face.id) {
            faces.push(face);
        }
    }
    Some(faces)
}

/// The display name and picture of a `user(login:)` answer, or `None` when it has no user. The
/// login stands in for a missing display name.
pub fn parse_profile(data: &Value) -> Option<Profile> {
    let user = object_at(data, &["user"])?;
    Some(Profile {
        display_name: non_empty(text(user, "displayName")).unwrap_or_else(|| text(user, "login")),
        profile_image_url: text(user, "profileImageURL"),
    })
}

fn non_empty(text: String) -> Option<String> {
    (!text.is_empty()).then_some(text)
}
