//! The three-call inventory fetch.

use chrono::{DateTime, Utc};
use fall_model::{FallError, Inventory, Result};
use serde_json::Value;

use crate::batch::run_ordered;
use crate::consts::{GQL_BATCH_SIZE, SCAN_WORKERS};
use crate::gql::GqlTransport;
use crate::ops;

/// Inventory, then ViewerDropsDashboard (either failing fails the fetch), then
/// DropCampaignDetails for `fall_parse::detail_campaign_ids` in batches of 20, up to 8
/// batches at once, joined in batch order. Refused operations count in `skipped_details`;
/// a batch whose HTTP call fails fails the fetch with the first error in batch order.
pub async fn fetch_inventory(gql: &GqlTransport, user_id: &str, now: DateTime<Utc>) -> Result<Inventory> {
    let inventory = gql.post_one(ops::persisted(ops::INVENTORY, Some(ops::reward_campaigns_off()))).await?;
    let dashboard = gql.post_one(ops::persisted(ops::CAMPAIGNS, Some(ops::reward_campaigns_off()))).await?;
    let (details, skipped) = fetch_details(gql, user_id, &inventory, &dashboard).await?;
    let mut parsed = fall_parse::parse_inventory(&inventory, &dashboard, &details, now)?;
    parsed.skipped_details = skipped;
    Ok(parsed)
}

/// The detail answers in batch order, and how many operations Twitch refused.
pub(crate) async fn fetch_details(
    gql: &GqlTransport,
    user_id: &str,
    inventory: &Value,
    dashboard: &Value,
) -> Result<(Vec<Value>, usize)> {
    let ids = fall_parse::detail_campaign_ids(inventory, dashboard);
    // Each batch keeps its own slot, so the details are joined in the order the batches
    // were cut and one inventory names its campaigns in the same order in every run.
    let jobs: Vec<_> = ids
        .chunks(GQL_BATCH_SIZE)
        .map(|chunk| {
            let operations: Vec<Value> = chunk
                .iter()
                .map(|id| ops::persisted(ops::CAMPAIGN_DETAILS, Some(ops::campaign_details_vars(user_id, id))))
                .collect();
            async move { gql.post_partial(&operations).await }
        })
        .collect();

    let mut details = Vec::with_capacity(ids.len());
    let mut skipped = 0;
    let mut first_error: Option<FallError> = None;
    for answer in run_ordered(jobs, SCAN_WORKERS).await {
        match answer {
            Ok(partial) => {
                skipped += partial.failures.len();
                details.extend(partial.data);
            }
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    match first_error {
        Some(error) => Err(error),
        None => Ok((details, skipped)),
    }
}
