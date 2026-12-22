//! HLS playlists of the watch beat.

use fall_model::{FallError, Result};

/// True when a playlist body is a JSON error (starts with `{` after trimming).
pub fn is_error_body(body: &str) -> bool {
    body.trim().starts_with('{')
}

/// The variant to fetch: the last trimmed `http://` or `https://` line, which is the lowest
/// quality. With `https_only`, lines that are not `https://` addresses are skipped.
/// `FallError::Playlist("playlist has no variant")` when none is left.
pub fn variant_url(master: &str, https_only: bool) -> Result<String> {
    // Twitch lists the best quality first, so the last address is the cheapest to fetch.
    address_lines(master, https_only)
        .last()
        .map(str::to_owned)
        .ok_or_else(|| FallError::Playlist("playlist has no variant".to_owned()))
}

/// Every trimmed `http://` or `https://` line, in order. With `https_only`, only `https://`.
pub fn segment_urls(variant: &str, https_only: bool) -> Vec<String> {
    address_lines(variant, https_only).map(str::to_owned).collect()
}

/// The `BROADCAST-ID` attribute of the master playlist's `#EXT-X-TWITCH-INFO` line: the
/// broadcast the variant belongs to. `None` unless it is a non-empty run of digits.
pub fn broadcast_id(master: &str) -> Option<String> {
    const MARKER: &str = "BROADCAST-ID=\"";
    let info = master.split('\n').map(str::trim).find_map(|line| line.strip_prefix("#EXT-X-TWITCH-INFO:"))?;
    let at = info.match_indices(MARKER).find(|(at, _)| *at == 0 || info[..*at].ends_with(','))?.0;
    let value = info[at + MARKER.len()..].split('"').next()?;
    (!value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())).then(|| value.to_owned())
}

/// `https://` and `http://` lines, or only `https://` lines when `https_only`.
fn address_lines(playlist: &str, https_only: bool) -> impl Iterator<Item = &str> {
    playlist
        .split('\n')
        .map(str::trim)
        .filter(move |line| line.starts_with("https://") || (!https_only && line.starts_with("http://")))
}
