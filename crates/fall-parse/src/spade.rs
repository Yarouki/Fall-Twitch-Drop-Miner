//! Where Twitch's player sends its `minute-watched` events. A channel page names the beacon
//! address itself or loads a settings script that does.

use std::sync::LazyLock;

use regex::Regex;

/// `"beacon_url": "<address>"`, with or without the underscore and the space.
static BEACON: LazyLock<Regex> = LazyLock::new(|| {
    // A literal pattern, so building it cannot fail.
    Regex::new(r#"(?i)"beacon_?url": ?"(https?://[^"]+)""#).expect("the beacon pattern is valid")
});

/// `src="<host>/config/settings.<32 hex>.js"`. Only a local server needs the optional
/// port.
static SETTINGS_SCRIPT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)src="(https?://[\w.-]+(?::\d+)?/config/settings\.[0-9a-f]{32}\.js)""#)
        .expect("the settings script pattern is valid")
});

/// The first beacon address in a page or script. The scheme is not judged here: the caller
/// refuses anything but `https://`.
pub fn beacon_url(text: &str) -> Option<String> {
    BEACON.captures(text).map(|found| found[1].to_owned())
}

/// The settings script a channel page loads, which names the beacon when the page does not.
pub fn settings_script_url(html: &str) -> Option<String> {
    SETTINGS_SCRIPT.captures(html).map(|found| found[1].to_owned())
}
