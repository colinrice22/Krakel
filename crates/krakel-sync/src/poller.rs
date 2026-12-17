//! Non-blocking job status poller state machine.

use std::time::Duration;

use crate::client::{KrakelSyncClient, SyncApiError};
use crate::types::{JobStatus, SyncJob};

pub const FAST_POLL_INTERVAL: Duration = Duration::from_secs(2);
pub const SLOW_POLL_INTERVAL: Duration = Duration::from_secs(5);
pub const FAST_POLL_WINDOW: Duration = Duration::from_secs(30);
pub const MAX_POLL_DURATION: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PollerState {
    Polling,
    Ready,
    Review,
    Failed,
    TimedOut,
}

impl PollerState {
    pub fn is_terminal(self) -> bool {
        !matches!(self, Self::Polling)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollUpdate {
    pub job: SyncJob,
    pub state: PollerState,
    pub next_poll_in: Option<Duration>,
}

#[derive(Debug, thiserror::Error)]
pub enum PollerError {
    #[error(transparent)]
    Api(#[from] SyncApiError),
    #[error("job {job_id} polling timed out after {elapsed:?}")]
    TimedOut { job_id: String, elapsed: Duration },
}

#[derive(Debug, Clone)]
pub struct JobPoller {
    job_id: String,
    elapsed: Duration,
    state: PollerState,
    last_job: Option<SyncJob>,
    poll_count: u32,
}

impl JobPoller {
    pub fn new(job_id: impl Into<String>) -> Self {
        Self {
            job_id: job_id.into(),
            elapsed: Duration::ZERO,
            state: PollerState::Polling,
            last_job: None,
            poll_count: 0,
        }
    }

    /// `2s` during the first 30s, then `5s` up to 5 minutes; `None` at timeout.
    pub fn poll_interval(elapsed: Duration) -> Option<Duration> {
        if elapsed >= MAX_POLL_DURATION {
            None
        } else if elapsed < FAST_POLL_WINDOW {
            Some(FAST_POLL_INTERVAL)
        } else {
            Some(SLOW_POLL_INTERVAL)
        }
    }

    pub fn with_elapsed(mut self, elapsed: Duration) -> Self {
        self.elapsed = elapsed;
        if elapsed >= MAX_POLL_DURATION {
            self.state = PollerState::TimedOut;
        }
        self
    }

    pub fn job_id(&self) -> &str {
        &self.job_id
    }

    pub fn elapsed(&self) -> Duration {
        self.elapsed
    }

    pub fn state(&self) -> PollerState {
        self.state
    }

    pub fn last_job(&self) -> Option<&SyncJob> {
        self.last_job.as_ref()
    }

    pub fn poll_count(&self) -> u32 {
        self.poll_count
    }

    pub fn next_delay(&self) -> Option<Duration> {
        if self.state.is_terminal() {
            None
        } else {
            Self::poll_interval(self.elapsed)
        }
    }

    /// Advance the poller clock without blocking.
    pub fn advance(&mut self, delta: Duration) -> Option<Duration> {
        if self.state.is_terminal() {
            return None;
        }
        self.elapsed += delta;
        if self.elapsed >= MAX_POLL_DURATION {
            self.state = PollerState::TimedOut;
            return None;
        }
        self.next_delay()
    }

    /// Record a fetched job and map its status to the poller state machine.
    pub fn observe(&mut self, job: SyncJob) -> PollUpdate {
        self.state = match job.status {
            JobStatus::Ready => PollerState::Ready,
            JobStatus::Review => PollerState::Review,
            JobStatus::Failed | JobStatus::Rejected => PollerState::Failed,
            _ => PollerState::Polling,
        };
        if !self.state.is_terminal() && self.elapsed >= MAX_POLL_DURATION {
            self.state = PollerState::TimedOut;
        }
        self.last_job = Some(job.clone());
        PollUpdate {
            job,
            state: self.state,
            next_poll_in: self.next_delay(),
        }
    }

    /// Fetch one status update. Terminal pollers return `Ok(None)`.
    pub async fn poll_once(
        &mut self,
        client: &KrakelSyncClient,
    ) -> Result<Option<PollUpdate>, SyncApiError> {
        if self.state.is_terminal() {
            return Ok(None);
        }
        if self.elapsed >= MAX_POLL_DURATION {
            self.state = PollerState::TimedOut;
            return Ok(None);
        }
        let job = client.get_job(&self.job_id).await?;
        self.poll_count += 1;
        Ok(Some(self.observe(job)))
    }

    /// Drive the state machine with async sleeps, invoking `on_update` per poll.
    pub async fn wait_for_terminal<F>(
        mut self,
        client: &KrakelSyncClient,
        mut on_update: F,
    ) -> Result<SyncJob, PollerError>
    where
        F: FnMut(&PollUpdate),
    {
        loop {
            let Some(update) = self.poll_once(client).await? else {
                return Err(PollerError::TimedOut {
                    job_id: self.job_id,
                    elapsed: self.elapsed,
                });
            };
            let state = update.state;
            let job = update.job.clone();
            let delay = update.next_poll_in;
            on_update(&update);
            if state.is_terminal() {
                return if state == PollerState::TimedOut {
                    Err(PollerError::TimedOut {
                        job_id: self.job_id,
                        elapsed: self.elapsed,
                    })
                } else {
                    Ok(job)
                };
            }
            let Some(delay) = delay else {
                return Err(PollerError::TimedOut {
                    job_id: self.job_id,
                    elapsed: self.elapsed,
                });
            };
            tokio::time::sleep(delay).await;
            self.advance(delay);
        }
    }
}
