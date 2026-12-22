//! Topic bookkeeping for one connection.

use std::collections::BTreeSet;

use fall_model::Topic;

/// What to send to move from the submitted set to the wanted set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TopicDiff {
    /// Submitted but no longer wanted, sorted. Sent first.
    pub unlisten: Vec<Topic>,
    /// Wanted but not yet submitted, sorted.
    pub listen: Vec<Topic>,
}

/// The difference between what this connection submitted and what is wanted. After a
/// reconnect `submitted` is empty, so every topic is listened again.
pub fn diff(submitted: &BTreeSet<Topic>, wanted: &BTreeSet<Topic>) -> TopicDiff {
    TopicDiff {
        unlisten: sorted_by_wire(submitted.difference(wanted)),
        listen: sorted_by_wire(wanted.difference(submitted)),
    }
}

/// Sorted by the text on the wire, so the frames always go out in the same order.
fn sorted_by_wire<'a>(topics: impl Iterator<Item = &'a Topic>) -> Vec<Topic> {
    let mut list: Vec<Topic> = topics.cloned().collect();
    list.sort_by_cached_key(Topic::wire);
    list
}
