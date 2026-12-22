//! Commands to the actor and the [`EngineHandle`] the Tauri layer holds.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::{Days, Duration};
use fall_model::channel::{is_channel_id, normalize_login};
use fall_model::dto::{SignOutResult, Statistics};
use fall_model::twitch::FACES_PER_REQUEST;
use fall_model::{
    AccessToken, ChannelFace, Clock, FallError, FollowedChannel, Game, Identity, Logger, PointsSettings,
    PointsSettingsPatch, Profile, Result, Settings, SettingsPatch, Store, TwitchApi,
};
use tokio::sync::{Mutex, mpsc, oneshot, watch};
use tokio::time::Instant;

use crate::consts::{FOLLOWED_LIVE_READ_TIMEOUT, FOLLOWED_READ_TIMEOUT, PROFILE_READ_TIMEOUT, STATISTICS_MAX_DAYS};
use crate::deps::EngineDeps;
use crate::lookup::{FollowedCache, game_query};
use crate::snapshot::Snapshot;
use crate::statistics;

/// The first [`FACES_PER_REQUEST`] of `keys`, each once.
fn face_keys(keys: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    keys.filter(|key| seen.insert(key.clone())).take(FACES_PER_REQUEST).collect()
}

/// A reply slot.
pub type Reply<T> = oneshot::Sender<Result<T>>;

/// Everything the outside world can ask of the engine.
#[derive(Debug)]
pub enum Command {
    /// Clear the stop of this run, start stepping.
    Start(Reply<()>),
    /// Stop until Start or until Fall closes, close PubSub, stop watching.
    /// Never stored, so the next launch mines.
    Stop(Reply<()>),
    /// Re-read the token, rebuild the client with current settings, validate, then behave
    /// like a fresh sign-in.
    Reload(Reply<()>),
    /// Manual channel pick by ID, login or display name.
    WatchChannel { id: String, reply: Reply<()> },
    /// Partial mining settings update; replies with the stored settings.
    UpdateSettings { patch: SettingsPatch, reply: Reply<Settings> },
    /// Partial points settings update; replies with the stored settings.
    UpdatePointsSettings { patch: PointsSettingsPatch, reply: Reply<PointsSettings> },
    /// Validate and store a token from the login window.
    SignIn { token: AccessToken, reply: Reply<Identity> },
    /// Revoke (30 s), delete the token, sign out. The answer says whether
    /// Twitch confirmed the revoke.
    SignOut(Reply<SignOutResult>),
    /// Move to the next online idle channel; refused while mining drops.
    NextIdleChannel(Reply<()>),
    /// Watch a channel for its points, ahead of every drop, until its stream ends. Ends a stop.
    WatchForPoints { login: String, reply: Reply<()> },
    /// Leave the points channel that comes before drops.
    BackToDrops(Reply<()>),
    /// The client of the current session, for a lookup the handle runs itself.
    Client(Reply<SessionClient>),
    /// Close PubSub, end the task.
    Shutdown(oneshot::Sender<()>),
}

/// The signed-in client, lent to the handle for one lookup.
#[derive(Clone)]
pub struct SessionClient(pub Arc<dyn TwitchApi>);

impl std::fmt::Debug for SessionClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("SessionClient").field(&self.0.identity().user_id).finish()
    }
}

/// The cloneable handle. Every method is a message to the actor; reads come from the latest
/// snapshot or the store and never wait for the actor.
#[derive(Clone)]
pub struct EngineHandle {
    commands: mpsc::Sender<Command>,
    snapshots: watch::Receiver<Arc<Snapshot>>,
    /// Held across a read, so two pages asking at once cost Twitch one read.
    followed: Arc<Mutex<Option<FollowedCache>>>,
    /// The engine's log, for the lookups the handle runs itself.
    log: Logger,
    /// The engine's store and clock, for the statistics.
    store: Arc<dyn Store>,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for EngineHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineHandle").finish_non_exhaustive()
    }
}

impl EngineHandle {
    pub(crate) fn new(
        commands: mpsc::Sender<Command>,
        snapshots: watch::Receiver<Arc<Snapshot>>,
        deps: &EngineDeps,
    ) -> Self {
        let (log, store, clock) = (deps.log.clone(), deps.store.clone(), deps.clock.clone());
        Self { commands, snapshots, followed: Arc::default(), log, store, clock }
    }

    /// The latest snapshot.
    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.snapshots.borrow().clone()
    }

    /// Returns once the boot has read the store, so a reader never takes the placeholder
    /// snapshot for "no token stored".
    pub async fn booted(&self) -> Result<()> {
        let mut snapshots = self.snapshots.clone();
        snapshots.wait_for(|snapshot| snapshot.booted).await.map(|_| ()).map_err(|_| FallError::EngineGone)
    }

    /// A receiver that wakes on every new snapshot (for push events later).
    pub fn subscribe(&self) -> watch::Receiver<Arc<Snapshot>> {
        self.snapshots.clone()
    }

    pub async fn start(&self) -> Result<()> {
        self.request(Command::Start).await
    }

    pub async fn stop(&self) -> Result<()> {
        self.request(Command::Stop).await
    }

    pub async fn reload(&self) -> Result<()> {
        self.request(Command::Reload).await
    }

    pub async fn watch_channel(&self, id: String) -> Result<()> {
        self.request(|reply| Command::WatchChannel { id, reply }).await
    }

    pub async fn update_settings(&self, patch: SettingsPatch) -> Result<Settings> {
        self.request(|reply| Command::UpdateSettings { patch, reply }).await
    }

    pub async fn update_points_settings(&self, patch: PointsSettingsPatch) -> Result<PointsSettings> {
        self.request(|reply| Command::UpdatePointsSettings { patch, reply }).await
    }

    pub async fn sign_in(&self, token: AccessToken) -> Result<Identity> {
        self.request(|reply| Command::SignIn { token, reply }).await
    }

    pub async fn sign_out(&self) -> Result<SignOutResult> {
        self.request(Command::SignOut).await
    }

    pub async fn next_idle_channel(&self) -> Result<()> {
        self.request(Command::NextIdleChannel).await
    }

    pub async fn watch_for_points(&self, login: String) -> Result<()> {
        self.request(|reply| Command::WatchForPoints { login, reply }).await
    }

    pub async fn back_to_drops(&self) -> Result<()> {
        self.request(Command::BackToDrops).await
    }

    /// Every Twitch game whose name matches `text`, in Twitch's order. The text is trimmed and
    /// must have 1 to 60 characters.
    pub async fn search_games(&self, text: &str) -> Result<Vec<Game>> {
        let query = game_query(text)?;
        let SessionClient(api) = self.request(Command::Client).await?;
        let games = api.search_games(&query).await.inspect_err(|error| {
            self.log.warn(format!("game search failed: {error}"));
        })?;
        self.log.call(format!("game search found {} games", games.len()));
        Ok(games)
    }

    /// The channels the signed-in account follows. The list is reused for five minutes and the
    /// live flags for one: the first read after a minute asks Twitch which channels stream now.
    /// A read that takes longer than a minute, waiting for another one included, is given up.
    ///
    /// A 401 from a lookup reaches only the page that asked: the mining loop meets the same
    /// token within seconds and signs out from there.
    pub async fn followed_channels(&self) -> Result<Arc<Vec<FollowedChannel>>> {
        tokio::time::timeout(FOLLOWED_READ_TIMEOUT, self.read_followed())
            .await
            .unwrap_or_else(|_| Err(FallError::Timeout("reading the followed channels".into())))
    }

    /// Name and picture of any channels, by ID and by login. What cannot be an ID or a login is
    /// left out, and so is everything past the first [`FACES_PER_REQUEST`] of each.
    pub async fn channel_faces(&self, ids: Vec<String>, logins: Vec<String>) -> Result<Vec<ChannelFace>> {
        let ids = face_keys(ids.into_iter().filter(|id| is_channel_id(id)));
        let logins = face_keys(logins.iter().filter_map(|login| normalize_login(login)));
        if ids.is_empty() && logins.is_empty() {
            return Ok(Vec::new());
        }
        let SessionClient(api) = self.request(Command::Client).await?;
        tokio::time::timeout(PROFILE_READ_TIMEOUT, api.channel_faces(&ids, &logins))
            .await
            .unwrap_or_else(|_| Err(FallError::Timeout("reading channel pictures".into())))
            .inspect_err(|error| self.log.warn(format!("could not read the pictures of channels: {error}")))
    }

    /// The display name and picture of the signed-in account, read from Twitch on every call.
    pub async fn profile(&self) -> Result<Profile> {
        let SessionClient(api) = self.request(Command::Client).await?;
        tokio::time::timeout(PROFILE_READ_TIMEOUT, api.own_profile())
            .await
            .unwrap_or_else(|_| Err(FallError::Timeout("reading the profile".into())))
            .inspect_err(|error| self.log.warn(format!("could not read the profile of the account: {error}")))
    }

    /// Watch time and claimed drops of the last `days` local days, today included. `days` is
    /// clamped to 1..=[`STATISTICS_MAX_DAYS`]. The time comes from the store, so up to a minute
    /// of it is still with the actor.
    pub async fn statistics(&self, days: u32) -> Result<Statistics> {
        let days = days.clamp(1, STATISTICS_MAX_DAYS);
        let now = self.clock.now();
        let today = self.clock.local_date(now);
        let first = today.checked_sub_days(Days::new(u64::from(days) - 1)).unwrap_or(today);
        let since = self.store.first_watch_day().await?;
        let watched = self.store.watch_time_since(first).await?;
        // A day more than the window: a day with a clock change has 25 hours, and the local
        // date of each claim decides anyway.
        let claims = self.store.claims_since(now - Duration::days(i64::from(days) + 1)).await?;
        let drops = claims.into_iter().map(|claim| (self.clock.local_date(claim.claimed_at), claim.game)).collect();
        let inventory = self.snapshot().inventory.clone();
        Ok(statistics::statistics(first, today, since, watched, drops, &inventory))
    }

    async fn read_followed(&self) -> Result<Arc<Vec<FollowedChannel>>> {
        let SessionClient(api) = self.request(Command::Client).await?;
        let user_id = api.identity().user_id.clone();
        let mut cache = self.followed.lock().await;
        let mut read = match cache.as_ref().filter(|cached| cached.is_fresh(&user_id, Instant::now())) {
            Some(cached) => cached.clone(),
            None => {
                let channels = api.followed_channels().await.inspect_err(|error| {
                    self.log.warn(format!("could not read the followed channels: {error}"));
                })?;
                // The shape of Twitch's answer is only known from a live read, so the count is logged.
                self.log.info(format!("read {} followed channels", channels.len()));
                let read = FollowedCache::new(user_id, Instant::now(), channels);
                // Stored before the live read, so a read cut off by the outer timeout keeps it.
                *cache = Some(read.clone());
                read
            }
        };
        if !read.live_is_fresh(Instant::now()) {
            let logins = read.logins();
            let live = match tokio::time::timeout(FOLLOWED_LIVE_READ_TIMEOUT, api.live_viewers(&logins)).await {
                Ok(Ok(live)) => live,
                Ok(Err(FallError::Unauthorized)) => return Err(FallError::Unauthorized),
                Ok(Err(error)) => self.live_unknown(&error),
                Err(_) => self.live_unknown(&FallError::Timeout("asking which followed channels are live".into())),
            };
            self.log.call(format!("{} of {} followed channels are live", live.len(), logins.len()));
            read.set_live(&live, Instant::now());
            *cache = Some(read.clone());
        }
        Ok(read.channels())
    }

    /// The viewer counts after a failed read: none, so every channel shows offline.
    fn live_unknown(&self, error: &FallError) -> HashMap<String, i64> {
        self.log.warn(format!("could not read which followed channels are live: {error}"));
        HashMap::new()
    }

    /// Asks the actor to close PubSub and end. Returns when it has.
    pub async fn shutdown(&self) {
        let (reply, done) = oneshot::channel();
        if self.commands.send(Command::Shutdown(reply)).await.is_ok() {
            let _ = done.await;
        }
    }

    async fn request<T>(&self, make: impl FnOnce(Reply<T>) -> Command) -> Result<T> {
        let (reply, answer) = oneshot::channel();
        self.commands.send(make(reply)).await.map_err(|_| FallError::EngineGone)?;
        answer.await.map_err(|_| FallError::EngineGone)?
    }
}
