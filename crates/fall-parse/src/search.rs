//! `searchCategories`: every Twitch game whose name matches a search.

use fall_model::Game;
use serde_json::Value;

use crate::game::{parse_game, strip_box_art_template};
use crate::value::{object_at, objects};

/// Reads `searchCategories.edges[].node` as games, in Twitch's order. The name is the
/// `displayName`, as for inventory games, so a priority entry added from a search matches the
/// campaigns of that game. The box art loses its `{width}x{height}` placeholder, so it has the
/// shape of inventory art and the page sizes it the same way. A node without an ID or a name
/// is skipped.
pub fn parse_game_search(data: &Value) -> Vec<Game> {
    let Some(categories) = object_at(data, &["searchCategories"]) else { return Vec::new() };
    objects(categories, "edges")
        .filter_map(|edge| object_at(edge, &["node"]))
        .map(|node| {
            let game = parse_game(node);
            Game { box_art_url: strip_box_art_template(&game.box_art_url), ..game }
        })
        .filter(|game| !game.id.is_empty() && !game.name.is_empty())
        .collect()
}
