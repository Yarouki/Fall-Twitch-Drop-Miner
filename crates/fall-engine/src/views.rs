//! DTOs for the Tauri commands, built from a [`Snapshot`]. Pure. Store-backed numbers (claim
//! counts, today's points) are passed in.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use fall_model::campaign::REWARD_SEPARATOR;
use fall_model::dto::{
    CampaignState, CampaignView, CampaignsResponse, ChannelBalanceView, ChannelBalancesResponse, ChannelGameView,
    ChannelView, ChestView, ClaimView, ClaimsResponse, DropAtRisk, GameView, GamesResponse, IdleChannelView,
    OpenPredictionView, PointsChannelView, PointsStatus, QueueEntry, SignInInfo, Status, WatchMode, WatchReason,
};
use fall_model::points::BalanceRecord;
use fall_model::store::{ClaimCounts, ClaimRecord};
use fall_model::{Campaign, Drop, Game};

use crate::claims::reward_image;
use crate::consts::{QUEUE_PREVIEW, RISK_WINDOW};
use crate::ranking::queue_priority_rank;
use crate::rules;
use crate::snapshot::Snapshot;

/// `get_status`. `queue` and `slack_minutes` use `last_refresh`, not `now`.
pub fn status(snapshot: &Snapshot, counts: ClaimCounts, now: DateTime<Utc>) -> Status {
    let identity = snapshot.identity.clone().unwrap_or_default();
    let (queue, queue_total) = queue(snapshot);
    let for_points = for_points(snapshot);
    Status {
        state: snapshot.state,
        detail: snapshot.detail.clone(),
        login: identity.login,
        user_id: identity.user_id,
        channel: snapshot.channel.clone(),
        campaign: snapshot.campaign.clone().filter(|_| !for_points).map(|campaign| {
            let finishable = rules::campaign_finishable(&campaign, now);
            CampaignState { campaign, finishable }
        }),
        // A pause and a failed beat forget the drop and keep the campaign. The page goes on showing
        // the drop that comes next then, instead of a campaign with nothing left to earn.
        drop: snapshot.drop.clone().or_else(|| next_earnable(snapshot, now)).filter(|_| !for_points),
        queue,
        queue_total,
        hold_reason: snapshot.hold_reason,
        stopped: snapshot.stopped,
        running: snapshot.running,
        signed_in: snapshot.signed_in,
        claimed_total: counts.total,
        claimed_today: counts.today,
        last_heartbeat: snapshot.last_heartbeat,
        last_refresh: snapshot.last_refresh,
        last_error: snapshot.last_error.clone(),
        settings: snapshot.settings.clone(),
        channels: channel_views(snapshot),
        watch_mode: snapshot.watch_mode,
        watch_reason: snapshot.watch_reason,
        points_first: snapshot.points_settings.points_first,
        drop_at_risk: drop_at_risk(snapshot, now),
    }
}

/// Fall collects points or waits to. The engine knows which campaign comes next all the time; the
/// page shows one as being earned only while this is false.
fn for_points(snapshot: &Snapshot) -> bool {
    snapshot.watch_mode == WatchMode::Points
        || snapshot.watch_reason == WatchReason::Waiting
        || snapshot.stopped && snapshot.points_settings.points_first
}

/// While points come before drops: the drop that has to be started first to be finished, when that
/// is within [`RISK_WINDOW`]. Only drops the person would miss count: of the campaign that is
/// next, of a game on the priority list, or with minutes on them already.
fn drop_at_risk(snapshot: &Snapshot, now: DateTime<Utc>) -> Option<DropAtRisk> {
    let points_ahead = matches!(
        snapshot.watch_reason,
        WatchReason::ByHand | WatchReason::BeforeDrops | WatchReason::PointsFirst | WatchReason::Waiting
    );
    if !points_ahead {
        return None;
    }
    let next = snapshot.campaign.as_ref().map(|campaign| campaign.id.as_str());
    let ranked = snapshot.ranked.iter().filter_map(|id| find(snapshot, id)).filter(|c| rules::can_earn(c, now));
    ranked
        .flat_map(|campaign| campaign.drops.iter().map(move |drop| (campaign, drop)))
        .filter(|(_, drop)| drop.starts_at <= now && !rules::drop_done(drop) && rules::drop_remaining(drop) > 0)
        .filter(|(campaign, drop)| rules::drop_finishable(campaign, drop, now))
        .filter(|(campaign, drop)| {
            next == Some(campaign.id.as_str())
                || drop.current_minutes > 0
                || queue_priority_rank(&snapshot.settings.priority, &campaign.game.name) > 0
        })
        .map(|(campaign, drop)| (rules::slack(campaign, drop, now), drop))
        .filter(|(slack, _)| *slack < RISK_WINDOW)
        .min_by_key(|(slack, _)| *slack)
        .map(|(slack, drop)| DropAtRisk { drop: drop.clone(), switch_by: now + slack })
}

/// `get_sign_in`: whether a token is stored, since when, and whether Twitch refused it.
pub fn sign_in_info(snapshot: &Snapshot) -> SignInInfo {
    SignInInfo {
        signed_in: snapshot.signed_in && !snapshot.token_rejected,
        updated_at: snapshot.token_updated_at,
        token_rejected: snapshot.token_rejected,
    }
}

fn next_earnable(snapshot: &Snapshot, now: DateTime<Utc>) -> Option<Drop> {
    snapshot.campaign.as_ref().and_then(|campaign| rules::earnable_drop(campaign, now)).cloned()
}

fn find<'a>(snapshot: &'a Snapshot, id: &str) -> Option<&'a Campaign> {
    snapshot.inventory.iter().find(|campaign| campaign.id == id)
}

/// The first `QUEUE_PREVIEW` games of the ranking and how many games it holds. The priority list
/// orders games, so a game is one row however many campaigns it runs.
pub fn queue(snapshot: &Snapshot) -> (Vec<QueueEntry>, i64) {
    // The slack reads the moment the ranking did: a fresh clock would shrink every row
    // between refreshes while the order stays where the refresh put it.
    let at = snapshot.last_refresh;
    let mining = snapshot.campaign.as_ref().map(|c| c.id.as_str());
    let mut games: Vec<Vec<&Campaign>> = Vec::new();
    for campaign in snapshot.ranked.iter().filter_map(|id| find(snapshot, id)) {
        match games.iter_mut().find(|game| game[0].game.name == campaign.game.name) {
            Some(game) => game.push(campaign),
            None => games.push(vec![campaign]),
        }
    }
    let total = games.len() as i64;
    let for_points = for_points(snapshot);
    let rows = games.iter().take(QUEUE_PREVIEW).map(|game| {
        let campaign = game.iter().find(|c| mining == Some(c.id.as_str())).unwrap_or(&game[0]);
        QueueEntry {
            id: campaign.id.clone(),
            name: campaign.name.clone(),
            game: campaign.game.name.clone(),
            game_slug: campaign.game.slug.clone(),
            box_art_url: campaign.game.box_art_url.clone(),
            campaigns: game.len() as i64,
            ends_at: campaign.ends_at,
            remaining_minutes: rules::campaign_remaining(campaign),
            slack_minutes: rules::tightest_slack(campaign, at).map(|slack| slack.num_minutes()),
            priority_rank: queue_priority_rank(&snapshot.settings.priority, &campaign.game.name),
            mining: mining == Some(campaign.id.as_str()) && !for_points,
            manual: snapshot.manual_campaign.as_deref() == Some(campaign.id.as_str()),
        }
    });
    (rows.collect(), total)
}

/// Tracked channels with `watching` marked by ID; at most one is watching.
pub fn channel_views(snapshot: &Snapshot) -> Vec<ChannelView> {
    let watched = snapshot.channel.as_ref().map(|c| c.id.as_str());
    snapshot
        .tracked
        .iter()
        .map(|channel| ChannelView {
            id: channel.id.clone(),
            login: channel.login.clone(),
            display_name: channel.display_name.clone(),
            game: ChannelGameView { name: channel.game.name.clone(), slug: channel.game.slug.clone() },
            viewers: channel.viewers,
            online: channel.online,
            acl: channel.acl,
            watching: watched == Some(channel.id.as_str()),
        })
        .collect()
}

/// `get_campaigns`, in inventory order.
pub fn campaigns(snapshot: &Snapshot, now: DateTime<Utc>) -> CampaignsResponse {
    CampaignsResponse {
        campaigns: snapshot.inventory.iter().map(|campaign| campaign_view(snapshot, campaign, now)).collect(),
        updated_at: snapshot.inventory_updated_at,
    }
}

fn campaign_view(snapshot: &Snapshot, campaign: &Campaign, now: DateTime<Utc>) -> CampaignView {
    let allowed_channels = campaign
        .allow_channels
        .iter()
        .flatten()
        .map(|ch| if ch.display_name.is_empty() { ch.login.clone() } else { ch.display_name.clone() })
        .filter(|name| !name.is_empty())
        .collect();
    let active_drop = rules::earnable_drop(campaign, now).cloned();
    let next_drop = if active_drop.is_none() { rules::next_drop(campaign, now).cloned() } else { None };
    CampaignView {
        id: campaign.id.clone(),
        name: campaign.name.clone(),
        game: campaign.game.clone(),
        status: campaign.status.clone(),
        starts_at: campaign.starts_at,
        ends_at: campaign.ends_at,
        linked: campaign.linked,
        link_url: campaign.link_url.clone(),
        has_badge_or_emote: campaign.has_badge_or_emote,
        drops: campaign.drops.clone(),
        allowed_channels,
        claimed_drops: rules::claimed_drops(campaign),
        total_drops: campaign.drops.len() as i64,
        remaining_minutes: rules::campaign_remaining(campaign),
        progress: rules::campaign_progress(campaign),
        active: rules::campaign_active(campaign, now),
        upcoming: rules::campaign_upcoming(campaign, now),
        excluded: snapshot.settings.exclude.contains(&campaign.game.name),
        priority: queue_priority_rank(&snapshot.settings.priority, &campaign.game.name) > 0,
        finishable: rules::campaign_finishable(campaign, now),
        active_drop,
        next_drop,
    }
}

/// `get_games`: distinct inventory games sorted by name with list flags.
pub fn games(snapshot: &Snapshot) -> GamesResponse {
    let mut seen = HashSet::new();
    let mut games: Vec<GameView> = snapshot
        .inventory
        .iter()
        .filter(|c| !c.game.name.is_empty() && seen.insert(c.game.name.clone()))
        .map(|c| GameView {
            game: c.game.clone(),
            priority: snapshot.settings.priority.contains(&c.game.name),
            excluded: snapshot.settings.exclude.contains(&c.game.name),
        })
        .collect();
    games.sort_by(|a, b| a.game.name.cmp(&b.game.name));
    GamesResponse { games, settings: snapshot.settings.clone() }
}

/// The key of [`games_by_name`].
pub(crate) fn name_key(game: &str) -> String {
    game.trim().to_lowercase()
}

/// The inventory's games by lowercased trimmed name. Rows from the store name a
/// game by its display name only.
pub(crate) fn games_by_name(inventory: &[Campaign]) -> HashMap<String, &Game> {
    let named = inventory.iter().map(|c| (name_key(&c.game.name), &c.game));
    named.filter(|(name, game)| !name.is_empty() && !game.slug.is_empty()).collect()
}

/// `get_claims`: rows with `game_slug` from the inventory and the stored picture. A row without
/// one takes the picture today's reward image map has for its first known reward.
pub fn claims(records: Vec<ClaimRecord>, snapshot: &Snapshot) -> ClaimsResponse {
    let games = games_by_name(&snapshot.inventory);
    let claims = records
        .into_iter()
        .map(|record| {
            let game_slug = games.get(&name_key(&record.game)).map(|game| game.slug.clone()).unwrap_or_default();
            let image_url = if record.image_url.is_empty() {
                let rewards = record.rewards.split(REWARD_SEPARATOR);
                reward_image(rewards, &snapshot.reward_images).cloned().unwrap_or_default()
            } else {
                record.image_url
            };
            ClaimView {
                drop_id: record.drop_id,
                drop_name: record.drop_name,
                campaign_id: record.campaign_id,
                game: record.game,
                game_slug,
                rewards: record.rewards,
                claimed_at: record.claimed_at,
                image_url,
            }
        })
        .collect();
    ClaimsResponse { claims }
}

/// `get_points_status`.
pub fn points_status(
    snapshot: &Snapshot,
    earned_today: i64,
    prediction_net_today: i64,
    today: (DateTime<Utc>, DateTime<Utc>),
) -> PointsStatus {
    let ledger = &snapshot.points.ledger;
    let watching = snapshot.channel.as_ref().map(|channel| {
        let entry = ledger.channels.get(&channel.id);
        PointsChannelView {
            channel_id: channel.id.clone(),
            login: channel.login.to_lowercase(),
            display_name: channel.display_name.clone(),
            balance: entry.and_then(|e| e.balance),
            points_enabled: entry.is_none_or(|e| e.points_enabled),
            streak_today: entry.is_some_and(|e| in_day(e.last_streak_at, today)),
        }
    });
    let last_chest = ledger.last_chest.as_ref().map(|chest| ChestView {
        channel_login: ledger.label(&chest.channel_id),
        points: chest.points,
        at: chest.at,
    });
    let mut open_predictions: Vec<OpenPredictionView> = snapshot
        .points
        .book
        .open
        .values()
        .map(|open| OpenPredictionView {
            event_id: open.event.id.clone(),
            channel_login: open.channel_login.clone(),
            title: open.event.title.clone(),
            status: open.event.status.clone(),
            bet_at: open.bet_at,
            skip_reason: open.skip.as_ref().map(ToString::to_string).unwrap_or_default(),
        })
        .collect();
    open_predictions.sort_by(|a, b| a.event_id.cmp(&b.event_id));
    let watched_login = snapshot.channel.as_ref().map(|c| c.login.to_lowercase());
    let idle_channels = snapshot
        .points_settings
        .idle_channels
        .iter()
        .map(|login| IdleChannelView {
            login: login.clone(),
            online: snapshot.idle_online.get(login).copied(),
            watching: snapshot.watch_mode == WatchMode::Points && watched_login.as_deref() == Some(login.as_str()),
        })
        .collect();
    PointsStatus {
        mode: snapshot.watch_mode,
        watching,
        earned_today,
        prediction_net_today,
        last_chest,
        open_predictions,
        idle_channels,
    }
}

fn in_day(at: Option<DateTime<Utc>>, (from, to): (DateTime<Utc>, DateTime<Utc>)) -> bool {
    at.is_some_and(|at| from <= at && at < to)
}

/// `get_channel_balances`: stored balances with this session's gain and today's streaks.
pub fn channel_balances(
    records: Vec<BalanceRecord>,
    snapshot: &Snapshot,
    today: (DateTime<Utc>, DateTime<Utc>),
) -> ChannelBalancesResponse {
    let ledger = &snapshot.points.ledger;
    let channels = records
        .into_iter()
        .map(|record| {
            let entry = ledger.channels.get(&record.channel_id);
            let session_gain =
                entry.and_then(|e| e.session_start.zip(e.balance)).map_or(0, |(start, balance)| balance - start);
            ChannelBalanceView {
                streak_today: entry.is_some_and(|e| in_day(e.last_streak_at, today)),
                channel_id: record.channel_id,
                login: record.login,
                display_name: record.display_name,
                balance: record.balance,
                session_gain,
                updated_at: record.updated_at,
            }
        })
        .collect();
    ChannelBalancesResponse { channels }
}
