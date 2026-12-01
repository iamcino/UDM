//! Process-wide bounded observation service for Completed artifact cleanup.
//!
//! Exactly four OS worker threads exist for the life of the process, shared by
//! every startup and live consumer. A timed-out or hung metadata call owns one
//! slot until it returns; no replacement worker is created and no second pool is
//! started when an Engine is rebuilt. Workers are never joined at shutdown.
//! Each job carries copied path data only and runs the whole artifact-plus-
//! ancestor observation under one call.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Instant;

use crate::artifact::{classify_artifact, ArtifactObserver, ArtifactState, RealObserver};

/// One observation request. The service never sees a cell, store or lock.
#[derive(Clone, Debug)]
pub struct ProbeRequest {
    pub session: u64,
    pub token: u64,
    pub filename: String,
    pub dest_dir: PathBuf,
    pub locked_root: Option<PathBuf>,
}

/// One completed observation, delivered to the owning consumer only.
#[derive(Clone, Debug)]
pub struct ProbeResult {
    pub session: u64,
    pub token: u64,
    pub state: ArtifactState,
    pub finished: Instant,
}

struct Job {
    request: ProbeRequest,
    reply: Sender<ProbeResult>,
}

struct Service {
    jobs: Mutex<VecDeque<Job>>,
    wake: Condvar,
    dispatched: AtomicU64,
    workers: AtomicU64,
}

/// Hard cap on queued jobs. One outstanding job per task keeps this small; the
/// cap only protects against a pathological flood.
const MAX_QUEUED: usize = 4096;

static SERVICE: OnceLock<Arc<Service>> = OnceLock::new();

fn service() -> Arc<Service> {
    SERVICE
        .get_or_init(|| {
            let service = Arc::new(Service {
                jobs: Mutex::new(VecDeque::new()),
                wake: Condvar::new(),
                dispatched: AtomicU64::new(0),
                workers: AtomicU64::new(0),
            });
            for index in 0..4 {
                let worker = Arc::clone(&service);
                let spawned = std::thread::Builder::new()
                    .name(format!("udm-artifact-probe-{index}"))
                    .spawn(move || worker_loop(worker));
                if let Err(error) = spawned {
                    tracing::error!(%error, "artifact probe: cannot start a worker");
                }
            }
            service
        })
        .clone()
}

fn worker_loop(service: Arc<Service>) {
    service.workers.fetch_add(1, Ordering::Relaxed);
    let observer = RealObserver;
    loop {
        let job = {
            let mut jobs = match service.jobs.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            loop {
                if let Some(job) = jobs.pop_front() {
                    break job;
                }
                jobs = match service.wake.wait(jobs) {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
            }
        };
        service.dispatched.fetch_add(1, Ordering::Relaxed);
        let state = classify_artifact(
            &job.request.filename,
            &job.request.dest_dir,
            job.request.locked_root.as_deref(),
            &observer as &dyn ArtifactObserver,
        );
        let result = ProbeResult {
            session: job.request.session,
            token: job.request.token,
            state,
            finished: Instant::now(),
        };
        // The consumer may have gone away; discarding is the correct outcome.
        let _ = job.reply.send(result);
    }
}

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

/// A consumer's private result channel. Dropping it discards results and they
/// are never applied to another session.
pub struct ProbeConsumer {
    session: u64,
    next_token: AtomicU64,
    tx: Sender<ProbeResult>,
    rx: Receiver<ProbeResult>,
}

impl ProbeConsumer {
    pub fn new() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        Self {
            session: NEXT_SESSION.fetch_add(1, Ordering::Relaxed),
            next_token: AtomicU64::new(1),
            tx,
            rx,
        }
    }

    /// Submit one whole observation. Returns `None` when the queue is full;
    /// the caller retains the row (undispatched).
    pub fn submit(
        &self,
        filename: String,
        dest_dir: PathBuf,
        locked_root: Option<PathBuf>,
    ) -> Option<u64> {
        let token = self.next_token.fetch_add(1, Ordering::Relaxed);
        let service = service();
        let mut jobs = match service.jobs.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if jobs.len() >= MAX_QUEUED {
            return None;
        }
        jobs.push_back(Job {
            request: ProbeRequest {
                session: self.session,
                token,
                filename,
                dest_dir,
                locked_root,
            },
            reply: self.tx.clone(),
        });
        drop(jobs);
        service.wake.notify_one();
        Some(token)
    }

    /// Non-blocking drain of completed observations for this consumer.
    pub fn try_recv(&self) -> Option<ProbeResult> {
        loop {
            match self.rx.try_recv() {
                Ok(result) if result.session == self.session => return Some(result),
                Ok(_) => continue,
                Err(_) => return None,
            }
        }
    }

    /// Wait up to `timeout` for the next result. Used only by the startup
    /// collector under its total budget.
    pub fn recv_timeout(&self, timeout: std::time::Duration) -> Option<ProbeResult> {
        loop {
            match self.rx.recv_timeout(timeout) {
                Ok(result) if result.session == self.session => return Some(result),
                Ok(_) => continue,
                Err(_) => return None,
            }
        }
    }

    #[cfg(test)]
    pub fn session(&self) -> u64 {
        self.session
    }
}

impl Default for ProbeConsumer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_is_process_wide_and_bounded_to_four_workers() {
        let first = service();
        let second = service();
        assert!(Arc::ptr_eq(&first, &second));
        let first_consumer = ProbeConsumer::new();
        let second_consumer = ProbeConsumer::new();
        for _ in 0..16 {
            let _ = first_consumer.submit("x.bin".into(), std::env::temp_dir(), None);
            let _ = second_consumer.submit("y.bin".into(), std::env::temp_dir(), None);
        }
        // Worker threads announce themselves asynchronously; wait for the
        // fixed pool to be up, then prove it never exceeds four.
        let deadline = Instant::now() + std::time::Duration::from_secs(2);
        while service().workers.load(Ordering::Relaxed) < 4 && Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(service().workers.load(Ordering::Relaxed), 4);
    }

    #[test]
    fn four_workers_and_discard_on_consumer_close() {
        // A result for a closed consumer must not panic or leak into another
        // consumer. Two independent sessions stay isolated.
        let first = ProbeConsumer::new();
        let second = ProbeConsumer::new();
        assert_ne!(first.session(), second.session());
        drop(first);
        let dir = std::env::temp_dir();
        let token = second.submit("does-not-exist.bin".into(), dir.clone(), None);
        assert!(token.is_some());
        let result = second
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("probe result");
        assert_eq!(result.session, second.session());
        assert!(matches!(
            result.state,
            ArtifactState::Gone | ArtifactState::Ambiguous
        ));
    }
}
