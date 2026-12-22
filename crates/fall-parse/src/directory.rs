//! `DirectoryPage_Game`: the live channels of a game.

use fall_model::Channel;
use serde_json::Value;

use crate::game::parse_game;
use crate::value::{flex_id, int_of, object_at, objects, text};

/// Reads `game.streams.edges[].node`: broadcaster ID, login, display name, the stream's game,
/// `viewersCount` and the node's own `id`, which is the broadcast. Every channel is online. A null `game` is an empty list; an edge
/// without a broadcaster is skipped.
pub fn parse_game_directory(data: &Value) -> Vec<Channel> {
    let Some(streams) = object_at(data, &["game", "streams"]) else { return Vec::new() };
    objects(streams, "edges")
        .filter_map(|edge| object_at(edge, &["node"]))
        .filter_map(|node| {
            let broadcaster = object_at(node, &["broadcaster"])?;
            Some(Channel {
                id: text(broadcaster, "id"),
                login: text(broadcaster, "login"),
                display_name: text(broadcaster, "displayName"),
                game: parse_game(&node["game"]),
                viewers: int_of(&node["viewersCount"]),
                online: true,
                acl: false,
                broadcast_id: flex_id(&node["id"]),
            })
        })
        .collect()
}
