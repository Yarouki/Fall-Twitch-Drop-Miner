//! Games and box art.

use fall_model::Game;
use serde_json::Value;

use crate::value::text;

/// Box art extensions whose size suffix is removed, compared case-insensitively.
const BOX_ART_EXTENSIONS: [&str; 3] = [".jpg", ".png", ".gif"];

/// Reads a game object: `id`, `displayName` (not `name`), `slug`, `boxArtURL` with the size
/// suffix removed.
pub fn parse_game(object: &Value) -> Game {
    Game {
        id: text(object, "id"),
        name: text(object, "displayName"),
        slug: text(object, "slug"),
        box_art_url: strip_box_art_size(&text(object, "boxArtURL")),
    }
}

/// Removes `-<W>x<H>` before `.jpg`, `.png` or `.gif` at the end, case-insensitive
/// (regex `(?i)-\d+x\d+(\.(?:jpg|png|gif))$`).
pub fn strip_box_art_size(url: &str) -> String {
    size_suffix_range(url).map_or_else(|| url.to_owned(), |(start, end)| format!("{}{}", &url[..start], &url[end..]))
}

/// Removes the `-{width}x{height}` placeholder a category search puts in its box art address,
/// so the address has the shape of inventory art. Any other address is returned as it is.
pub fn strip_box_art_template(url: &str) -> String {
    url.replace(BOX_ART_TEMPLATE, "")
}

/// The size placeholder in box art addresses from `searchCategories`.
const BOX_ART_TEMPLATE: &str = "-{width}x{height}";

/// Byte range of the `-<W>x<H>` part, when the address ends in it plus a known extension.
fn size_suffix_range(url: &str) -> Option<(usize, usize)> {
    let extension_start = url.len().checked_sub(4)?;
    let extension = url.get(extension_start..)?;
    if !BOX_ART_EXTENSIONS.iter().any(|known| extension.eq_ignore_ascii_case(known)) {
        return None;
    }
    let stem = &url[..extension_start];
    // The suffix cannot hold a dash, so only the last dash can start it.
    let dash = stem.rfind('-')?;
    let (width, height) = stem[dash + 1..].split_once(['x', 'X'])?;
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    (is_number(width) && is_number(height)).then_some((dash, extension_start))
}
