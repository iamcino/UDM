//! "When everything is done": sleep or shut down after the last download,
//! and keep the computer awake until then.
//!
//! The choice lasts for this run of UDM only. A shutdown that stays armed
//! after a restart would surprise people days later. Before anything
//! happens a countdown shows in the main window, and a new download stops it.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::ComponentHandle;

use crate::power::{self, Action};
use crate::state::{show_main_window, toast, Gui};
use crate::AfterDonePage;

/// How long the person has to say no.
const COUNTDOWN: Duration = Duration::from_secs(60);
/// The gap between one file and the next is not "done".
const SETTLE: Duration = Duration::from_secs(4);
const TICK: Duration = Duration::from_millis(500);

/// What the engine is doing, reduced to what matters here.
#[derive(Clone, Debug, Default)]
pub(crate) struct Work {
    /// Something downloads, waits for a slot, will be retried by itself or
    /// is being unpacked.
    pub busy: bool,
    /// Queues that are running now.
    pub running: BTreeSet<u64>,
    /// Queues with files that wait for a planned start.
    pub planned: BTreeSet<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Idle,
    Counting(u64),
    Fire(Action),
}

#[derive(Default)]
pub(crate) struct AfterDone {
    action: Action,
    /// Something ran since the choice was made. Choosing "Shut down" while
    /// nothing downloads must not turn the computer off.
    worked: bool,
    ran: BTreeSet<u64>,
    quiet_since: Option<Instant>,
    deadline: Option<Instant>,
    checked: Option<Instant>,
    awake: bool,
}

impl AfterDone {
    fn choose(&mut self, action: Action) {
        *self = AfterDone {
            action,
            checked: self.checked,
            awake: self.awake,
            ..AfterDone::default()
        };
    }

    fn step(&mut self, work: &Work, now: Instant) -> Step {
        if self.action == Action::Nothing {
            return Step::Idle;
        }
        self.ran.extend(&work.running);
        self.worked |= work.busy;
        // A queue planned for tonight still has to run. One that already ran
        // since the choice left its files for another night.
        let later = work.planned.iter().any(|id| !self.ran.contains(id));
        if work.busy || later || !self.worked {
            self.quiet_since = None;
            self.deadline = None;
            return Step::Idle;
        }
        let since = *self.quiet_since.get_or_insert(now);
        if now.duration_since(since) < SETTLE {
            return Step::Idle;
        }
        let deadline = *self.deadline.get_or_insert(now + COUNTDOWN);
        let left = deadline.saturating_duration_since(now);
        if left.is_zero() {
            let action = self.action;
            self.choose(Action::Nothing);
            return Step::Fire(action);
        }
        Step::Counting(left.as_secs_f64().ceil() as u64)
    }
}

fn work(g: &Gui) -> Work {
    let totals = g.engine.totals();
    let waiting = g.engine.queue_waiting();
    let mut work = Work {
        busy: totals.active + totals.queued > 0 || g.unpacker.borrow().busy(),
        ..Work::default()
    };
    for view in g.engine.queue_views() {
        if view.running {
            work.running.insert(view.id);
        } else if view.next.is_some() && view.members.iter().any(|id| waiting.contains(id)) {
            work.planned.insert(view.id);
        }
    }
    if !work.busy && totals.failed > 0 {
        work.busy = g
            .engine
            .snapshot()
            .iter()
            .any(|t| g.engine.auto_retry_in(t.id).is_some());
    }
    work
}

pub(crate) fn wire(ui: &crate::AppWindow, g: &Rc<Gui>) {
    let page = ui.global::<AfterDonePage>();
    let gui = g.clone();
    page.on_choose(move |index| choose(&gui, Action::from_index(index)));
    let gui = g.clone();
    page.on_cancel(move || choose(&gui, Action::Nothing));
    let gui = g.clone();
    page.on_now(move || {
        let action = gui.after_done.borrow().action;
        choose(&gui, Action::Nothing);
        fire(&gui, action);
    });
}

fn choose(g: &Rc<Gui>, action: Action) {
    g.after_done.borrow_mut().choose(action);
    show(g, action as i32, 0);
}

fn show(g: &Rc<Gui>, choice: i32, seconds: u64) {
    if let Some(ui) = g.ui.upgrade() {
        let page = ui.global::<AfterDonePage>();
        page.set_choice(choice);
        // The dialog keeps its words while it closes.
        if seconds > 0 {
            page.set_counting(choice);
            page.set_message(message(choice, seconds, ui.get_language_index() == 1).into());
        }
        page.set_seconds(seconds as i32);
    }
}

fn message(choice: i32, seconds: u64, vi: bool) -> String {
    match (Action::from_index(choice), vi) {
        (Action::Sleep, true) => format!("Đã tải xong tất cả. Máy sẽ ngủ sau {seconds} giây."),
        (Action::Sleep, false) => {
            format!("Every download is done. The computer goes to sleep in {seconds} s.")
        }
        (_, true) => format!("Đã tải xong tất cả. Máy sẽ tắt sau {seconds} giây."),
        (_, false) => format!("Every download is done. The computer shuts down in {seconds} s."),
    }
}

fn fire(g: &Rc<Gui>, action: Action) {
    tracing::info!(?action, "every download is done");
    if let Err(error) = power::perform(action) {
        tracing::warn!(?action, %error, "Windows refused");
        toast(g, error, true);
    }
}

/// Called on every refresh; does its work twice a second.
pub(crate) fn tick(g: &Rc<Gui>) {
    let now = Instant::now();
    let (step, was_counting, awake_change) = {
        let mut state = g.after_done.borrow_mut();
        if state.checked.is_some_and(|at| now - at < TICK) {
            return;
        }
        state.checked = Some(now);
        let work = work(g);
        let was_counting = state.deadline.is_some();
        let step = state.step(&work, now);
        let awake = work.busy && g.engine.settings().keep_awake;
        let change = (awake != state.awake).then_some(awake);
        state.awake = awake;
        (step, was_counting, change)
    };
    if let Some(on) = awake_change {
        power::keep_awake(on);
    }
    let choice = g.after_done.borrow().action as i32;
    match step {
        Step::Idle => {
            if was_counting {
                show(g, choice, 0);
            }
        }
        Step::Counting(seconds) => {
            if !was_counting {
                show_main_window(g);
            }
            show(g, choice, seconds);
        }
        Step::Fire(action) => {
            show(g, 0, 0);
            fire(g, action);
        }
    }
}

#[cfg(test)]
pub(crate) fn show_countdown_for_test(g: &Rc<Gui>, seconds: u64) {
    let choice = g.after_done.borrow().action as i32;
    show(g, choice, seconds);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, seconds: u64) -> Instant {
        start + Duration::from_secs(seconds)
    }

    fn busy() -> Work {
        Work {
            busy: true,
            ..Work::default()
        }
    }

    fn armed(action: Action) -> AfterDone {
        let mut state = AfterDone::default();
        state.choose(action);
        state
    }

    #[test]
    fn nothing_chosen_does_nothing() {
        let t = Instant::now();
        let mut s = AfterDone::default();
        s.step(&busy(), t);
        assert_eq!(s.step(&Work::default(), at(t, 500)), Step::Idle);
    }

    #[test]
    fn choosing_while_idle_waits_for_a_download() {
        let t = Instant::now();
        let mut s = armed(Action::ShutDown);
        for second in 0..200 {
            assert_eq!(s.step(&Work::default(), at(t, second)), Step::Idle);
        }
    }

    #[test]
    fn counts_down_after_the_last_file_and_fires_once() {
        let t = Instant::now();
        let mut s = armed(Action::Sleep);
        assert_eq!(s.step(&busy(), t), Step::Idle);
        assert_eq!(s.step(&Work::default(), at(t, 1)), Step::Idle);
        assert_eq!(s.step(&Work::default(), at(t, 5)), Step::Counting(60));
        assert_eq!(s.step(&Work::default(), at(t, 35)), Step::Counting(30));
        assert_eq!(
            s.step(&Work::default(), at(t, 65)),
            Step::Fire(Action::Sleep)
        );
        assert_eq!(s.step(&Work::default(), at(t, 66)), Step::Idle);
        assert_eq!(s.action, Action::Nothing);
    }

    #[test]
    fn a_new_download_stops_the_countdown_and_keeps_the_choice() {
        let t = Instant::now();
        let mut s = armed(Action::ShutDown);
        s.step(&busy(), t);
        s.step(&Work::default(), at(t, 1));
        assert_eq!(s.step(&Work::default(), at(t, 40)), Step::Counting(60));
        assert_eq!(s.step(&busy(), at(t, 50)), Step::Idle);
        s.step(&Work::default(), at(t, 200));
        assert_eq!(s.step(&Work::default(), at(t, 204)), Step::Counting(60));
    }

    #[test]
    fn waits_for_a_queue_planned_for_tonight_but_not_for_its_next_night() {
        let t = Instant::now();
        let mut s = armed(Action::ShutDown);
        let planned = Work {
            planned: BTreeSet::from([1]),
            ..Work::default()
        };
        s.step(&busy(), t);
        assert_eq!(s.step(&planned, at(t, 100)), Step::Idle);
        let running = Work {
            busy: true,
            running: BTreeSet::from([1]),
            ..Work::default()
        };
        assert_eq!(s.step(&running, at(t, 200)), Step::Idle);
        s.step(&planned, at(t, 300));
        assert_eq!(s.step(&planned, at(t, 304)), Step::Counting(60));
    }
}
