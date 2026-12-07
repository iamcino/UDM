//! A test completion guard measures inactivity, with a separate absolute cap.
use std::time::Duration;

pub struct ProgressGuard {
    idle: Duration,
    cap: Duration,
    last_progress: Duration,
    high_water: [u64; 4],
}
impl ProgressGuard {
    pub fn new(idle: Duration, cap: Duration) -> Self {
        assert!(cap >= idle);
        Self {
            idle,
            cap,
            last_progress: Duration::ZERO,
            high_water: [0; 4],
        }
    }
    /// Only increasing received bytes, completed segments, successful opens and
    /// admission-probe bytes renew the guard. Pending opens and repeated samples
    /// cannot keep a dead worker alive; neither can counters rolling backwards.
    pub fn observe(&mut self, elapsed: Duration, progress: [u64; 4]) -> Result<(), &'static str> {
        if elapsed >= self.cap {
            return Err("absolute cap");
        }
        let mut advanced = false;
        for (old, new) in self.high_water.iter_mut().zip(progress) {
            if new > *old {
                *old = new;
                advanced = true;
            }
        }
        if advanced {
            self.last_progress = elapsed;
        }
        if elapsed.saturating_sub(self.last_progress) >= self.idle {
            return Err("no observable progress");
        }
        Ok(())
    }
    pub fn idle_for(&self, elapsed: Duration) -> Duration {
        elapsed.saturating_sub(self.last_progress)
    }
}
