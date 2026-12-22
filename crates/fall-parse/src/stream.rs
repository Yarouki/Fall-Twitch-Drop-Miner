//! `VideoPlayerStreamInfoOverlayChannel`: one channel's stream state.

use fall_model::Channel;
use serde_json::Value;

use crate::game::parse_game;
use crate::value::{flex_id, int_of, object_at, text};

/// Reads `user`: ID, login, display name, `stream` (non-null means online),
/// `stream.viewersCount`, `stream.game` and `stream.id` (the broadcast). `None` when `user` is null. The login keeps
/// Twitch's spelling; a caller that keys by login lowercases it.
pub fn parse_stream_info(data: &Value) -> Option<Channel> {
    let user = object_at(data, &["user"])?;
    let mut channel = Channel {
        id: text(user, "id"),
        login: text(user, "login"),
        display_name: text(user, "displayName"),
        ..Channel::default()
    };
    if let Some(stream) = object_at(user, &["stream"]) {
        channel.online = true;
        channel.viewers = int_of(&stream["viewersCount"]);
        channel.game = parse_game(&stream["game"]);
        channel.broadcast_id = flex_id(&stream["id"]);
    }
    Some(channel)
}
