//! The topic set the engine asks PubSub for. Pure.

use std::collections::BTreeSet;

use fall_model::pubsub::MAX_TRACKED_CHANNELS;
use fall_model::{Channel, PointsSettings, Topic};

/// The four user topics, two per tracked channel, and the watched channel's predictions topic.
/// Predictions only while `make_predictions` is on; the budget in `fall_model::pubsub` reserves
/// the slot anyway.
pub fn wanted_topics(
    user_id: &str,
    tracked: &[Channel],
    watched: Option<&Channel>,
    points: &PointsSettings,
) -> BTreeSet<Topic> {
    let mut topics = BTreeSet::new();
    if !user_id.is_empty() {
        topics.extend(Topic::user_topics(user_id));
    }
    // The watched channel comes first so the cap never evicts it.
    let mut channel_ids: Vec<&str> = Vec::with_capacity(MAX_TRACKED_CHANNELS);
    for id in watched.into_iter().chain(tracked).map(|channel| channel.id.as_str()) {
        if channel_ids.len() == MAX_TRACKED_CHANNELS {
            break;
        }
        if !id.is_empty() && !channel_ids.contains(&id) {
            channel_ids.push(id);
        }
    }
    for id in channel_ids {
        topics.extend(Topic::tracked_channel_topics(id));
    }
    if let Some(channel) = watched.filter(|channel| !channel.id.is_empty() && points.make_predictions) {
        topics.extend(Topic::watched_channel_topics(&channel.id));
    }
    topics
}
