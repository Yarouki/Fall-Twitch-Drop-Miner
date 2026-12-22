//! The refresh job: network parts only. The actor then applies grants, reconcile, ranking, the
//! pick and the logs.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use fall_model::store::ClaimRecord;
use fall_model::{Channel, Inventory, Logger, Result, Settings, TwitchApi};

use crate::claims::{self, ClaimLedger};
use crate::consts::SCAN_WINDOW;
use crate::jobs::scan::{self, ScanReport};
use crate::ranking;

/// Owned inputs of one refresh.
pub struct RefreshInput {
    pub api: Arc<dyn TwitchApi>,
    pub log: Logger,
    pub ledger: Arc<ClaimLedger>,
    pub settings: Settings,
    /// The watched channel, always kept in the tracked set.
    pub watched: Option<Channel>,
    /// The campaign being mined. Its channels get their places in the tracked set first.
    pub mining: Option<String>,
    pub now: DateTime<Utc>,
}

/// What the network said.
#[derive(Debug)]
pub struct RefreshOutcome {
    pub inventory: Inventory,
    /// Drops this refresh claimed (already reserved in the ledger).
    pub claimed: Vec<ClaimRecord>,
    /// The new tracked set, at most `MAX_TRACKED_CHANNELS`, the watched channel included.
    pub tracked: Vec<Channel>,
    pub scan: ScanReport,
}

/// Fetch the inventory (state `fetching` is set by the actor before spawning), claim every
/// claimable drop one after another through the ledger, rank and scope with the pure
/// functions, then gather channels.
pub async fn run(input: RefreshInput) -> Result<RefreshOutcome> {
    let RefreshInput { api, log, ledger, settings, watched, mining, now } = input;
    log.info("fetching inventory");
    let inventory = api.fetch_inventory().await?;
    log.info(format!("inventory: {} campaign(s)", inventory.campaigns.len()));
    if inventory.skipped_details > 0 {
        log.warn(format!("{} campaign detail(s) were unavailable and were skipped", inventory.skipped_details));
    }
    let claimed = claim_finished(api.as_ref(), &log, &ledger, &inventory, now).await;

    // Rank on the copy the actor will build, so the scan covers the same campaigns.
    let mut campaigns = inventory.campaigns.clone();
    campaigns.iter_mut().flat_map(|c| c.drops.iter_mut()).for_each(|d| d.overrun_beats = 0);
    claims::reconcile(&mut campaigns, &ledger.snapshot());
    let ranked = ranking::ranked_campaigns(&campaigns, &settings, now);
    let scanned = ranking::campaigns_within(&campaigns, &ranked, now);
    log.info(format!(
        "channel scan: {} of {} campaign(s) can progress within {} minute(s)",
        scanned.len(),
        ranked.len(),
        SCAN_WINDOW.num_minutes()
    ));
    // The mined campaign goes first, so campaigns with long allow lists above it in the ranking
    // cannot take every place and leave it without a channel to move to.
    let (first, rest): (Vec<String>, Vec<String>) =
        scanned.into_iter().partition(|id| Some(id.as_str()) == mining.as_deref());
    let order = [first, rest].concat();
    let (tracked, scan) = scan::gather_channels(Arc::clone(&api), &log, &campaigns, &order, watched.as_ref()).await;
    Ok(RefreshOutcome { inventory, claimed, tracked, scan })
}

/// Claims every finished drop, one after another; there is no retry but the next refresh.
async fn claim_finished(
    api: &dyn TwitchApi,
    log: &Logger,
    ledger: &Arc<ClaimLedger>,
    inventory: &Inventory,
    now: DateTime<Utc>,
) -> Vec<ClaimRecord> {
    let mut claimed = Vec::new();
    for (drop_id, claim_id) in claims::claimable(&inventory.campaigns, now) {
        let Some(guard) = ledger.try_reserve(&drop_id) else { continue };
        let Some(record) = claims::claim_record(&inventory.campaigns, &drop_id, &inventory.reward_images, now) else {
            continue;
        };
        match api.claim_drop(&claim_id).await {
            Err(error) => log.error(format!("claim {} failed: {error}", record.drop_name)),
            Ok(false) => {}
            Ok(true) => {
                guard.commit();
                log.info(format!("claimed drop: {} ({})", record.drop_name, record.game));
                claimed.push(record);
            }
        }
    }
    claimed
}
