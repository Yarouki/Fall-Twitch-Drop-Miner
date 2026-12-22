//! One Twitch PubSub websocket.
//!
//! [`WsPubSubFactory`] opens a connection task per sign-in. The task keeps the topic set the
//! engine asks for, re-sends every LISTEN after a reconnect, keeps the socket alive with
//! control-frame pings, and turns MESSAGE frames into `fall_model::PubSubEvent`s. One
//! connection is enough, because the budget in `fall_model::pubsub` stays within its 50 topics.

pub mod connection;
pub mod consts;
pub mod decode;
pub mod frames;
pub mod proxy;
pub mod topics;

use std::collections::BTreeSet;
use std::sync::PoisonError;

use async_trait::async_trait;
use fall_model::pubsub::TOPICS_PER_CONNECTION;
use fall_model::{FallError, Logger, PubSub, PubSubAuth, PubSubEvent, PubSubFactory, Result, Topic};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use crate::connection::Options;

/// The production factory.
#[derive(Debug, Clone)]
pub struct WsPubSubFactory {
    log: Logger,
}

impl WsPubSubFactory {
    /// `open` spawns a tokio task, so call it from inside the runtime.
    pub fn new(log: Logger) -> Self {
        Self { log }
    }
}

impl PubSubFactory for WsPubSubFactory {
    fn open(&self, auth: PubSubAuth, events: mpsc::Sender<PubSubEvent>) -> Box<dyn PubSub> {
        Box::new(WsPubSub::spawn(Options::default(), auth, events, self.log.clone()))
    }
}

/// Handle to one running connection task.
#[derive(Debug)]
pub struct WsPubSub {
    /// Updated with `send_replace`, which never fails when the task has ended.
    topics: watch::Sender<BTreeSet<Topic>>,
    cancel: CancellationToken,
    /// Awaited by `close`.
    task: std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
    log: Logger,
}

impl WsPubSub {
    pub(crate) fn spawn(options: Options, auth: PubSubAuth, events: mpsc::Sender<PubSubEvent>, log: Logger) -> Self {
        let (topics, wanted) = watch::channel(BTreeSet::new());
        let cancel = CancellationToken::new();
        let task = tokio::spawn(connection::run_with(options, auth, wanted, events, cancel.clone(), log.clone()));
        Self { topics, cancel, task: std::sync::Mutex::new(Some(task)), log }
    }
}

#[async_trait]
impl PubSub for WsPubSub {
    fn set_topics(&self, topics: BTreeSet<Topic>) -> Result<()> {
        if topics.len() > TOPICS_PER_CONNECTION {
            return Err(FallError::PubSub(format!(
                "{} topics exceed the limit of {TOPICS_PER_CONNECTION} for one connection",
                topics.len()
            )));
        }
        self.topics.send_replace(topics);
        Ok(())
    }

    async fn close(&self) {
        self.cancel.cancel();
        let task = self.task.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(task) = task
            && let Err(err) = task.await
        {
            self.log.error(format!("websocket task failed: {err}"));
        }
    }
}

impl Drop for WsPubSub {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}
