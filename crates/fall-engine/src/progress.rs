//! Silent streak and overrun: when a channel or a drop without progress is given up. Pure.

use std::collections::HashMap;
use std::time::Duration;

use chrono::{DateTime, Utc};
use fall_model::{Campaign, CurrentDrop, FallError, Result};

use crate::consts::{
    HEARTBEAT_INTERVAL, MAX_OVERRUN_BEATS, PROGRESS_LEAVE_GRACE, PROGRESS_LEAVE_MISSES, PROGRESS_WARN_AFTER,
    PROGRESS_WARN_MISSES, SILENT_LEAVE_COOLDOWN,
};

/// What a mining pass decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PassVerdict {
    /// Keep watching; sleep `HEARTBEAT_INTERVAL`.
    Continue,
    /// Keep watching and log this warning (`PROGRESS_WARN_AFTER` without progress); sleep
    /// `HEARTBEAT_INTERVAL`.
    Hold { message: String },
    /// The beat failed: clear channel and drop, sleep `RECOVER_SLEEP`.
    BeatFailed { message: String },
    /// The active drop had `MAX_OVERRUN_BEATS` silent beats.
    GiveUpDrop { message: String },
    /// `PROGRESS_LEAVE_MISSES` silent passes and `PROGRESS_LEAVE_GRACE` without progress of any
    /// kind: leave the channel and avoid it for
    /// `SILENT_LEAVE_COOLDOWN`.
    LeaveChannel { channel_id: String, message: String },
}

/// Consecutive beats without progress on the watched channel, and how long it has been quiet.
/// Survives a refresh that picks the same channel; reset when the channel ID changes, on a
/// manual switch and on progress of any kind (GQL session, websocket, inventory).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SilentStreak {
    pub channel_id: Option<String>,
    pub misses: u32,
    /// The last progress on this channel, or when the streak started on it.
    pub quiet_since: Option<DateTime<Utc>>,
    /// The warning of this quiet stretch is out, so it is written once.
    pub warned: bool,
}

impl SilentStreak {
    /// Records one pass. Returns the warning once `PROGRESS_WARN_MISSES` passes and
    /// `PROGRESS_WARN_AFTER` went by without progress, or a leave verdict once
    /// `PROGRESS_LEAVE_MISSES` passes and `PROGRESS_LEAVE_GRACE` did.
    pub fn note(
        &mut self,
        channel_id: &str,
        channel_name: &str,
        confirmed: bool,
        now: DateTime<Utc>,
    ) -> Option<PassVerdict> {
        if confirmed {
            self.restart(channel_id, now);
            return None;
        }
        self.switch_to(channel_id, now);
        // A clock that went back starts the quiet stretch again rather than freezing it.
        if self.quiet_since.is_some_and(|since| now < since) {
            self.quiet_since = Some(now);
        }
        self.misses += 1;
        let quiet = self.quiet_for(now);
        if self.misses >= PROGRESS_LEAVE_MISSES && quiet >= PROGRESS_LEAVE_GRACE {
            self.restart(channel_id, now);
            let minutes = SILENT_LEAVE_COOLDOWN.num_minutes();
            return Some(PassVerdict::LeaveChannel {
                channel_id: channel_id.to_owned(),
                message: format!(
                    "{channel_name} no longer reports a drop; picking another channel and leaving it out for \
                     {minutes} minute(s)"
                ),
            });
        }
        if self.warned || self.misses < PROGRESS_WARN_MISSES || quiet < PROGRESS_WARN_AFTER {
            return None;
        }
        self.warned = true;
        Some(PassVerdict::Hold {
            message: format!("no drop progress seen for {channel_name} in {} s; keeping the channel", quiet.as_secs()),
        })
    }

    /// Resets when the watched channel changes.
    pub fn switch_to(&mut self, channel_id: &str, now: DateTime<Utc>) {
        if self.channel_id.as_deref() != Some(channel_id) {
            self.restart(channel_id, now);
        }
    }

    /// Starts a clean streak on `channel_id` whatever it was: a manual switch, a leave, or
    /// progress of any kind.
    pub fn restart(&mut self, channel_id: &str, now: DateTime<Utc>) {
        self.channel_id = Some(channel_id.to_owned());
        self.misses = 0;
        self.quiet_since = Some(now);
        self.warned = false;
    }

    /// How long the channel has been quiet.
    fn quiet_for(&self, now: DateTime<Utc>) -> Duration {
        self.quiet_since.and_then(|since| (now - since).to_std().ok()).unwrap_or_default()
    }
}

/// Records a silence cooldown for `channel_id`, pruning expired entries first.
pub fn note_silent_leave(silent_until: &mut HashMap<String, DateTime<Utc>>, channel_id: &str, now: DateTime<Utc>) {
    if channel_id.is_empty() {
        return;
    }
    silent_until.retain(|_, until| now <= *until);
    silent_until.insert(channel_id.to_owned(), now + SILENT_LEAVE_COOLDOWN);
}

/// The CALL line for a GQL answer that changes a drop's minutes; `None` when nothing changes
/// or the drop is unknown.
pub fn progress_log(campaigns: &[Campaign], current: &CurrentDrop) -> Option<String> {
    campaigns.iter().find_map(|campaign| {
        let drop = campaign.drops.iter().find(|drop| drop.id == current.drop_id)?;
        (drop.current_minutes != current.current_minutes).then(|| {
            format!(
                "Drop progress from GQL: {} ({}, {}/{})",
                drop.name, campaign.game.name, current.current_minutes, drop.required_minutes
            )
        })
    })
}

/// The INFO line for a refresh that shows a drop of the mined campaign with more watched
/// minutes than `before` knew (the last inventory, with GQL and websocket progress written
/// into it). `None` when no drop of `campaign_id` moved forward.
pub fn inventory_progress(before: &[Campaign], after: &[Campaign], campaign_id: &str) -> Option<String> {
    let old = before.iter().find(|c| c.id == campaign_id)?;
    let new = after.iter().find(|c| c.id == campaign_id)?;
    new.drops.iter().find_map(|drop| {
        let was = old.drops.iter().find(|d| d.id == drop.id)?;
        (drop.current_minutes > was.current_minutes).then(|| {
            format!(
                "Drop progress from inventory: {} ({}, {}/{})",
                drop.name, new.game.name, drop.current_minutes, drop.required_minutes
            )
        })
    })
}

/// Characters of Twitch text an answer summary keeps.
const SUMMARY_CHARS: usize = 120;

/// One line on what `DropCurrentSessionContext` answered, for the CALL log. Twitch's text is
/// Debug-escaped and cut, so it cannot forge a log line or make every answer look new.
pub fn answer_summary(answer: &Result<Option<CurrentDrop>>) -> String {
    let flat = |text: &str| format!("{:?}", text.chars().take(SUMMARY_CHARS).collect::<String>());
    match answer {
        Ok(None) => "no session".to_owned(),
        Ok(Some(current)) => format!("session drop {} {} min", flat(&current.drop_id), current.current_minutes),
        Err(FallError::Gql { messages, .. }) => format!("errors: {}", flat(&messages.join("; "))),
        Err(error) => format!("failed: {}", flat(&error.to_string())),
    }
}

/// Applies a `DropCurrentSessionContext` answer to the inventory: writes the minutes into the
/// matching drop, resets its overrun when below required. True ("ok") only when the drop
/// exists in the inventory.
pub fn apply_current_drop(campaigns: &mut [Campaign], current: &CurrentDrop) -> bool {
    let found = campaigns.iter_mut().flat_map(|c| c.drops.iter_mut()).find(|drop| drop.id == current.drop_id);
    let Some(drop) = found else { return false };
    drop.current_minutes = current.current_minutes;
    if drop.current_minutes < drop.required_minutes {
        drop.overrun_beats = 0;
    }
    true
}

/// Applies a websocket `drop-progress` to the first drop with that ID whose minutes differ.
/// Returns true when something changed.
pub fn apply_drop_progress(campaigns: &mut [Campaign], drop_id: &str, current: i64, required: i64) -> bool {
    let found = campaigns
        .iter_mut()
        .flat_map(|c| c.drops.iter_mut())
        .find(|drop| drop.id == drop_id && drop.current_minutes != current);
    let Some(drop) = found else { return false };
    drop.current_minutes = current;
    if required > 0 {
        drop.required_minutes = required;
    }
    drop.overrun_beats = 0;
    true
}

/// The wall-clock length of `beats` beats, in seconds.
fn beats_to_seconds(beats: i64) -> i64 {
    beats.saturating_mul(i64::try_from(HEARTBEAT_INTERVAL.as_secs()).unwrap_or(i64::MAX))
}

/// One more silent beat for the active drop; `Some(GiveUpDrop)` at `MAX_OVERRUN_BEATS`.
pub fn note_overrun(campaigns: &mut [Campaign], drop_id: &str) -> Option<PassVerdict> {
    if drop_id.is_empty() {
        return None;
    }
    let drop = campaigns.iter_mut().flat_map(|c| c.drops.iter_mut()).find(|drop| drop.id == drop_id)?;
    drop.overrun_beats += 1;
    (drop.overrun_beats >= MAX_OVERRUN_BEATS).then(|| PassVerdict::GiveUpDrop {
        message: format!(
            "{} had no progress for {} minute(s); giving up until the next refresh",
            drop.name,
            beats_to_seconds(drop.overrun_beats) / 60
        ),
    })
}

/// What one mining pass reports.
#[derive(Debug, Clone, Copy)]
pub struct PassInput<'a> {
    pub drop_id: &'a str,
    pub channel_id: &'a str,
    pub channel_name: &'a str,
    /// `None` when the beat succeeded.
    pub beat_error: Option<&'a str>,
    /// The progress answer; `None` when the beat failed or Twitch reported no session.
    pub current: Option<&'a CurrentDrop>,
    pub now: DateTime<Utc>,
}

/// The verdict of one mining pass: beat failure, overrun, silent streak, or continue.
pub fn judge_pass(campaigns: &mut [Campaign], streak: &mut SilentStreak, input: PassInput<'_>) -> PassVerdict {
    if let Some(error) = input.beat_error {
        return PassVerdict::BeatFailed {
            message: format!("watch heartbeat failed for {}: {error}", input.channel_name),
        };
    }
    let confirmed = input.current.is_some_and(|current| apply_current_drop(campaigns, current));
    if !confirmed && let Some(give_up) = note_overrun(campaigns, input.drop_id) {
        return give_up;
    }
    streak.note(input.channel_id, input.channel_name, confirmed, input.now).unwrap_or(PassVerdict::Continue)
}
