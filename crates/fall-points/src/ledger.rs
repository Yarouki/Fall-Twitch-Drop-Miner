//! Balances, the last chest and watch streaks.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use fall_model::points::{
    BalanceRecord, ChannelPointsContext, PointsEarned, PointsEventRecord, REASON_CLAIM, REASON_WATCH_STREAK,
};

use crate::action::PointsAction;
use crate::consts::CHEST_EVENT_WINDOW;
use crate::delta;

/// What Fall knows about one channel's points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelPoints {
    pub channel_id: String,
    /// Lowercase login; empty until the engine names the channel.
    pub login: String,
    pub display_name: String,
    pub balance: Option<i64>,
    /// First balance seen this session, for the "+N this session" figure.
    pub session_start: Option<i64>,
    /// False once Twitch reported no points programme.
    pub points_enabled: bool,
    pub updated_at: Option<DateTime<Utc>>,
    /// Time of the last `WATCH_STREAK` bonus.
    pub last_streak_at: Option<DateTime<Utc>>,
}

/// The last claimed chest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastChest {
    pub channel_id: String,
    /// Exact amount from `points-earned` with reason `CLAIM`, once it arrives.
    pub points: Option<i64>,
    pub at: DateTime<Utc>,
}

/// Balances by channel ID.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PointsLedger {
    pub channels: HashMap<String, ChannelPoints>,
    pub last_chest: Option<LastChest>,
}

impl ChannelPoints {
    fn new(channel_id: &str) -> Self {
        Self {
            channel_id: channel_id.to_owned(),
            login: String::new(),
            display_name: String::new(),
            balance: None,
            session_start: None,
            points_enabled: true,
            updated_at: None,
            last_streak_at: None,
        }
    }

    /// Sets a balance Twitch reported and returns the store write for it.
    fn set_balance(&mut self, balance: i64, at: DateTime<Utc>) -> PointsAction {
        self.balance = Some(balance);
        self.session_start.get_or_insert(balance);
        self.points_enabled = true;
        self.updated_at = Some(at);
        PointsAction::RecordBalance(BalanceRecord {
            channel_id: self.channel_id.clone(),
            login: self.login.clone(),
            display_name: self.display_name.clone(),
            balance,
            updated_at: at,
        })
    }
}

impl PointsLedger {
    /// Records a channel's login and display name. Logins are lowercased, so two spellings of
    /// one login never count as two channels.
    pub fn remember_channel(&mut self, channel_id: &str, login: &str, display_name: &str) {
        if channel_id.is_empty() {
            return;
        }
        let channel = self.entry(channel_id);
        if !login.is_empty() {
            channel.login = login.to_lowercase();
        }
        if !display_name.is_empty() {
            channel.display_name = display_name.to_owned();
        }
    }

    /// The known balance of a channel; `None` before the first read or without a programme.
    pub fn balance(&self, channel_id: &str) -> Option<i64> {
        self.channels.get(channel_id).and_then(|channel| channel.balance)
    }

    /// How log lines name a channel: its login, or its ID before the engine named it.
    pub fn label(&self, channel_id: &str) -> String {
        match self.channels.get(channel_id) {
            Some(channel) if !channel.login.is_empty() => channel.login.clone(),
            _ => format!("channel {channel_id}"),
        }
    }

    /// A `points-earned` event: sets the balance when present, records the event, marks a
    /// streak for `WATCH_STREAK` and fills the last chest's amount for `CLAIM`.
    pub fn apply_earned(&mut self, earned: &PointsEarned) -> Vec<PointsAction> {
        if earned.channel_id.is_empty() {
            return Vec::new();
        }
        let label = self.label(&earned.channel_id);
        let channel = self.entry(&earned.channel_id);
        let mut actions = vec![PointsAction::RecordPointsEvent(PointsEventRecord {
            channel_id: earned.channel_id.clone(),
            login: channel.login.clone(),
            at: earned.at,
            points: earned.total_points,
            reason_code: earned.reason_code.clone(),
        })];
        if let Some(balance) = earned.balance {
            actions.push(channel.set_balance(balance, earned.at));
        }
        let balance_text = channel.balance.map_or_else(|| "unknown".to_owned(), |balance| balance.to_string());
        actions.push(PointsAction::call(format!(
            "+{} points on {label} ({}), balance {balance_text}",
            earned.total_points, earned.reason_code
        )));
        match earned.reason_code.as_str() {
            REASON_WATCH_STREAK => {
                channel.last_streak_at = Some(earned.at);
                actions.push(PointsAction::info(format!(
                    "watch streak bonus of {} points on {label}",
                    earned.total_points
                )));
            }
            REASON_CLAIM => self.note_chest_amount(&earned.channel_id, earned.total_points, earned.at),
            _ => {}
        }
        actions
    }

    /// A `points-spent` balance.
    pub fn apply_spent(&mut self, channel_id: &str, balance: i64, now: DateTime<Utc>) -> Vec<PointsAction> {
        if channel_id.is_empty() {
            return Vec::new();
        }
        vec![self.entry(channel_id).set_balance(balance, now)]
    }

    /// A ChannelPointsContext answer: balance or "no programme".
    pub fn apply_context(&mut self, context: &ChannelPointsContext, now: DateTime<Utc>) -> Vec<PointsAction> {
        if context.channel_id.is_empty() {
            return Vec::new();
        }
        let label = self.label(&context.channel_id);
        let channel = self.entry(&context.channel_id);
        if let Some(balance) = context.balance {
            return vec![channel.set_balance(balance, now)];
        }
        let was_enabled = channel.points_enabled;
        channel.points_enabled = false;
        channel.balance = None;
        channel.updated_at = Some(now);
        if was_enabled { vec![PointsAction::info(format!("{label} has no channel points"))] } else { Vec::new() }
    }

    /// A chest was claimed on `channel_id`.
    pub fn chest_claimed(&mut self, channel_id: &str, now: DateTime<Utc>) {
        // The CLAIM points event may have landed first; keep its exact amount then.
        let already_known = self.last_chest.as_ref().is_some_and(|chest| {
            chest.channel_id == channel_id && chest.points.is_some() && within_chest_window(chest.at, now)
        });
        if !already_known {
            self.last_chest = Some(LastChest { channel_id: channel_id.to_owned(), points: None, at: now });
        }
    }

    fn note_chest_amount(&mut self, channel_id: &str, points: i64, at: DateTime<Utc>) {
        match &mut self.last_chest {
            Some(chest)
                if chest.channel_id == channel_id && chest.points.is_none() && within_chest_window(chest.at, at) =>
            {
                chest.points = Some(points);
            }
            _ => self.last_chest = Some(LastChest { channel_id: channel_id.to_owned(), points: Some(points), at }),
        }
    }

    fn entry(&mut self, channel_id: &str) -> &mut ChannelPoints {
        self.channels.entry(channel_id.to_owned()).or_insert_with(|| ChannelPoints::new(channel_id))
    }
}

fn within_chest_window(first: DateTime<Utc>, second: DateTime<Utc>) -> bool {
    (second - first).abs() <= delta(CHEST_EVENT_WINDOW)
}
