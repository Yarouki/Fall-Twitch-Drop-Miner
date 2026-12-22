//! Finds any live channel for the campaigns, in pick order.

use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use fall_model::{Campaign, Channel, FallError, Logger, Result, TwitchApi};

use crate::channels::{allow_list, pick_not_silent};
use crate::jobs::scan::{ScanCache, directory};
use crate::rules;

/// For each campaign (already in pick order, each with an earnable drop): allow-list live
/// channels, `pick_not_silent`; else the game directory (20, by viewers), allow-list filter,
/// `pick_not_silent`. Per-campaign errors log at CALL; when nothing is found the last error is
/// returned.
pub async fn run(
    api: Arc<dyn TwitchApi>,
    log: Logger,
    campaigns: Vec<Campaign>,
    silent_until: HashMap<String, DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Result<Option<(Channel, String)>> {
    let pick = Pick { api: api.as_ref(), log: &log, silent_until: &silent_until, now };
    let mut cache = ScanCache::default();
    let mut last_error: Option<FallError> = None;
    let mut tried = 0;
    for campaign in campaigns.iter().filter(|c| rules::can_earn(c, now)) {
        tried += 1;
        match pick.channel(campaign, &mut cache).await {
            Ok(Some(channel)) => return Ok(Some((channel, campaign.id.clone()))),
            Ok(None) => {}
            Err(error) => {
                log.call(format!("channel scan: {} failed: {error}", campaign.game.name));
                last_error = Some(error);
            }
        }
    }
    match last_error {
        Some(error) => {
            log.call(format!("channel scan: {tried} campaign(s) tried, last error: {error}"));
            Err(error)
        }
        None => {
            log.call(format!("channel scan: {tried} campaign(s) tried, no live stream"));
            Ok(None)
        }
    }
}

struct Pick<'a> {
    api: &'a dyn TwitchApi,
    log: &'a Logger,
    silent_until: &'a HashMap<String, DateTime<Utc>>,
    now: DateTime<Utc>,
}

impl Pick<'_> {
    /// One campaign's channel: the allow list first, then the directory filtered to the list.
    async fn channel(&self, campaign: &Campaign, cache: &mut ScanCache) -> Result<Option<Channel>> {
        if allow_list(campaign).is_some() {
            cache.load_viewers(self.api, self.log, &[campaign]).await;
            let live = cache.allowed_live_channels(self.api, campaign).await?;
            if let Some(channel) = pick_not_silent(&live, self.silent_until, self.now) {
                return Ok(Some(channel));
            }
        }
        if campaign.game.slug.is_empty() {
            return Ok(None);
        }
        let mut channels: Vec<Channel> = directory(self.api, &campaign.game.slug)
            .await?
            .into_iter()
            .map(|channel| Channel { game: campaign.game.clone(), acl: false, ..channel })
            .collect();
        // An allow-list campaign is earned on its own channels only.
        if let Some(list) = allow_list(campaign) {
            channels = channels
                .into_iter()
                .filter(|ch| list.iter().any(|allowed| !allowed.id.is_empty() && allowed.id == ch.id))
                .map(|ch| Channel { acl: true, ..ch })
                .collect();
        }
        Ok(pick_not_silent(&channels, self.silent_until, self.now))
    }
}
