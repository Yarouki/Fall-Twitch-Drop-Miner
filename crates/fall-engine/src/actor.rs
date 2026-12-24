//! The actor task: the only owner of [`EngineState`].
//!
//! Loop: `select!` over commands, PubSub events, job results, the step timer and the 5 s tick.
//! At most one step job is in flight; side jobs (filler beats, post-claim beats, stream checks,
//! claims, points calls) run beside it. After every message the actor publishes a new snapshot
//! when something changed.

mod commands;
mod session;
mod side;
mod step;
mod watch_time;

use std::collections::{BTreeSet, HashMap};
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use fall_model::dto::{MinerState, WatchMode};
use fall_model::{Channel, FallError, LogLevel, PubSub, PubSubAuth, PubSubEvent, Result, Topic};
use tokio::sync::{mpsc, watch};
use tokio::task::{AbortHandle, Id, JoinError, JoinSet};
use tokio::time::{Instant, MissedTickBehavior};

use crate::command::{Command, EngineHandle, Reply};
use crate::consts::{QUEUE_CAPACITY, STORE_TIMEOUT, TICK_INTERVAL};
use crate::deps::EngineDeps;
use crate::jobs::JobResult;
use crate::jobs::idle::IdlePurpose;
use crate::snapshot::Snapshot;
use crate::state::EngineState;
use crate::topics;
use crate::watch_time::WatchTally;

/// Starts the actor on the current tokio runtime and returns its handle. The actor first
/// loads settings, points settings and the token from the store, connects when a token
/// exists, then steps. Every launch mines: a stop lasts only for the run it was pressed in.
pub fn spawn(deps: EngineDeps) -> EngineHandle {
    let (commands_tx, commands_rx) = mpsc::channel(QUEUE_CAPACITY);
    let (snapshots_tx, snapshots_rx) = watch::channel(Arc::new(Snapshot::initial()));
    let handle = EngineHandle::new(commands_tx, snapshots_rx, &deps);
    tokio::spawn(run(deps, commands_rx, snapshots_tx));
    handle
}

/// The actor loop. Ends on `Command::Shutdown` or when every handle is dropped.
async fn run(deps: EngineDeps, commands: mpsc::Receiver<Command>, snapshots: watch::Sender<Arc<Snapshot>>) {
    let mut actor = Actor::new(deps, snapshots);
    actor.boot().await;
    actor.publish();
    actor.run(commands).await;
}

/// What kind of work a job does, for the panic log and the flags it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JobKind {
    Step,
    FillerBeat,
    ClaimBeat,
    Confirm,
    WebsocketClaim,
    Notification,
    Session,
    PointsMove,
    IdleStale,
    Points,
    BetTimer,
}

impl JobKind {
    fn name(self) -> &'static str {
        match self {
            Self::Step => "step",
            Self::FillerBeat => "watch beat",
            Self::ClaimBeat => "post-claim beat",
            Self::Confirm => "stream check",
            Self::WebsocketClaim => "drop claim",
            Self::Notification => "notification delete",
            Self::Session => "session",
            Self::PointsMove => "channel move",
            Self::IdleStale => "idle stream check",
            Self::Points => "channel points",
            Self::BetTimer => "bet timer",
        }
    }
}

/// A finished job and what it was.
pub(crate) struct JobDone {
    kind: JobKind,
    result: JobResult,
}

enum Message {
    Command(Option<Command>),
    Event(Option<PubSubEvent>),
    Job(Option<std::result::Result<(Id, JobDone), JoinError>>),
    Tick,
    Wake,
}

/// The watched channel and mode, compared before and after every message.
type WatchKey = Option<(String, WatchMode)>;

pub(crate) struct Actor {
    deps: EngineDeps,
    state: EngineState,
    snapshots: watch::Sender<Arc<Snapshot>>,
    jobs: JoinSet<JobDone>,
    kinds: HashMap<Id, JobKind>,
    /// Every job except session jobs; aborted when the generation changes.
    generation_jobs: Vec<AbortHandle>,
    pubsub: Option<Box<dyn PubSub>>,
    events: Option<mpsc::Receiver<PubSubEvent>>,
    pushed_topics: Option<BTreeSet<Topic>>,
    wake_at: Instant,
    /// When the step's last beat started, so the next one starts `HEARTBEAT_INTERVAL` later
    /// however long the beat took.
    beat_started: Instant,
    step_in_flight: bool,
    kick_pending: bool,
    /// The post-claim beat and the channel it is for; aborted when that channel is left.
    claim_beat: Option<(String, AbortHandle)>,
    bet_timers: HashMap<String, AbortHandle>,
    /// Stream-up confirmations by channel; aborted once the pending entry is gone.
    confirm_jobs: HashMap<String, AbortHandle>,
    /// Who waits for which move to another points channel, and the check it needs.
    pending_points_move: Option<(IdlePurpose, Reply<()>)>,
    points_move_job: Option<AbortHandle>,
    /// The login the running stale check asked about, whose answer only counts for it, and whether
    /// Twitch refused the beats rather than the network losing them.
    stale_check: Option<(String, bool)>,
    /// A gap filler beat is in flight (kept apart from the step's own beat).
    filler_in_flight: bool,
    /// When the last gap filler beat started and for which channel: the step's next beat on
    /// that channel waits `HEARTBEAT_INTERVAL` from it, so a slow refresh ends in one beat.
    filler_started: Option<(Instant, String)>,
    /// The last `DropCurrentSessionContext` summary line, so it is logged only on a change.
    last_current_answer: Option<String>,
    /// A refresh was asked for while one ran, so its result must not mark the refresh done.
    refresh_requested: bool,
    /// The live connection's event channel closed; reopen it on the next tick.
    reopen_pubsub: bool,
    /// The topic set the connection last refused, so the warning is written once.
    refused_topics: Option<BTreeSet<Topic>>,
    device_id: Option<String>,
    idle_none_logged: bool,
    /// Bumped whenever the session is replaced or dropped. A connect job started under an
    /// older epoch answers its caller with `Cancelled`. Kept apart from the generation so a
    /// stop does not throw away the sign-in that was in flight.
    session_epoch: u64,
    /// The first connect of the stored token, or its retry after a network failure.
    boot_retry: Option<AbortHandle>,
    /// Watch time the store does not have yet.
    watch_tally: WatchTally,
    /// When the watch time was last handed to the store.
    watch_time_stored: Instant,
    /// The store refused the last write of the watch time; the warning is written once.
    watch_time_failing: bool,
}

async fn next_event(events: &mut Option<mpsc::Receiver<PubSubEvent>>) -> Option<PubSubEvent> {
    match events {
        Some(receiver) => receiver.recv().await,
        None => std::future::pending().await,
    }
}

/// Runs a store call with `STORE_TIMEOUT`.
async fn store_call<T>(call: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::time::timeout(STORE_TIMEOUT, call)
        .await
        .unwrap_or_else(|_| Err(FallError::Store("the database did not answer within 6 seconds".to_owned())))
}

fn state_name(state: MinerState) -> &'static str {
    match state {
        MinerState::LoggedOut => "logged_out",
        MinerState::Idle => "idle",
        MinerState::Fetching => "fetching",
        MinerState::Watching => "watching",
        MinerState::Stopped => "stopped",
        MinerState::Error => "error",
    }
}

fn panic_text(error: JoinError) -> String {
    match error.try_into_panic() {
        Ok(payload) => payload
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "no message".to_owned()),
        Err(_) => "no message".to_owned(),
    }
}

impl Actor {
    fn new(deps: EngineDeps, snapshots: watch::Sender<Arc<Snapshot>>) -> Self {
        let state = EngineState { refresh_interval: deps.refresh_interval, ..EngineState::new() };
        Self {
            deps,
            state,
            snapshots,
            jobs: JoinSet::new(),
            kinds: HashMap::new(),
            generation_jobs: Vec::new(),
            pubsub: None,
            events: None,
            pushed_topics: None,
            wake_at: Instant::now(),
            beat_started: Instant::now(),
            step_in_flight: false,
            kick_pending: false,
            claim_beat: None,
            bet_timers: HashMap::new(),
            confirm_jobs: HashMap::new(),
            pending_points_move: None,
            points_move_job: None,
            stale_check: None,
            filler_in_flight: false,
            filler_started: None,
            last_current_answer: None,
            refresh_requested: false,
            reopen_pubsub: false,
            refused_topics: None,
            device_id: None,
            idle_none_logged: false,
            session_epoch: 0,
            boot_retry: None,
            watch_tally: WatchTally::default(),
            watch_time_stored: Instant::now(),
            watch_time_failing: false,
        }
    }

    async fn run(&mut self, mut commands: mpsc::Receiver<Command>) {
        let mut tick = tokio::time::interval(TICK_INTERVAL);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            let before = self.watch_key();
            let message = tokio::select! {
                command = commands.recv() => Message::Command(command),
                event = next_event(&mut self.events), if self.events.is_some() => Message::Event(event),
                done = self.jobs.join_next_with_id(), if !self.jobs.is_empty() => Message::Job(done),
                _ = tick.tick() => Message::Tick,
                () = tokio::time::sleep_until(self.wake_at), if !self.step_in_flight => Message::Wake,
            };
            match message {
                Message::Command(None) => break,
                Message::Command(Some(Command::Shutdown(done))) => {
                    self.shutdown().await;
                    let _ = done.send(());
                    return;
                }
                Message::Command(Some(command)) => self.on_command(command).await,
                Message::Event(Some(event)) => self.on_pubsub_event(event).await,
                Message::Event(None) => {
                    self.log(LogLevel::Warning, "the live connection ended; opening a new one");
                    self.close_pubsub().await;
                    self.reopen_pubsub = true;
                }
                Message::Job(Some(done)) => self.on_job(done).await,
                Message::Job(None) => {}
                Message::Tick => self.on_tick().await,
                Message::Wake => self.on_wake().await,
            }
            self.after_message(before).await;
        }
        self.shutdown().await;
    }

    async fn shutdown(&mut self) {
        self.abort_generation();
        self.jobs.abort_all();
        self.store_watch_time().await;
        self.close_pubsub().await;
    }

    fn now(&self) -> DateTime<Utc> {
        self.deps.clock.now()
    }

    fn log(&self, level: LogLevel, message: impl Into<String>) {
        self.deps.log.log(level, message);
    }

    fn publish(&self) {
        self.snapshots.send_replace(Arc::new(Snapshot::from_state(&self.state)));
    }

    /// Logs only when state or detail changed.
    fn set_state(&mut self, state: MinerState, detail: impl Into<String>) {
        let detail = detail.into();
        if self.state.state == state && self.state.detail == detail {
            return;
        }
        self.log(LogLevel::Info, format!("state: {} ({detail})", state_name(state)));
        self.state.state = state;
        self.state.detail = detail;
    }

    /// Ends the current step sleep now, or the next one when a step job runs.
    fn kick(&mut self) {
        if self.step_in_flight {
            self.kick_pending = true;
        } else {
            self.wake_at = Instant::now();
        }
    }

    /// Schedules the next step `after` from now, unless a kick asked for it sooner.
    fn schedule(&mut self, after: Duration) {
        self.wake_at = if std::mem::take(&mut self.kick_pending) { Instant::now() } else { Instant::now() + after };
    }

    fn spawn_job(&mut self, kind: JobKind, job: impl Future<Output = JobResult> + Send + 'static) -> AbortHandle {
        let handle = self.jobs.spawn(async move { JobDone { kind, result: job.await } });
        self.kinds.insert(handle.id(), kind);
        if kind != JobKind::Session {
            self.generation_jobs.retain(|h| !h.is_finished());
            self.generation_jobs.push(handle.clone());
        }
        handle
    }

    /// Spawns a step job: no other step runs until it reports back.
    fn spawn_step(&mut self, job: impl Future<Output = JobResult> + Send + 'static) {
        self.step_in_flight = true;
        self.spawn_job(JobKind::Step, job);
    }

    /// Aborts every job of the current generation (stop, sign-out, a new session).
    fn abort_generation(&mut self) {
        for handle in self.generation_jobs.drain(..) {
            handle.abort();
        }
        self.step_in_flight = false;
        self.state.beat_in_flight = false;
        self.filler_in_flight = false;
        self.stale_check = None;
        self.claim_beat = None;
        self.watch_tally.pause();
        self.points_move_job = None;
        self.bet_timers.clear();
        self.confirm_jobs.clear();
        self.state.pending_online.clear();
        self.state.pending_claims.clear();
        if let Some((_, reply)) = self.pending_points_move.take() {
            let _ = reply.send(Err(FallError::Cancelled));
        }
        self.wake_at = Instant::now();
    }

    async fn on_job(&mut self, done: std::result::Result<(Id, JobDone), JoinError>) {
        match done {
            Ok((id, JobDone { kind, result })) => {
                self.kinds.remove(&id);
                self.on_result(kind, result).await;
            }
            Err(error) => {
                let error_id = error.id();
                let kind = self.kinds.remove(&error_id);
                if error.is_panic() {
                    let name = kind.map_or("unknown", JobKind::name);
                    self.log(LogLevel::Error, format!("a {name} job panicked: {}", panic_text(error)));
                    self.after_lost_job(kind, error_id);
                }
            }
        }
    }

    /// Clears what a panicked job held, so the engine carries on.
    fn after_lost_job(&mut self, kind: Option<JobKind>, id: Id) {
        match kind {
            Some(JobKind::Step) => {
                self.step_in_flight = false;
                self.state.beat_in_flight = false;
                self.schedule(crate::consts::STEP_PAUSE);
            }
            Some(JobKind::FillerBeat) => self.filler_in_flight = false,
            Some(JobKind::Confirm) => {
                if let Some(channel_id) =
                    self.confirm_jobs.iter().find(|(_, h)| h.id() == id).map(|(channel_id, _)| channel_id.clone())
                {
                    self.confirm_jobs.remove(&channel_id);
                    self.state.pending_online.remove(&channel_id);
                }
            }
            Some(JobKind::PointsMove) => {
                if let Some((_, reply)) = self.pending_points_move.take() {
                    let _ = reply.send(Err(FallError::Cancelled));
                }
            }
            Some(JobKind::IdleStale) => self.stale_check = None,
            _ => {}
        }
    }

    async fn on_result(&mut self, kind: JobKind, result: JobResult) {
        match result {
            JobResult::Connected { generation, purpose, token, outcome } => {
                self.on_connected(generation, purpose, token, outcome).await;
            }
            JobResult::SignedOut { reply, outcome } => self.on_signed_out(reply, outcome).await,
            other if other.generation() != Some(self.state.generation) => {
                // A result of an older generation: its step and flags were reset on the change.
                // A claim Twitch already granted is still written down.
                self.store_stale_claims(&other).await;
                if kind == JobKind::PointsMove
                    && let Some((_, reply)) = self.pending_points_move.take()
                {
                    let _ = reply.send(Err(FallError::Cancelled));
                }
            }
            other if kind == JobKind::Step => self.on_step_done(other).await,
            other => self.on_side_done(kind, other).await,
        }
    }

    fn watch_key(&self) -> WatchKey {
        self.state.watch.as_ref().map(|w| (w.channel.id.clone(), w.mode))
    }

    async fn after_message(&mut self, before: WatchKey) {
        if self.watch_key() != before {
            self.on_watch_changed().await;
        }
        // A stream-down or a rebuilt tracked set cancelled these checks.
        let pending = &self.state.pending_online;
        self.confirm_jobs.retain(|channel_id, handle| {
            let keep = pending.contains(channel_id);
            if !keep {
                handle.abort();
            }
            keep
        });
        // A pending entry without a check (no session at the time) would block the next one.
        let jobs = &self.confirm_jobs;
        self.state.pending_online.retain(|channel_id| jobs.contains_key(channel_id));
        self.sync_topics();
        self.publish();
    }

    /// Every change of the watched channel: the post-claim beat of a channel left behind is
    /// dropped, the watch time pauses while there is no channel, and the points logic restarts its
    /// chest poll on the new channel.
    async fn on_watch_changed(&mut self) {
        let watched_id = self.state.watch.as_ref().map(|w| w.channel.id.clone());
        if let Some((channel_id, handle)) = &self.claim_beat
            && Some(channel_id) != watched_id.as_ref()
        {
            handle.abort();
            self.claim_beat = None;
        }
        if watched_id.is_none() {
            // The same channel may be picked again, and the time without one was not watched.
            self.watch_tally.pause();
        }
        self.state.idle.failing_since = None;
        let now = self.now();
        let watched = self.state.watch.as_ref().map(|w| fall_points::book::WatchedChannel {
            channel_id: w.channel.id.clone(),
            login: w.channel.login.clone(),
        });
        let name = self.state.watch.as_ref().map(|w| w.channel.display_name.clone()).unwrap_or_default();
        let actions = self.state.points.on_watch_changed(watched, &name, now);
        self.run_points_actions(actions).await;
    }

    /// Opens the live connection with a fresh event channel (a session and not stopped).
    fn open_pubsub(&mut self) {
        if self.pubsub.is_some() || self.state.stopped {
            return;
        }
        let Some(session) = &self.state.session else { return };
        let (sender, receiver) = mpsc::channel(QUEUE_CAPACITY);
        let auth = PubSubAuth { token: session.token.clone() };
        self.pubsub = Some(self.deps.pubsub.open(auth, sender));
        self.events = Some(receiver);
        self.pushed_topics = None;
        self.sync_topics();
    }

    async fn close_pubsub(&mut self) {
        self.events = None;
        self.pushed_topics = None;
        self.refused_topics = None;
        if let Some(pubsub) = self.pubsub.take() {
            pubsub.close().await;
        }
    }

    /// Pushes the wanted topic set when it differs from the last one pushed.
    fn sync_topics(&mut self) {
        let (Some(pubsub), Some(session)) = (&self.pubsub, &self.state.session) else { return };
        let tracked: Vec<Channel> = self.state.tracked.values().cloned().collect();
        let watched = self.state.watch.as_ref().map(|w| &w.channel);
        let wanted = topics::wanted_topics(&session.identity.user_id, &tracked, watched, &self.state.points_settings);
        if self.pushed_topics.as_ref() == Some(&wanted) {
            return;
        }
        if self.refused_topics.as_ref() == Some(&wanted) {
            return;
        }
        match pubsub.set_topics(wanted.clone()) {
            Ok(()) => {
                self.pushed_topics = Some(wanted);
                self.refused_topics = None;
            }
            Err(error) => {
                self.log(LogLevel::Warning, format!("the live connection refused the topic set: {error}"));
                self.refused_topics = Some(wanted);
            }
        }
    }
}
