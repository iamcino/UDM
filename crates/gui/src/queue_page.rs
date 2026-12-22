//! The Queues page: shows [`usagi::Engine::queue_views`] and turns edits into
//! engine calls. Nothing is decided here; the engine owns when a queue runs.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use usagi::engine::queue_run::{QueuePlan, QueueView};
use usagi::engine::schedule::{LocalTime, Naive, WeekdaySet};
use usagi::engine::TaskSnapshot;
use usagi::TaskState;

use crate::state::{refresh, toast, Gui};
use crate::{AppWindow, QueueFile, QueuePage, QueueTab};

/// What the page last took from the engine, so a refresh never overwrites a
/// field that is being edited.
#[derive(Default)]
pub(crate) struct Shown {
    /// The queue the person picked. 0 means the first one.
    chosen: u64,
    /// The queue whose plan fills the fields, with that plan.
    plan: Option<(u64, Option<QueuePlan>)>,
}

fn is_vietnamese(ui: &AppWindow) -> bool {
    ui.get_language_index() == 1
}

fn tr(ui: &AppWindow, key: &'static str) -> String {
    if is_vietnamese(ui) {
        crate::i18n::vi(key).to_string()
    } else {
        key.to_string()
    }
}

fn queue_name(view: &QueueView, vietnamese: bool) -> String {
    if view.main {
        if vietnamese {
            "Hàng đợi chính".into()
        } else {
            "Main queue".into()
        }
    } else {
        view.name.clone()
    }
}

/// `today 23:00`, `tomorrow 06:00`, `Fri 25/12 23:00`.
pub(crate) fn when(at: Naive, now: Naive, vietnamese: bool) -> String {
    let midnight = LocalTime::new(0, 0).expect("midnight exists");
    let tomorrow = Naive(now.0, midnight).next_at(midnight).0;
    let day = if at.0 == now.0 {
        if vietnamese { "hôm nay" } else { "today" }.to_string()
    } else if at.0 == tomorrow {
        if vietnamese { "ngày mai" } else { "tomorrow" }.to_string()
    } else {
        let names = if vietnamese {
            ["CN", "T2", "T3", "T4", "T5", "T6", "T7"]
        } else {
            ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
        };
        format!(
            "{} {:02}/{:02}",
            names[at.0.weekday() as usize],
            at.0.day,
            at.0.month
        )
    };
    format!("{day} {}", at.1)
}

fn next_text(view: &QueueView, now: Naive, vietnamese: bool) -> String {
    let planned = view.plan.as_ref().is_some_and(|plan| plan.enabled);
    match (&view.next, planned) {
        (Some((start, end)), _) => {
            let start = when(*start, now, vietnamese);
            match (end, vietnamese) {
                (Some(end), true) => format!("Lần tới: {start}, dừng lúc {}", end.1),
                (Some(end), false) => format!("Next: {start}, stops at {}", end.1),
                (None, true) => format!("Lần tới: {start}"),
                (None, false) => format!("Next: {start}"),
            }
        }
        (None, true) if vietnamese => "Lịch chạy một lần này đã xong.".into(),
        (None, true) => "This one-time schedule is done.".into(),
        (None, false) if vietnamese => "Chưa hẹn giờ.".into(),
        (None, false) => "No schedule.".into(),
    }
}

fn headline(view: &QueueView, waiting: usize, now: Naive, vietnamese: bool) -> String {
    if view.running {
        return match (view.until, vietnamese) {
            (Some(end), true) => format!("Đang chạy, dừng {}", when(end, now, true)),
            (Some(end), false) => format!("Running until {}", when(end, now, false)),
            (None, true) => "Đang chạy".into(),
            (None, false) => "Running".into(),
        };
    }
    match (waiting, vietnamese) {
        (0, true) => "Đang dừng".into(),
        (0, false) => "Stopped".into(),
        (n, true) => format!("Đang dừng, {n} tệp chờ"),
        (1, false) => "Stopped, 1 file waiting".into(),
        (n, false) => format!("Stopped, {n} files waiting"),
    }
}

/// Files a person still expects something from. Finished ones leave the page
/// at once and the queue at its next run.
fn listed(task: &TaskSnapshot) -> bool {
    !matches!(task.state, TaskState::Completed | TaskState::Canceled)
}

fn file_row(task: &TaskSnapshot, waiting: bool, vietnamese: bool) -> QueueFile {
    let state = if waiting || task.state == TaskState::Queued {
        "waiting"
    } else {
        match task.state {
            TaskState::Failed => "failed",
            TaskState::Paused => "paused",
            _ => "active",
        }
    };
    let status = match (state, vietnamese) {
        ("waiting", true) => "Đang chờ",
        ("waiting", false) => "Waiting",
        ("failed", true) => "Lỗi, sẽ thử lại khi hàng đợi chạy",
        ("failed", false) => "Failed, tries again when the queue runs",
        ("paused", true) => "Bạn đã tạm dừng, hàng đợi sẽ bỏ qua",
        ("paused", false) => "Paused by you, the queue skips it",
        (_, true) => "Đang tải",
        (_, false) => "Downloading",
    };
    let size = match task.total_size {
        Some(total) if task.received > 0 => format!(
            "{} / {}",
            crate::num::human_bytes(task.received as f64),
            crate::num::human_bytes(total as f64)
        ),
        Some(total) => crate::num::human_bytes(total as f64),
        None => String::new(),
    };
    QueueFile {
        id: task.id as i32,
        name: crate::state::display_name(task).into(),
        detail: if size.is_empty() {
            status.into()
        } else {
            format!("{status} \u{b7} {size}").into()
        },
        state: state.into(),
        first: false,
        last: false,
    }
}

/// Members of `view` the page lists, in queue order.
fn listed_members(view: &QueueView, tasks: &HashMap<u64, &TaskSnapshot>) -> Vec<u64> {
    view.members
        .iter()
        .copied()
        .filter(|id| tasks.get(id).is_some_and(|task| listed(task)))
        .collect()
}

/// Write a model only where it changed, so hover and focus survive the poll.
fn update<T: Clone + PartialEq + 'static>(
    current: ModelRc<T>,
    next: Vec<T>,
    replace: impl FnOnce(ModelRc<T>),
) {
    if current.row_count() != next.len() {
        replace(ModelRc::new(VecModel::from(next)));
        return;
    }
    for (row, value) in next.into_iter().enumerate() {
        if current.row_data(row).as_ref() != Some(&value) {
            current.set_row_data(row, value);
        }
    }
}

/// Bring the page up to date. Returns the files that wait for a queue.
pub(crate) fn publish(g: &Rc<Gui>, ui: &AppWindow, snapshots: &[TaskSnapshot]) -> HashSet<u64> {
    let page = ui.global::<QueuePage>();
    let views = g.engine.queue_views();
    let waiting = g.engine.queue_waiting();
    ui.set_queue_waiting(waiting.len() as i32);
    if views.is_empty() {
        page.set_current(0);
        return waiting;
    }
    let vietnamese = is_vietnamese(ui);
    let tasks: HashMap<u64, &TaskSnapshot> = snapshots.iter().map(|s| (s.id, s)).collect();
    update(
        page.get_tabs(),
        views
            .iter()
            .map(|view| QueueTab {
                id: view.id as i32,
                name: queue_name(view, vietnamese).into(),
                count: listed_members(view, &tasks).len() as i32,
                running: view.running,
            })
            .collect(),
        |model| page.set_tabs(model),
    );
    let mut shown = g.queue_page.borrow_mut();
    let view = views
        .iter()
        .find(|view| view.id == shown.chosen)
        .unwrap_or(&views[0]);
    shown.chosen = view.id;
    let now = g.engine.queue_local_now();
    let members = listed_members(view, &tasks);
    let wait_here = members.iter().filter(|id| waiting.contains(id)).count();
    page.set_current(view.id as i32);
    page.set_name(view.name.clone().into());
    page.set_main(view.main);
    page.set_running(view.running);
    page.set_headline(headline(view, wait_here, now, vietnamese).into());
    page.set_next_text(next_text(view, now, vietnamese).into());
    page.set_at_once(view.cap.unwrap_or(0) as i32);

    let last = members.len().saturating_sub(1);
    update(
        page.get_files(),
        members
            .iter()
            .enumerate()
            .map(|(row, id)| QueueFile {
                first: row == 0,
                last: row == last,
                ..file_row(tasks[id], waiting.contains(id), vietnamese)
            })
            .collect(),
        |model| page.set_files(model),
    );

    let stored = Some((view.id, view.plan.clone()));
    if shown.plan != stored {
        show_plan(&page, view.plan.as_ref());
        shown.plan = stored;
    }
    waiting
}

fn show_plan(page: &QueuePage, plan: Option<&QueuePlan>) {
    let all = WeekdaySet::from_days(0..7).expect("a week has seven days");
    page.set_plan_error(SharedString::new());
    page.set_plan_on(plan.is_some_and(|plan| plan.enabled));
    page.set_start_time(plan.map_or("23:00".into(), |plan| plan.start.to_string().into()));
    page.set_stop_on(plan.is_none_or(|plan| plan.stop.is_some()));
    if let Some(stop) = plan.map_or(LocalTime::new(6, 0).ok(), |plan| plan.stop) {
        page.set_stop_time(stop.to_string().into());
    }
    let days = plan.map_or(all, |plan| plan.days);
    page.set_repeat(if days.is_empty() {
        0
    } else if days == all {
        1
    } else {
        2
    });
    // With no day chosen, "Chosen days" opens on the whole week.
    let days = if days.is_empty() { all } else { days };
    page.set_days(ModelRc::new(VecModel::from(
        (0..7)
            .map(|i| days.contains((i + 1) % 7))
            .collect::<Vec<_>>(),
    )));
}

/// The plan in the fields, or why it cannot be one.
fn plan_from(page: &QueuePage) -> Result<QueuePlan, &'static str> {
    const NOT_A_TIME: &str = "Write the time like 23:00";
    let start: LocalTime = page.get_start_time().parse().map_err(|_| NOT_A_TIME)?;
    let stop: Option<LocalTime> = if page.get_stop_on() {
        Some(page.get_stop_time().parse().map_err(|_| NOT_A_TIME)?)
    } else {
        None
    };
    if stop == Some(start) {
        return Err("Start and stop cannot be the same time");
    }
    let days = match page.get_repeat() {
        0 => WeekdaySet::EMPTY,
        1 => WeekdaySet::from_days(0..7).expect("a week has seven days"),
        _ => {
            let picked = page.get_days();
            let days = (0..7u32)
                .filter(|i| picked.row_data(*i as usize) == Some(true))
                .map(|i| (i + 1) % 7);
            let days = WeekdaySet::from_days(days).expect("the page has seven days");
            if days.is_empty() {
                return Err("Choose at least one day");
            }
            days
        }
    };
    Ok(QueuePlan {
        enabled: page.get_plan_on(),
        days,
        start,
        stop,
    })
}

fn save_plan(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    let page = ui.global::<QueuePage>();
    let queue = page.get_current() as u64;
    let plan = match plan_from(&page) {
        Ok(plan) => plan,
        // Off is off, whatever the hidden fields say.
        Err(_) if !page.get_plan_on() => {
            let stored = g.queue_page.borrow().plan.clone();
            match stored.and_then(|(_, plan)| plan) {
                Some(plan) => QueuePlan {
                    enabled: false,
                    ..plan
                },
                None => return,
            }
        }
        Err(why) => {
            page.set_plan_error(tr(&ui, why).into());
            return;
        }
    };
    page.set_plan_error(SharedString::new());
    // Leaving a field without a change must not move a one-time date.
    if g.queue_page.borrow().plan == Some((queue, Some(plan.clone()))) {
        page.set_start_time(plan.start.to_string().into());
        return;
    }
    match g.engine.queue_set_plan(queue, plan.clone()) {
        Ok(()) => {
            // The fields already say this plan. Filling them again would turn
            // "Chosen days" with all seven picked back into "Every day".
            page.set_start_time(plan.start.to_string().into());
            if let Some(stop) = plan.stop {
                page.set_stop_time(stop.to_string().into());
            }
            g.queue_page.borrow_mut().plan = Some((queue, Some(plan)));
            refresh(g);
        }
        Err(error) => page.set_plan_error(error.to_string().into()),
    }
}

/// Put tasks in `queue`, or for 0 in the one the page shows, making Main when
/// there is none yet.
pub(crate) fn add(g: &Rc<Gui>, ids: &[u64], queue: u64) {
    let target = if queue != 0 {
        Ok(queue)
    } else {
        let chosen = g.queue_page.borrow().chosen;
        if g.engine.queue_views().iter().any(|view| view.id == chosen) {
            Ok(chosen)
        } else {
            g.engine.queue_open_new(None)
        }
    };
    let joined = target.and_then(|queue| g.engine.queue_assign(queue, ids));
    let vietnamese = g.ui.upgrade().is_some_and(|ui| is_vietnamese(&ui));
    match joined {
        Ok(count) => toast(
            g,
            match (count, vietnamese) {
                (n, true) => format!("Đã đưa {n} tệp vào hàng đợi"),
                (1, false) => "1 file is in the queue".into(),
                (n, false) => format!("{n} files are in the queue"),
            },
            false,
        ),
        Err(error) => toast(g, error.to_string(), true),
    }
}

/// The clicked file, or the whole selection when it is part of one.
fn clicked_files(g: &Rc<Gui>, id: u64) -> Vec<u64> {
    let selected = &g.selection.borrow().selected;
    if selected.contains(&id) {
        selected.iter().copied().collect()
    } else {
        vec![id]
    }
}

fn shift(g: &Rc<Gui>, id: u64, step: i32) -> usagi::error::Result<()> {
    let queue = g.queue_page.borrow().chosen;
    let Some(view) = g.engine.queue_views().into_iter().find(|v| v.id == queue) else {
        return Ok(());
    };
    let snapshots = g.engine.snapshot();
    let tasks: HashMap<u64, &TaskSnapshot> = snapshots.iter().map(|s| (s.id, s)).collect();
    // Swap with the neighbour the person sees; a finished file between them
    // is not on the page.
    let seen = listed_members(&view, &tasks);
    let Some(from) = seen.iter().position(|member| *member == id) else {
        return Ok(());
    };
    let Some(other) = from
        .checked_add_signed(step as isize)
        .and_then(|to| seen.get(to))
    else {
        return Ok(());
    };
    let order: Vec<u64> = view
        .members
        .iter()
        .map(|member| match *member {
            m if m == id => *other,
            m if m == *other => id,
            m => m,
        })
        .collect();
    g.engine.queue_reorder(queue, &order)
}

fn accept_name(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    let page = ui.global::<QueuePage>();
    let name = page.get_naming_text().trim().to_string();
    if name.is_empty() {
        return;
    }
    let taken = g.engine.queue_views().iter().any(|view| {
        [
            view.name.as_str(),
            &queue_name(view, true),
            &queue_name(view, false),
        ]
        .iter()
        .any(|used| used.to_lowercase() == name.to_lowercase())
            && !(page.get_naming() == 2 && view.id == page.get_current() as u64)
    });
    if taken {
        page.set_naming_error(tr(&ui, "Another queue has this name").into());
        return;
    }
    let result = if page.get_naming() == 2 {
        g.engine.queue_rename(page.get_current() as u64, name)
    } else {
        g.engine.queue_open_new(Some(name)).map(|id| {
            g.queue_page.borrow_mut().chosen = id;
        })
    };
    match result {
        Ok(()) => {
            page.set_naming(0);
            refresh(g);
        }
        Err(error) => page.set_naming_error(error.to_string().into()),
    }
}

pub(crate) fn wire(ui: &AppWindow, gui: &Rc<Gui>) {
    let page = ui.global::<QueuePage>();
    // Run an engine call for the queue on the page, then show the outcome.
    let act = |call: fn(&Rc<Gui>, u64) -> usagi::error::Result<()>| {
        let g = gui.clone();
        move || {
            let queue = g.queue_page.borrow().chosen;
            if let Err(error) = call(&g, queue) {
                toast(&g, error.to_string(), true);
            }
            refresh(&g);
        }
    };
    page.on_set_up(act(|g, _| {
        g.queue_page.borrow_mut().chosen = g.engine.queue_open_new(None)?;
        Ok(())
    }));
    page.on_start_now(act(|g, queue| g.engine.queue_start(queue)));
    page.on_stop_now(act(|g, queue| g.engine.queue_stop(queue)));
    page.on_at_once_edited(act(|g, queue| {
        let Some(ui) = g.ui.upgrade() else {
            return Ok(());
        };
        let count = ui.global::<QueuePage>().get_at_once();
        g.engine
            .queue_set_cap(queue, u32::try_from(count).ok().filter(|n| *n > 0))
    }));
    page.on_delete(act(|g, queue| {
        if let Some(ui) = g.ui.upgrade() {
            ui.global::<QueuePage>().set_delete_armed(false);
        }
        g.engine.queue_delete(queue, false)
    }));
    let g = gui.clone();
    page.on_select(move |id| {
        g.queue_page.borrow_mut().chosen = id as u64;
        if let Some(ui) = g.ui.upgrade() {
            ui.global::<QueuePage>().set_delete_armed(false);
        }
        refresh(&g);
    });
    let g = gui.clone();
    page.on_plan_edited(move || save_plan(&g));
    let g = gui.clone();
    page.on_day_clicked(move |row| {
        let Some(ui) = g.ui.upgrade() else { return };
        let days = ui.global::<QueuePage>().get_days();
        if let Some(on) = days.row_data(row as usize) {
            days.set_row_data(row as usize, !on);
        }
        save_plan(&g);
    });
    let g = gui.clone();
    page.on_name_accepted(move || accept_name(&g));
    let g = gui.clone();
    page.on_move(move |id, step| {
        if let Err(error) = shift(&g, id as u64, step) {
            toast(&g, error.to_string(), true);
        }
        refresh(&g);
    });
    let g = gui.clone();
    page.on_leave(move |id| {
        if let Err(error) = g.engine.queue_unassign(&[id as u64]) {
            toast(&g, error.to_string(), true);
        }
        refresh(&g);
    });
    let g = gui.clone();
    page.on_queue_of(move |id| {
        g.engine
            .queue_list()
            .iter()
            .find(|queue| queue.members.contains(&(id as u64)))
            .map_or(0, |queue| queue.id as i32)
    });
    let g = gui.clone();
    page.on_add(move |id, queue| {
        add(&g, &clicked_files(&g, id as u64), queue as u64);
        refresh(&g);
    });
}
