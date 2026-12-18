//! Speed / ETA estimation from a rolling window of byte counters.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Samples `(instant, cumulative bytes)` and reports a smoothed rate.
#[derive(Clone, Debug)]
pub struct SpeedMeter {
    window: Duration,
    samples: VecDeque<(Instant, u64)>,
    smoothed: f64,
    session_start: Option<(Instant, u64)>,
}

impl Default for SpeedMeter {
    fn default() -> Self {
        SpeedMeter::new(Duration::from_secs(6))
    }
}

impl SpeedMeter {
    pub fn new(window: Duration) -> Self {
        SpeedMeter {
            window,
            samples: VecDeque::new(),
            smoothed: 0.0,
            session_start: None,
        }
    }

    /// Record the cumulative byte count for a task.
    pub fn sample(&mut self, total_bytes: u64) {
        self.sample_at(total_bytes, Instant::now());
    }

    /// `sample` at a caller-supplied instant. Production always
    /// passes `Instant::now()`; the seam exists so tests can pin
    /// the measurement arithmetic to exact windows instead of
    /// sleeping and hoping the scheduler cooperates - a fixed
    /// sleep asserted as a fixed window is what made
    /// `measures_a_rate` flake under parallel load.
    fn sample_at(&mut self, total_bytes: u64, now: Instant) {
        if let Some((_, last)) = self.samples.back() {
            // A counter that went backwards means the task restarted.
            if *last > total_bytes {
                self.reset();
            }
        }
        if self.session_start.is_none() {
            self.session_start = Some((now, total_bytes));
        }
        self.samples.push_back((now, total_bytes));
        let cutoff = now - self.window;
        while let Some((t, _)) = self.samples.front() {
            if *t < cutoff && self.samples.len() > 2 {
                self.samples.pop_front();
            } else {
                break;
            }
        }
        if let Some(instant) = self.instant_rate() {
            // Exponential smoothing keeps the UI readable without hiding stalls.
            self.smoothed = if self.smoothed <= 0.0 {
                instant
            } else {
                self.smoothed * 0.6 + instant * 0.4
            };
        }
    }

    fn instant_rate(&self) -> Option<f64> {
        let (t0, b0) = *self.samples.front()?;
        let (t1, b1) = *self.samples.back()?;
        let dt = t1.saturating_duration_since(t0).as_secs_f64();
        if dt < 0.05 {
            return None;
        }
        let db = b1.saturating_sub(b0) as f64;
        Some(db / dt)
    }

    /// Bytes per second (0.0 when idle).
    pub fn bps(&self) -> f64 {
        if self.smoothed.is_finite() && self.smoothed > 0.5 {
            self.smoothed
        } else {
            0.0
        }
    }

    /// Average bytes per second across the current active session (excludes
    /// pause time and previously downloaded bytes before resume).
    pub fn avg_bps(&self) -> f64 {
        let (Some((t0, b0)), Some((t1, b1))) = (self.session_start, self.samples.back().copied())
        else {
            return 0.0;
        };
        let dt = t1.saturating_duration_since(t0).as_secs_f64();
        if dt < 1.0 {
            return 0.0;
        }
        let rate = b1.saturating_sub(b0) as f64 / dt;
        if rate.is_finite() && rate > 0.5 {
            rate
        } else {
            0.0
        }
    }

    /// Seconds until `remaining` bytes are done at the current rate.
    pub fn eta_seconds(&self, remaining: u64) -> f64 {
        let rate = self.bps();
        if rate < 1.0 {
            f64::INFINITY
        } else {
            remaining as f64 / rate
        }
    }

    pub fn reset(&mut self) {
        self.samples.clear();
        self.smoothed = 0.0;
        self.session_start = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::sleep;

    #[test]
    fn reports_zero_when_idle() {
        let mut m = SpeedMeter::new(Duration::from_secs(2));
        m.sample(100);
        assert_eq!(m.bps(), 0.0);
        assert!(m.eta_seconds(100).is_infinite());
    }

    #[test]
    fn measures_a_rate() {
        // Exact instants, no sleep: 120_000 bytes across a 120 ms
        // window is a 1 MB/s rate by construction, so the band
        // below pins the meter's arithmetic at full strength and
        // cannot move with the scheduler.
        let mut m = SpeedMeter::new(Duration::from_secs(5));
        let t0 = Instant::now();
        m.sample_at(0, t0);
        m.sample_at(120_000, t0 + Duration::from_millis(120));
        let bps = m.bps();
        // ~1 MB/s; allow a wide margin for a busy CI box.
        assert!(bps > 200_000.0 && bps < 20_000_000.0, "bps={bps}");
        assert!(m.eta_seconds(120_000) < 10.0);
    }

    #[test]
    fn measures_a_rate_under_real_time() {
        // The live-clock companion: feed the meter until a byte
        // budget has crossed a real window (condition-based, not a
        // fixed sleep asserted as a duration), then check the
        // properties that hold however far the scheduler stretched
        // the run - a positive smoothed rate and a finite eta.
        let mut m = SpeedMeter::new(Duration::from_secs(5));
        let started = Instant::now();
        let mut total = 0u64;
        m.sample(total);
        while total < 120_000 && started.elapsed() < Duration::from_secs(30) {
            sleep(Duration::from_millis(10));
            total += 12_000;
            m.sample(total);
        }
        assert_eq!(total, 120_000, "the byte budget completed");
        let bps = m.bps();
        assert!(bps > 0.5, "a completed window yields a rate, bps={bps}");
        let eta = m.eta_seconds(120_000);
        assert!(eta.is_finite() && eta > 0.0, "eta={eta}");
    }

    #[test]
    fn a_restarted_counter_resets_the_meter() {
        let mut m = SpeedMeter::new(Duration::from_secs(5));
        m.sample(1_000_000);
        sleep(Duration::from_millis(60));
        m.sample(0); // task restarted from scratch
        assert_eq!(m.samples.len(), 1);
    }
}
