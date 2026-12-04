//! B3 payload byte-budget service (DEC5, Sona condition 7 / GA5).
//!
//! Runtime policy first: persistence (`speed_policies.v1`) rides the B1
//! schema 4->5 migration. One owner per Engine; GUI/CLI/queues/transports
//! share it. A delivered byte is charged exactly once to each distinct
//! applicable scope (file, app aggregate, queue aggregate). The file default
//! and a per-file override select ONE file budget, never two serial buckets.
//!
//! Time is monotonic (`tokio::time::Instant`, fake-clock friendly). Refill is
//! lazy and checked fixed-point with fractional carry: capacity C = r bytes
//! (at most one second of allowance), initial credit 0, saturating. There is
//! no background refill task and no polling loop; zero ready workers means
//! zero timers. The accounting lock is short and never held across an await.

use std::collections::{HashMap, HashSet, VecDeque};
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use parking_lot::Mutex;
use tokio::sync::{oneshot, Notify};
use tokio::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

use crate::error::{Error, Result};

/// Maximum bytes one grant may deliver in a single turn (R).
pub const READ_QUANTUM: u64 = 64 * 1024;

/// Waiter registrations are bounded; one per pending payload request.
const MAX_WAITERS: usize = 4096;

const NANOS_PER_SEC: u128 = 1_000_000_000;

/// Tagged aggregate/default cap. Numeric 0 is invalid, never off-or-unlimited.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cap {
    #[default]
    Disabled,
    Capped(NonZeroU64),
}

impl Cap {
    /// Bytes/sec constructor; rejects 0 (tagged-state law).
    pub fn capped(bytes_per_sec: u64) -> Result<Self> {
        NonZeroU64::new(bytes_per_sec)
            .map(Cap::Capped)
            .ok_or_else(|| Error::Other("speed cap of 0 bytes/sec is invalid; use Disabled".into()))
    }

    pub fn rate(self) -> Option<u64> {
        match self {
            Cap::Disabled => None,
            Cap::Capped(r) => Some(r.get()),
        }
    }
}

/// Per-file override. Unlimited bypasses ONLY the file default, never the
/// queue/app aggregates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileLimit {
    #[default]
    Inherit,
    Unlimited,
    Capped(NonZeroU64),
}

impl FileLimit {
    pub fn capped(bytes_per_sec: u64) -> Result<Self> {
        NonZeroU64::new(bytes_per_sec)
            .map(FileLimit::Capped)
            .ok_or_else(|| Error::Other("file limit of 0 bytes/sec is invalid".into()))
    }
}

/// Revision-tagged policy set. `revision` is assigned by the service on edit;
/// callers pass content. Membership (task -> stable queue id) is published in
/// the same revision as the queue caps so a queue switch is atomic.
#[derive(Clone, Debug, Default)]
pub struct SpeedPolicies {
    pub revision: u64,
    pub default_file: Cap,
    pub app: Cap,
    pub queue: HashMap<u64, Cap>,
    pub file: HashMap<u64, FileLimit>,
    pub membership: HashMap<u64, u64>,
}

impl SpeedPolicies {
    fn any_capped(&self) -> bool {
        self.default_file.rate().is_some()
            || self.app.rate().is_some()
            || self.queue.values().any(|c| c.rate().is_some())
            || self
                .file
                .values()
                .any(|f| matches!(f, FileLimit::Capped(_)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    App,
    Queue(u64),
    File(u64),
}

struct Bucket {
    rate: u64,
    credit: u64,
    /// Fractional nanobytes carried between refills (< 1e9).
    carry_ns: u64,
    last: Instant,
    epoch: u64,
}

impl Bucket {
    fn new(rate: u64, now: Instant, epoch: u64) -> Self {
        Bucket {
            rate,
            credit: 0,
            carry_ns: 0,
            last: now,
            epoch,
        }
    }

    /// Saturating checked fixed-point refill at the current rate.
    fn refill(&mut self, now: Instant) {
        let elapsed = now.saturating_duration_since(self.last);
        let nanobytes = elapsed.as_nanos() * self.rate as u128;
        let mut whole = u64::try_from(nanobytes / NANOS_PER_SEC).unwrap_or(u64::MAX);
        let frac = (nanobytes % NANOS_PER_SEC) as u64 + self.carry_ns;
        whole += frac / NANOS_PER_SEC as u64;
        self.carry_ns = frac % NANOS_PER_SEC as u64;
        self.credit = self.rate.min(self.credit.saturating_add(whole));
        self.last = now;
    }

    /// Monotonic instant at which `need` whole bytes are available,
    /// accounting for the fractional carry. Never polls: one timer per wait.
    fn ready_at(&self, need: u64) -> Instant {
        if self.credit >= need {
            return self.last;
        }
        let bytes = (need - self.credit) as u128;
        let needed_ns = (bytes * NANOS_PER_SEC - self.carry_ns as u128).div_ceil(self.rate as u128);
        self.last + Duration::from_nanos(needed_ns as u64)
    }
}

struct Waiter {
    id: u64,
    generation: u64,
    max_bytes: u64,
    respond: oneshot::Sender<Result<Permit>>,
    notify: Arc<Notify>,
    deadline: Instant,
}

struct Inner {
    self_ref: Weak<PayloadBudgetService>,
    policies: SpeedPolicies,
    buckets: HashMap<Scope, Bucket>,
    /// Committed delivered bytes per scope; survives bucket removal so a
    /// disable cannot erase measurement history.
    committed: HashMap<Scope, u64>,
    /// Limit-induced wait per task, deliberately outside stall/retry accounting.
    throttle_wait_ns: HashMap<u64, u128>,
    generations: HashMap<u64, u64>,
    waiters: HashMap<u64, VecDeque<Waiter>>,
    /// Round-robin rotation over tasks with waiters.
    rr: VecDeque<u64>,
    waiter_count: usize,
    next_epoch: u64,
    next_waiter_id: u64,
}

/// One shared budget owner per Engine.
pub struct PayloadBudgetService {
    inner: Mutex<Inner>,
    /// Cheap hot-path presence branch: false while every policy is disabled.
    active: AtomicBool,
}

impl std::fmt::Debug for PayloadBudgetService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let inner = self.inner.lock();
        f.debug_struct("PayloadBudgetService")
            .field("revision", &inner.policies.revision)
            .field("buckets", &inner.buckets.len())
            .field("waiters", &inner.waiter_count)
            .finish()
    }
}

/// A reserved grant. Commit immediately before publishing payload bytes;
/// dropping an uncommitted permit refunds at most its reserved credit to the
/// same bucket epoch, clamped to capacity. Commit and refund are exactly-once.
pub struct Permit {
    pub len: usize,
    pub revision: u64,
    inner: Option<PermitInner>,
}

struct PermitInner {
    service: Arc<PayloadBudgetService>,
    charges: Vec<(Scope, u64, u64)>,
}

impl std::fmt::Debug for Permit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Permit")
            .field("len", &self.len)
            .field("revision", &self.revision)
            .field("committed", &self.inner.is_none())
            .finish()
    }
}

impl Permit {
    /// Charge the delivered bytes. Consumes the permit; no refund afterwards.
    pub fn commit(mut self) {
        if let Some(inner) = self.inner.take() {
            let mut state = inner.service.inner.lock();
            for (scope, _epoch, len) in &inner.charges {
                *state.committed.entry(*scope).or_insert(0) += len;
            }
        }
    }

    fn refund_locked(state: &mut Inner, charges: &[(Scope, u64, u64)]) {
        for (scope, epoch, len) in charges {
            if let Some(bucket) = state.buckets.get_mut(scope) {
                if bucket.epoch == *epoch {
                    bucket.credit = bucket.rate.min(bucket.credit.saturating_add(*len));
                }
            }
        }
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        if let Some(inner) = self.inner.take() {
            let mut state = inner.service.inner.lock();
            Self::refund_locked(&mut state, &inner.charges);
            // Refunded credit is immediately usable by blocked waiters.
            wake_all(&state);
            dispatch_locked(&mut state, Instant::now());
        }
    }
}

/// Optional per-task consuming context. `None` from
/// [`PayloadBudgetService::context_for`] means every applicable scope is
/// disabled/unlimited: the consumer keeps the original raw read loop with no
/// service interaction.
#[derive(Clone, Debug)]
pub struct BudgetContext {
    service: Arc<PayloadBudgetService>,
    pub task_id: u64,
    pub generation: u64,
}

impl BudgetContext {
    /// Request up to `max_bytes` (grants may be smaller; a 1 byte/sec cap
    /// never waits for an impossible full-quantum grant). Waits happen here,
    /// outside any network stall timeout.
    pub async fn request(&self, max_bytes: u64, cancel: &CancellationToken) -> Result<Permit> {
        self.service.request(self, max_bytes, cancel).await
    }

    /// Attribute a limit-induced wait to this task, outside stall/retry accounting.
    pub fn note_throttle_wait(&self, wait: Duration) {
        self.service.note_throttle_wait(self.task_id, wait);
    }

    /// False once every applicable scope is disabled: the consumer drains its
    /// pending bytes unthrottled and returns to the original raw read loop.
    pub fn is_active(&self) -> bool {
        self.service.is_active()
    }
}

impl PayloadBudgetService {
    pub fn new() -> Arc<Self> {
        Arc::new_cyclic(|weak| PayloadBudgetService {
            inner: Mutex::new(Inner {
                self_ref: weak.clone(),
                policies: SpeedPolicies::default(),
                buckets: HashMap::new(),
                committed: HashMap::new(),
                throttle_wait_ns: HashMap::new(),
                generations: HashMap::new(),
                waiters: HashMap::new(),
                rr: VecDeque::new(),
                waiter_count: 0,
                next_epoch: 1,
                next_waiter_id: 1,
            }),
            active: AtomicBool::new(false),
        })
    }

    /// Cheap policy-presence branch for the hot path (no lock).
    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Relaxed)
    }

    pub fn policies(&self) -> SpeedPolicies {
        self.inner.lock().policies.clone()
    }

    /// Publish a policy revision: refill at old rates to the edit instant,
    /// clamp credit to new capacities (no free full bucket), drop disabled
    /// scopes, fence membership switches, wake sleepers. Enabling starts at 0.
    pub fn set_policies(&self, mut next: SpeedPolicies) {
        let mut state = self.inner.lock();
        next.revision = state.policies.revision + 1;
        self.publish_locked(&mut state, next);
    }

    /// Publish `next` at the revision it already carries. Startup and
    /// membership projection use this so a stored speed revision is not
    /// moved into a new domain.
    pub fn restore_policies(&self, next: SpeedPolicies) {
        let mut state = self.inner.lock();
        self.publish_locked(&mut state, next);
    }

    /// Wake every sleeper without refilling, fencing, or charging a retry.
    pub fn wake(&self) {
        wake_all(&self.inner.lock());
    }

    fn publish_locked(&self, state: &mut Inner, next: SpeedPolicies) {
        let now = Instant::now();

        let old_membership = state.policies.membership.clone();
        let mut fence_queues: HashSet<u64> = HashSet::new();
        for (t, q) in &next.membership {
            if old_membership.get(t) != Some(q) {
                if let Some(old) = old_membership.get(t) {
                    fence_queues.insert(*old);
                }
                fence_queues.insert(*q);
            }
        }
        for (t, old) in &old_membership {
            if !next.membership.contains_key(t) {
                fence_queues.insert(*old);
            }
        }

        let scopes: Vec<Scope> = state.buckets.keys().copied().collect();
        for scope in scopes {
            let new_rate = match scope {
                Scope::App => next.app.rate(),
                Scope::Queue(q) => next.queue.get(&q).and_then(|c| c.rate()),
                Scope::File(t) => effective_file_rate(&next, t),
            };
            let fence = matches!(scope, Scope::Queue(q) if fence_queues.contains(&q));
            let epoch = state.next_epoch;
            let mut keep = true;
            {
                let bucket = state
                    .buckets
                    .get_mut(&scope)
                    .expect("scope listed from buckets");
                bucket.refill(now);
                match new_rate {
                    None => keep = false,
                    Some(rate) => {
                        bucket.rate = rate;
                        bucket.credit = bucket.credit.min(rate);
                        if fence {
                            bucket.epoch = epoch;
                        }
                    }
                }
            }
            if keep {
                if fence && new_rate.is_some() {
                    state.next_epoch += 1;
                }
            } else {
                state.buckets.remove(&scope);
            }
        }
        state.policies = next;
        self.active
            .store(state.policies.any_capped(), Ordering::Relaxed);
        wake_all(state);
        dispatch_locked(state, now);
    }

    /// Register the current run generation for a task. Fences stale waiters
    /// exactly once; preserves scope buckets so retries/resume cannot mint
    /// bursts.
    pub fn begin_run(&self, task_id: u64, generation: u64) {
        let mut state = self.inner.lock();
        state.generations.insert(task_id, generation);
        let mut stale = Vec::new();
        let mut empty = false;
        if let Some(queue) = state.waiters.get_mut(&task_id) {
            let mut kept = VecDeque::new();
            while let Some(w) = queue.pop_front() {
                if w.generation != generation {
                    stale.push(w);
                } else {
                    kept.push_back(w);
                }
            }
            *queue = kept;
            empty = queue.is_empty();
        }
        if empty {
            state.waiters.remove(&task_id);
            state.rr.retain(|t| *t != task_id);
        }
        for w in stale {
            let _ = w.respond.send(Err(Error::StaleGeneration {
                stale: w.generation,
                current: generation,
            }));
            state.waiter_count = state.waiter_count.saturating_sub(1);
        }
        dispatch_locked(&mut state, Instant::now());
    }

    /// Task removal: drop its file bucket, generation and waiters. Aggregate
    /// buckets belong to the app/queue, not the task, and stay.
    pub fn retire_task(&self, task_id: u64) {
        let mut state = self.inner.lock();
        state.buckets.remove(&Scope::File(task_id));
        state.generations.remove(&task_id);
        if let Some(queue) = state.waiters.remove(&task_id) {
            for w in queue {
                let _ = w.respond.send(Err(Error::Cancelled));
                state.waiter_count = state.waiter_count.saturating_sub(1);
            }
        }
        state.rr.retain(|t| *t != task_id);
    }

    /// The optional consuming context for a run. `None` = no applicable
    /// capped scope; the consumer must keep the original raw loop.
    pub fn context_for(self: &Arc<Self>, task_id: u64, generation: u64) -> Option<BudgetContext> {
        let state = self.inner.lock();
        if applicable(&state.policies, task_id).is_empty() {
            return None;
        }
        Some(BudgetContext {
            service: self.clone(),
            task_id,
            generation,
        })
    }

    /// Committed delivered bytes for a scope (exact enforcement counters).
    pub fn committed_bytes(&self, scope: Scope) -> u64 {
        self.inner
            .lock()
            .committed
            .get(&scope)
            .copied()
            .unwrap_or(0)
    }

    pub fn waiter_count(&self) -> usize {
        self.inner.lock().waiter_count
    }

    /// Record time a consumer spent waiting for budget. This is not a network
    /// stall and never spends retry allowance; GA5 requires the two accountings
    /// stay separable.
    pub fn note_throttle_wait(&self, task_id: u64, wait: Duration) {
        let mut state = self.inner.lock();
        *state.throttle_wait_ns.entry(task_id).or_insert(0) += wait.as_nanos();
    }

    pub fn throttle_wait(&self, task_id: u64) -> Duration {
        let nanos = self
            .inner
            .lock()
            .throttle_wait_ns
            .get(&task_id)
            .copied()
            .unwrap_or(0);
        Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
    }

    async fn request(
        self: &Arc<Self>,
        ctx: &BudgetContext,
        max_bytes: u64,
        cancel: &CancellationToken,
    ) -> Result<Permit> {
        if max_bytes == 0 {
            return Err(Error::Other("zero-length budget request".into()));
        }
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let notify = Arc::new(Notify::new());
        let (tx, mut rx) = oneshot::channel();
        let mut notified = Box::pin(notify.notified());
        let id;
        let mut deadline;
        {
            let mut state = self.inner.lock();
            let current = state.generations.get(&ctx.task_id).copied().unwrap_or(0);
            if current != ctx.generation {
                return Err(Error::StaleGeneration {
                    stale: ctx.generation,
                    current,
                });
            }
            if state.waiter_count >= MAX_WAITERS {
                return Err(Error::Other("budget waiter set is full".into()));
            }
            id = state.next_waiter_id;
            state.next_waiter_id += 1;
            let now = Instant::now();
            let first_waiter = state.waiters.get(&ctx.task_id).is_none_or(|q| q.is_empty());
            state
                .waiters
                .entry(ctx.task_id)
                .or_default()
                .push_back(Waiter {
                    id,
                    generation: ctx.generation,
                    max_bytes,
                    respond: tx,
                    notify: notify.clone(),
                    deadline: now,
                });
            if first_waiter {
                state.rr.push_back(ctx.task_id);
            }
            state.waiter_count += 1;
            dispatch_locked(&mut state, now);
            deadline = waiter_deadline(&state, ctx.task_id, id)
                .unwrap_or_else(|| now + Duration::from_secs(3600));
            // Enable while still holding the lock: an edit between
            // registration and the first poll must not lose its wakeup.
            notified.as_mut().enable();
        }
        loop {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    self.remove_waiter(ctx.task_id, id);
                    return Err(Error::Cancelled);
                }
                resp = &mut rx => {
                    return resp.map_err(|_| Error::Cancelled)?;
                }
                _ = notified.as_mut() => {}
                _ = tokio::time::sleep_until(deadline) => {}
            }
            let mut state = self.inner.lock();
            dispatch_locked(&mut state, Instant::now());
            deadline = waiter_deadline(&state, ctx.task_id, id)
                .unwrap_or_else(|| Instant::now() + Duration::from_secs(3600));
            notified = Box::pin(notify.notified());
            notified.as_mut().enable();
        }
    }

    fn remove_waiter(&self, task_id: u64, id: u64) {
        let mut state = self.inner.lock();
        let mut removed = false;
        let mut empty = false;
        if let Some(queue) = state.waiters.get_mut(&task_id) {
            if let Some(pos) = queue.iter().position(|w| w.id == id) {
                queue.remove(pos);
                removed = true;
            }
            empty = queue.is_empty();
        }
        if removed {
            state.waiter_count = state.waiter_count.saturating_sub(1);
        }
        if empty {
            state.waiters.remove(&task_id);
            state.rr.retain(|t| *t != task_id);
        }
    }
}

fn effective_file_rate(p: &SpeedPolicies, task_id: u64) -> Option<u64> {
    match p.file.get(&task_id) {
        Some(FileLimit::Unlimited) => None,
        Some(FileLimit::Capped(r)) => Some(r.get()),
        _ => p.default_file.rate(),
    }
}

/// Distinct applicable capped scopes for a task, in charge order.
fn applicable(p: &SpeedPolicies, task_id: u64) -> Vec<(Scope, u64)> {
    let mut out = Vec::with_capacity(3);
    if let Some(rate) = effective_file_rate(p, task_id) {
        out.push((Scope::File(task_id), rate));
    }
    if let Some(rate) = p.app.rate() {
        out.push((Scope::App, rate));
    }
    if let Some(q) = p.membership.get(&task_id) {
        if let Some(rate) = p.queue.get(q).and_then(|c| c.rate()) {
            out.push((Scope::Queue(*q), rate));
        }
    }
    out
}

fn wake_all(state: &Inner) {
    for queue in state.waiters.values() {
        for w in queue {
            w.notify.notify_one();
        }
    }
}

fn waiter_deadline(state: &Inner, task_id: u64, id: u64) -> Option<Instant> {
    state
        .waiters
        .get(&task_id)?
        .iter()
        .find(|w| w.id == id)
        .map(|w| w.deadline)
}

/// Round-robin over ready tasks, one grant of at most R per task per pass.
/// Refill/check ALL applicable scopes under the one lock, then reserve
/// atomically or reserve none.
fn dispatch_locked(state: &mut Inner, now: Instant) {
    let passes = state.rr.len();
    // Blocked tasks keep head priority for the next dispatch: a task that
    // was passed over must be served before the grantee's next turn, or a
    // many-waiter task monopolizes every refill.
    let mut passed_over: Vec<u64> = Vec::new();
    for _ in 0..passes {
        let Some(task_id) = state.rr.pop_front() else {
            break;
        };
        let head_generation = match state.waiters.get(&task_id).and_then(|q| q.front()) {
            Some(w) => w.generation,
            None => {
                state.waiters.remove(&task_id);
                continue;
            }
        };
        let current = state.generations.get(&task_id).copied().unwrap_or(0);
        if head_generation != current {
            let w = state
                .waiters
                .get_mut(&task_id)
                .unwrap()
                .pop_front()
                .unwrap();
            state.waiter_count = state.waiter_count.saturating_sub(1);
            let _ = w.respond.send(Err(Error::StaleGeneration {
                stale: w.generation,
                current,
            }));
            if state.waiters.get(&task_id).is_some_and(|q| !q.is_empty()) {
                state.rr.push_back(task_id);
            } else {
                state.waiters.remove(&task_id);
            }
            continue;
        }

        let max_bytes = state.waiters[&task_id][0].max_bytes;
        let scopes = applicable(&state.policies, task_id);
        // Sleep until a useful target, never per-byte at high rates: at most
        // one quantum, one request, or one second of allowance (the capacity).
        let target = max_bytes.min(READ_QUANTUM);
        let mut grant = target;
        let mut deadline = now;
        let mut blocked = false;
        for (scope, rate) in &scopes {
            if !state.buckets.contains_key(scope) {
                let epoch = state.next_epoch;
                state.next_epoch += 1;
                state.buckets.insert(*scope, Bucket::new(*rate, now, epoch));
            }
            let bucket = state.buckets.get_mut(scope).expect("ensured above");
            bucket.refill(now);
            let need = target.min(*rate);
            if bucket.credit < need {
                blocked = true;
                deadline = deadline.max(bucket.ready_at(need));
            } else {
                grant = grant.min(bucket.credit);
            }
        }
        if blocked || grant == 0 {
            // Refresh EVERY waiter, not just the head: a non-head waiter left
            // on a past deadline would busy-spin until it becomes head.
            if let Some(q) = state.waiters.get_mut(&task_id) {
                for w in q.iter_mut() {
                    w.deadline = deadline;
                }
            }
            passed_over.push(task_id);
            continue;
        }

        let mut charges = Vec::with_capacity(scopes.len());
        for (scope, _) in &scopes {
            let bucket = state.buckets.get_mut(scope).expect("ensured above");
            bucket.credit -= grant;
            charges.push((*scope, bucket.epoch, grant));
        }
        let revision = state.policies.revision;
        let w = state
            .waiters
            .get_mut(&task_id)
            .unwrap()
            .pop_front()
            .unwrap();
        state.waiter_count = state.waiter_count.saturating_sub(1);
        let service = state
            .self_ref
            .upgrade()
            .expect("service alive while inner lock is held");
        let permit = Permit {
            len: grant as usize,
            revision,
            inner: Some(PermitInner { service, charges }),
        };
        // A failed send means the receiver was cancelled: take the inner
        // reservation and refund here. Permit::drop must NOT run while this
        // lock is held (it would re-lock), hence the explicit take.
        if let Err(Ok(mut permit)) = w.respond.send(Ok(permit)) {
            if let Some(inner) = permit.inner.take() {
                Permit::refund_locked(&mut *state, &inner.charges);
            }
        }
        if state.waiters.get(&task_id).is_some_and(|q| !q.is_empty()) {
            state.rr.push_back(task_id);
        } else {
            state.waiters.remove(&task_id);
        }
    }
    for t in passed_over.into_iter().rev() {
        state.rr.push_front(t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::task::JoinHandle;

    fn app_policy(rate: u64) -> SpeedPolicies {
        SpeedPolicies {
            app: Cap::capped(rate).unwrap(),
            ..Default::default()
        }
    }

    fn spawn_req(
        svc: &Arc<PayloadBudgetService>,
        task: u64,
        gen: u64,
        max: u64,
        cancel: CancellationToken,
    ) -> JoinHandle<Result<Permit>> {
        let ctx = svc.context_for(task, gen).expect("policy active");
        tokio::spawn(async move { ctx.request(max, &cancel).await })
    }

    async fn settle() {
        tokio::task::yield_now().await;
    }

    #[tokio::test(start_paused = true)]
    async fn refill_and_burst_ceiling() {
        let svc = PayloadBudgetService::new();
        svc.set_policies(app_policy(1024));
        svc.begin_run(1, 1);
        let h = spawn_req(&svc, 1, 1, 512, CancellationToken::new());
        settle().await;
        tokio::time::advance(Duration::from_millis(500)).await;
        let p = h.await.unwrap().unwrap();
        assert_eq!(p.len, 512);
        p.commit();
        // Idle far beyond capacity: credit saturates at C = r (one second).
        let h2 = spawn_req(&svc, 1, 1, READ_QUANTUM, CancellationToken::new());
        settle().await;
        tokio::time::advance(Duration::from_secs(10)).await;
        let p2 = h2.await.unwrap().unwrap();
        assert_eq!(p2.len, 1024);
        p2.commit();
        assert_eq!(svc.committed_bytes(Scope::App), 1536);
    }

    #[tokio::test(start_paused = true)]
    async fn tiny_rate_keeps_fractional_carry() {
        let svc = PayloadBudgetService::new();
        svc.set_policies(app_policy(1));
        svc.begin_run(1, 1);
        let h = spawn_req(&svc, 1, 1, READ_QUANTUM, CancellationToken::new());
        settle().await;
        for _ in 0..10 {
            tokio::time::advance(Duration::from_millis(100)).await;
        }
        let p = h.await.unwrap().unwrap();
        assert_eq!(
            p.len, 1,
            "1 B/s must grant single bytes, never wait for 64 KiB"
        );
        p.commit();
        let h2 = spawn_req(&svc, 1, 1, READ_QUANTUM, CancellationToken::new());
        settle().await;
        tokio::time::advance(Duration::from_millis(999)).await;
        settle().await;
        assert!(!h2.is_finished(), "0.999 byte of credit must not grant");
        tokio::time::advance(Duration::from_millis(1)).await;
        let p2 = h2.await.unwrap().unwrap();
        assert_eq!(p2.len, 1, "fractional carry must survive refills");
        p2.commit();
    }

    #[tokio::test(start_paused = true)]
    async fn multi_scope_atomic_min_and_equal_charge() {
        let svc = PayloadBudgetService::new();
        let mut p = app_policy(1000);
        p.file.insert(1, FileLimit::capped(100).unwrap());
        p.queue.insert(7, Cap::capped(200).unwrap());
        p.membership.insert(1, 7);
        svc.set_policies(p);
        svc.begin_run(1, 1);
        let h = spawn_req(&svc, 1, 1, READ_QUANTUM, CancellationToken::new());
        settle().await;
        tokio::time::advance(Duration::from_secs(1)).await;
        let permit = h.await.unwrap().unwrap();
        assert_eq!(permit.len, 100, "slowest applicable scope bounds the grant");
        permit.commit();
        assert_eq!(svc.committed_bytes(Scope::File(1)), 100);
        assert_eq!(svc.committed_bytes(Scope::App), 100);
        assert_eq!(svc.committed_bytes(Scope::Queue(7)), 100);
    }

    #[tokio::test(start_paused = true)]
    async fn default_and_override_select_one_file_bucket() {
        let svc = PayloadBudgetService::new();
        let mut p = SpeedPolicies {
            default_file: Cap::capped(100).unwrap(),
            ..Default::default()
        };
        p.file.insert(1, FileLimit::capped(50).unwrap());
        svc.set_policies(p);
        svc.begin_run(1, 1);
        let h = spawn_req(&svc, 1, 1, READ_QUANTUM, CancellationToken::new());
        settle().await;
        tokio::time::advance(Duration::from_secs(1)).await;
        let permit = h.await.unwrap().unwrap();
        assert_eq!(
            permit.len, 50,
            "override replaces the default, never serializes"
        );
        permit.commit();
        assert_eq!(svc.committed_bytes(Scope::File(1)), 50);
    }

    #[tokio::test(start_paused = true)]
    async fn unlimited_bypasses_default_not_aggregates() {
        let svc = PayloadBudgetService::new();
        let mut p = app_policy(1000);
        p.default_file = Cap::capped(100).unwrap();
        p.file.insert(1, FileLimit::Unlimited);
        svc.set_policies(p);
        svc.begin_run(1, 1);
        assert!(svc.context_for(1, 1).is_some(), "aggregate still applies");
        let h = spawn_req(&svc, 1, 1, READ_QUANTUM, CancellationToken::new());
        settle().await;
        tokio::time::advance(Duration::from_secs(1)).await;
        let permit = h.await.unwrap().unwrap();
        assert_eq!(permit.len, 1000);
        permit.commit();
        assert_eq!(svc.committed_bytes(Scope::File(1)), 0);
        assert_eq!(svc.committed_bytes(Scope::App), 1000);
    }

    #[tokio::test(start_paused = true)]
    async fn cancel_while_asleep_removes_waiter() {
        let svc = PayloadBudgetService::new();
        svc.set_policies(app_policy(1));
        svc.begin_run(1, 1);
        let cancel = CancellationToken::new();
        let h = spawn_req(&svc, 1, 1, READ_QUANTUM, cancel.clone());
        settle().await;
        tokio::time::advance(Duration::from_millis(100)).await;
        assert_eq!(svc.waiter_count(), 1);
        cancel.cancel();
        let err = h.await.unwrap().unwrap_err();
        assert!(matches!(err, Error::Cancelled));
        assert_eq!(svc.waiter_count(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn drop_refunds_and_wakes_blocked_waiter() {
        let svc = PayloadBudgetService::new();
        svc.set_policies(app_policy(1024));
        svc.begin_run(1, 1);
        svc.begin_run(2, 1);
        let a = spawn_req(&svc, 1, 1, 512, CancellationToken::new());
        let b = spawn_req(&svc, 2, 1, 512, CancellationToken::new());
        settle().await;
        tokio::time::advance(Duration::from_millis(500)).await;
        let pa = a.await.unwrap().unwrap();
        assert_eq!(pa.len, 512);
        assert!(!b.is_finished());
        drop(pa); // uncommitted: refund 512 to the same epoch
        settle().await;
        let pb = b.await.unwrap().unwrap();
        assert_eq!(pb.len, 512, "refunded credit must be immediately usable");
        pb.commit();
        assert_eq!(svc.committed_bytes(Scope::App), 512);
    }

    #[tokio::test(start_paused = true)]
    async fn refund_clamps_to_capacity() {
        let svc = PayloadBudgetService::new();
        svc.set_policies(app_policy(1024));
        svc.begin_run(1, 1);
        let h = spawn_req(&svc, 1, 1, 512, CancellationToken::new());
        settle().await;
        tokio::time::advance(Duration::from_millis(500)).await;
        let p = h.await.unwrap().unwrap();
        // Let the bucket saturate while the permit stays uncommitted.
        tokio::time::advance(Duration::from_secs(5)).await;
        drop(p);
        let h2 = spawn_req(&svc, 1, 1, READ_QUANTUM, CancellationToken::new());
        settle().await;
        settle().await;
        let p2 = h2.await.unwrap().unwrap();
        assert_eq!(p2.len, 1024, "refund must clamp to C = r, not overflow");
        p2.commit();
    }

    #[tokio::test(start_paused = true)]
    async fn commit_charges_exactly_once() {
        let svc = PayloadBudgetService::new();
        svc.set_policies(app_policy(1024));
        svc.begin_run(1, 1);
        let h = spawn_req(&svc, 1, 1, 512, CancellationToken::new());
        settle().await;
        tokio::time::advance(Duration::from_millis(500)).await;
        let p = h.await.unwrap().unwrap();
        let len = p.len as u64;
        p.commit(); // consumes; Drop afterwards must not refund
        settle().await;
        assert_eq!(svc.committed_bytes(Scope::App), len);
    }

    #[tokio::test(start_paused = true)]
    async fn generation_fence_preserves_buckets() {
        let svc = PayloadBudgetService::new();
        svc.set_policies(app_policy(1024));
        svc.begin_run(1, 1);
        let old = spawn_req(&svc, 1, 1, READ_QUANTUM, CancellationToken::new());
        settle().await;
        tokio::time::advance(Duration::from_millis(500)).await; // credit 512
        svc.begin_run(1, 2);
        let err = old.await.unwrap().unwrap_err();
        assert!(matches!(
            err,
            Error::StaleGeneration {
                stale: 1,
                current: 2
            }
        ));
        assert_eq!(svc.waiter_count(), 0);
        // The retry inherits the accumulated credit: no fresh burst, no reset.
        let new = spawn_req(&svc, 1, 2, 512, CancellationToken::new());
        settle().await;
        let p = new.await.unwrap().unwrap();
        assert_eq!(p.len, 512);
        p.commit();
    }

    #[tokio::test(start_paused = true)]
    async fn stale_context_rejected_without_waiting() {
        let svc = PayloadBudgetService::new();
        svc.set_policies(app_policy(1));
        svc.begin_run(1, 1);
        let ctx = svc.context_for(1, 1).unwrap();
        svc.begin_run(1, 2);
        let err = ctx
            .request(64, &CancellationToken::new())
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            Error::StaleGeneration {
                stale: 1,
                current: 2
            }
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn cap_down_clamps_and_wakes_immediately() {
        let svc = PayloadBudgetService::new();
        svc.set_policies(app_policy(1024));
        svc.begin_run(1, 1);
        let h = spawn_req(&svc, 1, 1, READ_QUANTUM, CancellationToken::new());
        settle().await;
        tokio::time::advance(Duration::from_millis(500)).await; // credit 512
        assert!(!h.is_finished());
        svc.set_policies(app_policy(256));
        settle().await;
        let p = h.await.unwrap().unwrap();
        assert_eq!(
            p.len, 256,
            "credit clamped to new capacity, granted on edit wake"
        );
        p.commit();
    }

    #[tokio::test(start_paused = true)]
    async fn cap_up_mints_no_free_bucket() {
        let svc = PayloadBudgetService::new();
        svc.set_policies(app_policy(1024));
        svc.begin_run(1, 1);
        let h = spawn_req(&svc, 1, 1, READ_QUANTUM, CancellationToken::new());
        settle().await;
        tokio::time::advance(Duration::from_millis(500)).await; // credit 512 at old rate
        svc.set_policies(app_policy(2048));
        settle().await;
        assert!(!h.is_finished(), "cap raise must not fill the new bucket");
        tokio::time::advance(Duration::from_millis(750)).await;
        let p = h.await.unwrap().unwrap();
        assert_eq!(p.len, 2048);
        p.commit();
    }

    #[tokio::test(start_paused = true)]
    async fn disable_frees_waiters_reenable_starts_at_zero() {
        let svc = PayloadBudgetService::new();
        svc.set_policies(app_policy(1024));
        svc.begin_run(1, 1);
        let h = spawn_req(&svc, 1, 1, READ_QUANTUM, CancellationToken::new());
        settle().await;
        tokio::time::advance(Duration::from_millis(500)).await;
        svc.set_policies(SpeedPolicies::default());
        assert!(!svc.is_active());
        assert!(
            svc.context_for(1, 1).is_none(),
            "disabled means original raw loop"
        );
        settle().await;
        let p = h.await.unwrap().unwrap();
        assert_eq!(
            p.len, READ_QUANTUM as usize,
            "pending request completes unthrottled"
        );
        p.commit();
        svc.set_policies(app_policy(1024));
        assert!(svc.is_active());
        let h2 = spawn_req(&svc, 1, 1, READ_QUANTUM, CancellationToken::new());
        settle().await;
        settle().await;
        assert!(!h2.is_finished(), "re-enabled bucket starts at zero credit");
        tokio::time::advance(Duration::from_secs(1)).await;
        let p2 = h2.await.unwrap().unwrap();
        assert_eq!(p2.len, 1024);
        p2.commit();
    }

    #[tokio::test(start_paused = true)]
    async fn queue_switch_fences_uncommitted_grants() {
        let svc = PayloadBudgetService::new();
        let mut p = SpeedPolicies::default();
        p.queue.insert(7, Cap::capped(1024).unwrap());
        p.queue.insert(8, Cap::capped(1024).unwrap());
        p.membership.insert(1, 7);
        p.membership.insert(2, 7);
        svc.set_policies(p.clone());
        svc.begin_run(1, 1);
        svc.begin_run(2, 1);
        let h = spawn_req(&svc, 1, 1, 512, CancellationToken::new());
        settle().await;
        tokio::time::advance(Duration::from_millis(500)).await;
        let permit = h.await.unwrap().unwrap();
        assert_eq!(permit.len, 512);
        // Task 1 switches to queue 8; queue 7's epoch is fenced.
        p.membership.insert(1, 8);
        svc.set_policies(p);
        drop(permit); // refund must be rejected: old epoch
        let h2 = spawn_req(&svc, 2, 1, 512, CancellationToken::new());
        settle().await;
        settle().await;
        assert!(!h2.is_finished(), "fenced refund must not credit queue 7");
        tokio::time::advance(Duration::from_millis(500)).await;
        let p2 = h2.await.unwrap().unwrap();
        assert_eq!(p2.len, 512);
        p2.commit();
        assert_eq!(svc.committed_bytes(Scope::Queue(7)), 512);
        assert_eq!(svc.committed_bytes(Scope::Queue(8)), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn round_robin_eight_segments_equal_one_segment() {
        let svc = PayloadBudgetService::new();
        svc.set_policies(app_policy(1024));
        svc.begin_run(1, 1);
        svc.begin_run(2, 1);
        let mut big = Vec::new();
        for _ in 0..8 {
            big.push(spawn_req(
                &svc,
                1,
                1,
                READ_QUANTUM,
                CancellationToken::new(),
            ));
        }
        let small = spawn_req(&svc, 2, 1, READ_QUANTUM, CancellationToken::new());
        settle().await;
        tokio::time::advance(Duration::from_secs(1)).await;
        settle().await;
        settle().await;
        let mid_done = big.iter().filter(|h| h.is_finished()).count();
        assert_eq!(
            mid_done, 1,
            "first second of credit goes to one task, not 8 waiters"
        );
        assert!(!small.is_finished());
        tokio::time::advance(Duration::from_secs(1)).await;
        settle().await;
        settle().await;
        let mut big_done = 0u64;
        for h in &big {
            if h.is_finished() {
                big_done += 1;
            }
        }
        assert!(
            small.is_finished(),
            "the passed-over task must get the next refill"
        );
        let ps = small.await.unwrap().unwrap();
        assert_eq!(ps.len, 1024);
        ps.commit();
        assert_eq!(
            big_done, 1,
            "8 waiters must not out-share 1 waiter over 2 s"
        );
        for h in big {
            if h.is_finished() {
                let p = h.await.unwrap().unwrap();
                assert_eq!(p.len, 1024);
                p.commit();
            } else {
                h.abort();
            }
        }
        assert_eq!(svc.committed_bytes(Scope::App), 2048);
    }

    #[tokio::test(start_paused = true)]
    async fn non_head_waiters_sleep_to_next_credit_deadline() {
        let svc = PayloadBudgetService::new();
        svc.set_policies(app_policy(1024));
        svc.begin_run(1, 1);
        let start = Instant::now();
        let cancel = CancellationToken::new();
        let a = spawn_req(&svc, 1, 1, READ_QUANTUM, cancel.clone());
        let b = spawn_req(&svc, 1, 1, READ_QUANTUM, cancel.clone());
        settle().await;
        settle().await;
        {
            let state = svc.inner.lock();
            let q = state.waiters.get(&1).expect("two waiters registered");
            assert_eq!(q.len(), 2);
            for w in q {
                assert_eq!(
                    w.deadline,
                    start + Duration::from_secs(1),
                    "every waiter must sleep to the next-credit deadline; a past \
                     deadline makes non-head waiters busy-spin (GA5 no-spin)"
                );
            }
        }
        cancel.cancel();
        assert!(matches!(a.await.unwrap(), Err(Error::Cancelled)));
        assert!(matches!(b.await.unwrap(), Err(Error::Cancelled)));
        assert_eq!(svc.waiter_count(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn grant_never_exceeds_quantum() {
        let svc = PayloadBudgetService::new();
        svc.set_policies(app_policy(1 << 30));
        svc.begin_run(1, 1);
        let h = spawn_req(&svc, 1, 1, 1 << 20, CancellationToken::new());
        settle().await;
        tokio::time::advance(Duration::from_millis(1)).await;
        let p = h.await.unwrap().unwrap();
        assert_eq!(p.len, READ_QUANTUM as usize);
        p.commit();
    }

    #[tokio::test(start_paused = true)]
    async fn zero_ready_workers_means_no_refill_state() {
        let svc = PayloadBudgetService::new();
        svc.set_policies(app_policy(1024));
        tokio::time::advance(Duration::from_secs(60)).await;
        assert_eq!(svc.waiter_count(), 0);
        assert!(
            svc.inner.lock().buckets.is_empty(),
            "no background refill task"
        );
        assert_eq!(svc.committed_bytes(Scope::App), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn retire_drops_file_scope_keeps_aggregates() {
        let svc = PayloadBudgetService::new();
        let mut p = app_policy(1024);
        p.default_file = Cap::capped(1024).unwrap();
        svc.set_policies(p);
        svc.begin_run(1, 1);
        let h = spawn_req(&svc, 1, 1, 512, CancellationToken::new());
        settle().await;
        tokio::time::advance(Duration::from_millis(500)).await;
        let permit = h.await.unwrap().unwrap();
        permit.commit();
        svc.retire_task(1);
        let state = svc.inner.lock();
        assert!(!state.buckets.contains_key(&Scope::File(1)));
        assert!(state.buckets.contains_key(&Scope::App));
        assert!(!state.generations.contains_key(&1));
        drop(state);
        assert_eq!(svc.committed_bytes(Scope::App), 512);
        assert_eq!(
            svc.committed_bytes(Scope::File(1)),
            512,
            "history survives removal"
        );
    }

    #[test]
    fn numeric_zero_is_invalid_not_off() {
        assert!(Cap::capped(0).is_err());
        assert!(FileLimit::capped(0).is_err());
        assert_eq!(Cap::default(), Cap::Disabled);
        assert_eq!(FileLimit::default(), FileLimit::Inherit);
    }

    #[tokio::test(start_paused = true)]
    async fn waiter_set_is_bounded() {
        let svc = PayloadBudgetService::new();
        svc.set_policies(app_policy(1));
        svc.begin_run(1, 1);
        svc.inner.lock().waiter_count = MAX_WAITERS;
        let ctx = svc.context_for(1, 1).unwrap();
        let err = ctx
            .request(64, &CancellationToken::new())
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Other(_)));
        svc.inner.lock().waiter_count = 0;
    }
}
