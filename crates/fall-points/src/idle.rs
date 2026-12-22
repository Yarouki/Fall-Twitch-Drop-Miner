//! Choosing an idle-list channel. The order of the list is the priority. Pure.

use std::collections::HashMap;

use fall_model::Channel;

/// The first online channel in list order. `streams` is keyed by lowercase login.
pub fn first_online(idle_list: &[String], streams: &HashMap<String, Channel>) -> Option<Channel> {
    idle_list.iter().find_map(|login| online_channel(login, streams))
}

/// Logins ranked above `current` in the list, in order. Empty when `current` is first or
/// not in the list.
pub fn logins_above(idle_list: &[String], current: &str) -> Vec<String> {
    let Some(position) = position_of(idle_list, current) else {
        return Vec::new();
    };
    idle_list[..position].to_vec()
}

/// The next online channel after `current`, wrapping around; `None` when no other channel
/// is online. Backs the manual "next idle channel" action.
pub fn next_online(idle_list: &[String], current: Option<&str>, streams: &HashMap<String, Channel>) -> Option<Channel> {
    let Some(position) = current.and_then(|current| position_of(idle_list, current)) else {
        return first_online(idle_list, streams);
    };
    let after = idle_list.iter().skip(position + 1);
    let before = idle_list.iter().take(position);
    after.chain(before).find_map(|login| online_channel(login, streams))
}

/// The list stores lowercase logins, but a login typed by hand may still carry capitals.
fn position_of(idle_list: &[String], login: &str) -> Option<usize> {
    idle_list.iter().position(|entry| entry.eq_ignore_ascii_case(login))
}

fn online_channel(login: &str, streams: &HashMap<String, Channel>) -> Option<Channel> {
    streams.get(&login.to_lowercase()).filter(|channel| channel.online).cloned()
}
