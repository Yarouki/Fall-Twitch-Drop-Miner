//! Gathering tracked channels.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use fall_model::channel::normalize_login;
use fall_model::pubsub::MAX_TRACKED_CHANNELS;
use fall_model::{Campaign, Channel, FallError, Logger, Result, TwitchApi};
use futures_util::future::join_all;

use crate::channels::allow_list;
use crate::consts::{
    ALLOW_LIST_COUNT_LIMIT, ALLOW_LIST_LIMIT, DIRECTORY_KEEP, DIRECTORY_SIZE, MAX_SCAN_CANDIDATES, SCAN_BATCH,
    VIEWER_COUNT_TIMEOUT,
};

/// Per-campaign scan facts for the stranded-campaign warning.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanReport {
    /// Campaign ID to why it has no channel: `the directory named none` or `none of the K
    /// white-listed channel(s) were live`.
    pub stranded: HashMap<String, String>,
    /// Campaigns whose scan request failed (not counted as stranded).
    pub failed: Vec<String>,
    /// Channel ID to viewers, for every channel the scan saw live, tracked or not.
    pub viewers: HashMap<String, i64>,
}

impl ScanReport {
    /// Gives a live channel the viewers this scan counted. A channel the scan did not see, or saw
    /// without a count, keeps the number it has: the live events may be newer.
    pub(crate) fn count_again(&self, channel: &mut Channel) {
        if let Some(viewers) = self.viewers.get(&channel.id).filter(|viewers| channel.online && **viewers > 0) {
            channel.viewers = *viewers;
        }
    }
}

/// What a scan learned once and reuses: each game's directory and each long allow list's viewer
/// counts are asked once per scan.
#[derive(Default)]
pub(crate) struct ScanCache {
    directories: HashMap<String, Vec<Channel>>,
    /// Lowercase login to viewers, for the live channels of the long allow lists.
    viewers: HashMap<String, i64>,
    /// Lowercase logins Twitch answered the viewer question for, live or not.
    counted: HashSet<String>,
    /// Lowercase logins whose count failed. They are not asked again in this scan.
    uncounted: HashSet<String>,
}

/// The logins of an allow list, without what Twitch would not accept as one.
fn logins(list: &[Channel]) -> impl Iterator<Item = String> {
    list.iter().filter_map(|channel| normalize_login(&channel.login))
}

impl ScanCache {
    /// Asks how many viewers the channels of every allow list longer than `ALLOW_LIST_LIMIT`
    /// have, so [`Self::candidates`] can cut the list to its busiest.
    pub(crate) async fn load_viewers(&mut self, api: &dyn TwitchApi, log: &Logger, campaigns: &[&Campaign]) {
        let mut pending: Vec<String> = campaigns
            .iter()
            .filter_map(|campaign| allow_list(campaign))
            .filter(|list| list.len() > ALLOW_LIST_LIMIT)
            .flat_map(|list| logins(list).take(ALLOW_LIST_COUNT_LIMIT))
            .filter(|login| !self.counted.contains(login) && !self.uncounted.contains(login))
            .collect();
        pending.sort_unstable();
        pending.dedup();
        if pending.is_empty() {
            return;
        }
        let answer = tokio::time::timeout(VIEWER_COUNT_TIMEOUT, api.live_viewers(&pending))
            .await
            .unwrap_or_else(|_| Err(FallError::Timeout("counting viewers".into())));
        match answer {
            Ok(live) => {
                self.viewers.extend(live);
                self.counted.extend(pending);
            }
            Err(error) => {
                log.warn(format!(
                    "could not count the viewers of {} allowed channel(s), checking the first {ALLOW_LIST_LIMIT} of \
                     each list: {error}",
                    pending.len()
                ));
                self.uncounted.extend(pending);
            }
        }
    }

    /// How many channels of `list`, from its start, can become a candidate.
    fn reach(&self, list: &[Channel]) -> usize {
        if list.len() <= ALLOW_LIST_LIMIT {
            return list.len();
        }
        if logins(list).take(ALLOW_LIST_COUNT_LIMIT).all(|login| self.counted.contains(&login)) {
            return list.len().min(ALLOW_LIST_COUNT_LIMIT);
        }
        ALLOW_LIST_LIMIT
    }

    /// The logins whose streams are read: a short list whole, a long one cut to its
    /// `ALLOW_LIST_LIMIT` busiest live channels, or to its first ones when the count failed.
    fn candidates(&self, list: &[Channel]) -> Vec<String> {
        if self.reach(list) <= ALLOW_LIST_LIMIT {
            return logins(list).take(ALLOW_LIST_LIMIT).collect();
        }
        let mut live: Vec<(i64, String)> =
            logins(list).filter_map(|login| Some((*self.viewers.get(&login)?, login))).collect();
        live.sort_by_key(|(viewers, _)| Reverse(*viewers));
        live.into_iter().take(ALLOW_LIST_LIMIT).map(|(_, login)| login).collect()
    }

    /// The live channels of a campaign's allow list, busiest first. Each gets the campaign's
    /// game and `acl = true`.
    pub(crate) async fn allowed_live_channels(&self, api: &dyn TwitchApi, campaign: &Campaign) -> Result<Vec<Channel>> {
        let candidates = self.candidates(allow_list(campaign).unwrap_or_default());
        if candidates.is_empty() {
            return Ok(Vec::new());
        }
        let streams = api.streams(&candidates).await?;
        let mut live: Vec<Channel> = candidates
            .iter()
            .filter_map(|login| streams.get(login).filter(|channel| channel.online).cloned())
            .map(|channel| Channel { game: campaign.game.clone(), acl: true, ..channel })
            .collect();
        live.sort_by_key(|channel| Reverse(channel.viewers));
        Ok(live)
    }
}

/// A game's directory, busiest first.
pub(crate) async fn directory(api: &dyn TwitchApi, slug: &str) -> Result<Vec<Channel>> {
    let mut channels = api.game_directory(slug, DIRECTORY_SIZE).await?;
    channels.sort_by_key(|c| Reverse(c.viewers));
    Ok(channels)
}

/// One campaign's candidates, or the error of its own request.
struct Entry<'a> {
    campaign: &'a Campaign,
    outcome: Result<Vec<Channel>>,
}

/// Walks `scanned` 8 campaigns at a time until `MAX_SCAN_CANDIDATES`: allow-list campaigns check
/// their 20 busiest channels in one batch, others share one directory walk per slug cut to the 3
/// busiest. Then [`share_places`], at most `MAX_TRACKED_CHANNELS` including `watched`.
pub async fn gather_channels(
    api: Arc<dyn TwitchApi>,
    log: &Logger,
    campaigns: &[Campaign],
    scanned: &[String],
    watched: Option<&Channel>,
) -> (Vec<Channel>, ScanReport) {
    let scanned: Vec<&Campaign> = scanned.iter().filter_map(|id| campaigns.iter().find(|c| &c.id == id)).collect();
    let mut cache = ScanCache::default();
    let mut entries: Vec<Entry<'_>> = Vec::new();
    let mut candidate_ids: HashSet<String> = HashSet::new();
    for batch in scanned.chunks(SCAN_BATCH) {
        if candidate_ids.len() >= MAX_SCAN_CANDIDATES {
            break;
        }
        cache.load_viewers(api.as_ref(), log, batch).await;
        for entry in scan_batch(api.as_ref(), batch, &mut cache).await {
            if let Ok(channels) = &entry.outcome {
                candidate_ids.extend(channels.iter().map(|c| c.id.clone()));
            }
            entries.push(entry);
        }
    }
    let mut report = ScanReport::default();
    for entry in &entries {
        if let Err(error) = &entry.outcome {
            log.warn(format!("channel scan for {} failed: {error}", entry.campaign.game.name));
            report.failed.push(entry.campaign.id.clone());
        }
    }

    let live: Vec<&[Channel]> = entries.iter().map(|e| e.outcome.as_deref().unwrap_or_default()).collect();
    let mut fresh = share_places(&live);

    let walked = cache.directories.values().flatten();
    let listed = entries.iter().filter_map(|e| e.outcome.as_ref().ok()).flatten();
    report.viewers = walked.chain(listed).map(|channel| (channel.id.clone(), channel.viewers)).collect();
    if let Some(watched) = watched {
        let mut watched = watched.clone();
        report.count_again(&mut watched);
        keep_watched(&mut fresh, &watched);
    }

    // A campaign whose channels only found no place has channels, so it is not stranded.
    for entry in entries.iter().filter(|e| e.outcome.as_ref().is_ok_and(Vec::is_empty)) {
        report.stranded.insert(entry.campaign.id.clone(), stranded_reason(entry.campaign, &cache));
    }
    (fresh, report)
}

/// Fills the tracked set from each campaign's channels, busiest first and in campaign order:
/// first `DIRECTORY_KEEP` for every campaign, then the rest while there is room. One long allow
/// list would otherwise take the places of every campaign behind it.
fn share_places(live: &[&[Channel]]) -> Vec<Channel> {
    let first = live.iter().flat_map(|channels| channels.iter().take(DIRECTORY_KEEP));
    let rest = live.iter().flat_map(|channels| channels.iter().skip(DIRECTORY_KEEP));
    let mut placed: Vec<Channel> = Vec::new();
    for channel in first.chain(rest) {
        if placed.len() < MAX_TRACKED_CHANNELS && !placed.iter().any(|c| c.id == channel.id) {
            placed.push(channel.clone());
        }
    }
    placed
}

/// The watched channel stays tracked even when the scan missed it; it takes the place of
/// the last scanned channel when the set is full.
pub(crate) fn keep_watched(fresh: &mut Vec<Channel>, watched: &Channel) {
    if let Some(existing) = fresh.iter_mut().find(|c| c.id == watched.id) {
        // The live events keep the watched channel current.
        *existing = watched.clone();
        return;
    }
    if fresh.len() >= MAX_TRACKED_CHANNELS {
        fresh.pop();
    }
    fresh.push(watched.clone());
}

fn stranded_reason(campaign: &Campaign, cache: &ScanCache) -> String {
    match allow_list(campaign) {
        Some(list) => {
            let reach = cache.reach(list);
            let asked =
                if reach == list.len() { reach.to_string() } else { format!("first {reach} of {}", list.len()) };
            format!("none of the {asked} white-listed channel(s) were live")
        }
        None => "the directory named none".to_owned(),
    }
}

/// The requests of one batch travel together; campaigns of one game share one walk.
async fn scan_batch<'a>(api: &dyn TwitchApi, batch: &[&'a Campaign], cache: &mut ScanCache) -> Vec<Entry<'a>> {
    let mut slugs: Vec<String> = Vec::new();
    for campaign in batch.iter().filter(|c| allow_list(c).is_none()) {
        let slug = &campaign.game.slug;
        if !slug.is_empty() && !cache.directories.contains_key(slug) && !slugs.contains(slug) {
            slugs.push(slug.clone());
        }
    }
    let lists = &*cache;
    let allow_calls = batch.iter().filter(|c| allow_list(c).is_some()).map(|c| lists.allowed_live_channels(api, c));
    let walk_calls = slugs.iter().map(|slug| directory(api, slug));
    let (allowed, walks) = tokio::join!(join_all(allow_calls), join_all(walk_calls));
    let mut walk_errors: HashMap<String, FallError> = HashMap::new();
    for (slug, walk) in slugs.into_iter().zip(walks) {
        match walk {
            Ok(channels) => {
                cache.directories.insert(slug, channels);
            }
            Err(error) => {
                walk_errors.insert(slug, error);
            }
        }
    }
    let mut allowed = allowed.into_iter();
    batch
        .iter()
        .map(|campaign| {
            let outcome = if allow_list(campaign).is_some() {
                allowed.next().unwrap_or_else(|| Ok(Vec::new()))
            } else if campaign.game.slug.is_empty() {
                Ok(Vec::new())
            } else if let Some(channels) = cache.directories.get(&campaign.game.slug) {
                let busiest = channels.iter().take(DIRECTORY_KEEP);
                Ok(busiest.map(|c| Channel { game: campaign.game.clone(), ..c.clone() }).collect())
            } else {
                Err(walk_errors.get(&campaign.game.slug).cloned().unwrap_or(FallError::Cancelled))
            };
            Entry { campaign, outcome }
        })
        .collect()
}
