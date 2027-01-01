//! The Classic theme's own page: files that look like files, and the panel at
//! the right that follows the chosen one (ui/views/classic.slint).

use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{Global as _, Model as _, SharedString};
use usagi::engine::TaskSnapshot;
use usagi::store::records::TaskState;

use crate::state::Gui;
use crate::ClassicPage;

/// Its place in `usagi::config::THEME_NAMES`.
pub const FAMILY: i32 = 7;
/// Points of the speed graph, one a second.
const POINTS: usize = 40;
/// Neighbours are taken together beyond this many connections.
const PARTS_MOST: usize = 12;
/// The box that the graph is drawn in; the page stretches it.
const GRAPH: (f32, f32) = (226.0, 74.0);

/// The speeds of the files that run, of the last seconds.
#[derive(Default)]
pub struct Speeds {
    at: Option<Instant>,
    files: HashMap<u64, VecDeque<f32>>,
}

impl Speeds {
    fn sample(&mut self, now: Instant, tasks: &[TaskSnapshot]) {
        if self
            .at
            .is_some_and(|at| now.duration_since(at) < Duration::from_secs(1))
        {
            return;
        }
        self.at = Some(now);
        self.files
            .retain(|id, _| tasks.iter().any(|t| t.id == *id && live(t.state)));
        for task in tasks.iter().filter(|t| live(t.state)) {
            let speeds = self.files.entry(task.id).or_default();
            speeds.push_back(if task.state == TaskState::Downloading {
                task.speed_bps.max(0.0) as f32
            } else {
                0.0
            });
            while speeds.len() > POINTS {
                speeds.pop_front();
            }
        }
    }
}

/// On its way, or stopped on the way.
fn live(state: TaskState) -> bool {
    !matches!(
        state,
        TaskState::Completed | TaskState::Failed | TaskState::Canceled
    )
}

/// The line of the graph as path commands. A speed that has just begun fills
/// the box from the right.
pub fn line(speeds: &VecDeque<f32>) -> String {
    use std::fmt::Write as _;
    let (width, height) = GRAPH;
    let top = speeds.iter().copied().fold(1.0, f32::max) * 1.55;
    let first = POINTS - speeds.len();
    let at = |i: usize, v: f32| {
        (
            (first + i) as f32 / (POINTS - 1) as f32 * width,
            height - 2.0 - v / top * (height - 8.0),
        )
    };
    let mut out = String::new();
    let mut before: Option<(f32, f32)> = None;
    for (i, v) in speeds.iter().enumerate() {
        let (x, y) = at(i, *v);
        let _ = match before {
            None => write!(out, "M{x:.1} {y:.1}"),
            Some((px, py)) => {
                let half = (px + x) / 2.0;
                write!(out, "C{half:.1} {py:.1} {half:.1} {y:.1} {x:.1} {y:.1}")
            }
        };
        before = Some((x, y));
    }
    out
}

/// The same line closed along the ground, for the wash under it.
pub fn area(line: &str, points: usize) -> String {
    let (width, height) = GRAPH;
    let left = (POINTS - points) as f32 / (POINTS - 1) as f32 * width;
    format!("{line}L{width} {height}L{left:.1} {height}Z")
}

/// How far each connection is, 0 to 1.
fn shares(parts: &[(u64, u64)]) -> Vec<f32> {
    if parts.is_empty() {
        return Vec::new();
    }
    parts
        .chunks(parts.len().div_ceil(PARTS_MOST))
        .map(|some| {
            let size: u64 = some.iter().map(|p| p.0).sum();
            let done: u64 = some.iter().map(|p| p.1).sum();
            // Steps of a two-hundredth: finer ones cannot be seen.
            (done as f32 / size.max(1) as f32 * 200.0).floor() / 200.0
        })
        .collect()
}

/// Fills the panel. `chosen` are the selected files in the list's own order.
pub fn publish(g: &Rc<Gui>, ui: &crate::AppWindow, tasks: &[TaskSnapshot], chosen: Option<u64>) {
    let mut speeds = g.speeds.borrow_mut();
    speeds.sample(Instant::now(), tasks);
    if ui.get_theme_family() != FAMILY {
        return;
    }
    let vi = ui.get_language_index() == 1;
    let page = ClassicPage::get(ui);
    let running: Vec<f64> = tasks
        .iter()
        .filter(|t| t.state == TaskState::Downloading)
        .map(|t| t.speed_bps.max(0.0))
        .collect();
    page.set_summary(summary(running.len(), running.iter().sum(), vi).into());
    let most = g.engine.settings().max_concurrent_tasks;
    page.set_at_once(
        match (vi, most) {
            (true, n) => format!("Tối đa {n} tệp cùng lúc"),
            (false, 1) => "1 file at a time".into(),
            (false, n) => format!("Up to {n} files at a time"),
        }
        .into(),
    );
    let Some(task) = chosen.and_then(|id| tasks.iter().find(|t| t.id == id)) else {
        page.set_shown(false);
        return;
    };
    page.set_file(crate::state::row_from(task, vi, true));
    let goes = live(task.state);
    page.set_live(goes);
    let empty = VecDeque::new();
    let history = speeds.files.get(&task.id).unwrap_or(&empty);
    let drawn = if goes && history.len() > 1 {
        line(history)
    } else {
        String::new()
    };
    page.set_area(if drawn.is_empty() {
        SharedString::new()
    } else {
        area(&drawn, history.len()).into()
    });
    page.set_line(drawn.into());
    let parts = if goes {
        shares(&g.engine.parts(task.id))
    } else {
        Vec::new()
    };
    let shown = page.get_parts();
    if shown.row_count() != parts.len() || shown.iter().zip(&parts).any(|(a, b)| a != *b) {
        page.set_parts(slint::ModelRc::new(slint::VecModel::from(parts)));
    }
    page.set_requests(task.active_requests as i32);
    page.set_folder(usagi::util::display_path(std::path::Path::new(&task.dest_dir)).into());
    let at = match task.state {
        TaskState::Completed => task.finished_at,
        _ => task.started_at,
    }
    .unwrap_or(task.created_at);
    page.set_at(crate::state::moment_text(at).into());
    page.set_shown(true);
}

/// "3 files downloading, 28 MB/s" under the title of the list.
pub(crate) fn summary(files: usize, speed: f64, vi: bool) -> String {
    let speed = crate::num::human_speed(speed);
    match (files, vi) {
        (0, true) => "Không có tệp nào đang tải".into(),
        (0, false) => "Nothing is downloading".into(),
        (n, true) => format!("{n} tệp đang tải, {speed}"),
        (1, false) => format!("1 file downloading, {speed}"),
        (n, false) => format!("{n} files downloading, {speed}"),
    }
}

/// The drawing of a kind of file, by the code in `TaskRow::glyph`.
fn drawing(code: &str) -> &'static str {
    match code {
        "PDF" => include_str!("../assets/files/pdf.svg"),
        "DOC" => include_str!("../assets/files/text.svg"),
        "XLS" => include_str!("../assets/files/sheet.svg"),
        "PPT" => include_str!("../assets/files/slides.svg"),
        "ZIP" => include_str!("../assets/files/archive.svg"),
        "AUD" => include_str!("../assets/files/music.svg"),
        "ISO" => include_str!("../assets/files/disc.svg"),
        "EXE" | "PKG" => include_str!("../assets/files/program.svg"),
        "VID" => include_str!("../assets/files/video.svg"),
        "IMG" => include_str!("../assets/files/picture.svg"),
        _ => include_str!("../assets/files/file.svg"),
    }
}

thread_local! {
    /// One picture for each kind and size. There are eleven kinds and the
    /// page asks for two sizes.
    static DRAWN: std::cell::RefCell<HashMap<(&'static str, u32), slint::Image>> =
        std::cell::RefCell::default();
}

pub fn picture(code: &str, width: u32) -> slint::Image {
    let drawing = drawing(code);
    DRAWN.with_borrow_mut(|drawn| {
        drawn
            .entry((drawing, width))
            .or_insert_with(|| {
                let width = width.clamp(1, 512);
                crate::logo::svg(drawing, width, (width as f32 * 60.0 / 56.0).round() as u32)
                    .map(crate::land::image)
                    .unwrap_or_default()
            })
            .clone()
    })
}

pub fn wire(ui: &crate::AppWindow) {
    ClassicPage::get(ui).on_picture(|code, width| picture(&code, width.max(1) as u32));
}

/// The theme as a small picture to choose it by: the three panes, a chosen
/// row and the bars.
pub fn sample(width: u32, height: u32, scale: f32, dark: bool, accent: [u8; 3]) -> slint::Image {
    let (w, h) = (width as f32 / scale, height as f32 / scale);
    let pick = |light: &'static str, night: &'static str| if dark { night } else { light };
    let [r, g, b] = accent;
    let accent = format!("#{r:02x}{g:02x}{b:02x}");
    // As in the kit: dark marks on a light accent, and a deeper shade of it
    // for the bars on white.
    let light = [(r, 0.299), (g, 0.587), (b, 0.114)];
    let light = light.iter().map(|(c, k)| f32::from(*c) * k).sum::<f32>() > 165.0;
    let (on, on_track) = if light {
        ("#15292a", "#15292a55")
    } else {
        ("#ffffff", "#ffffff66")
    };
    let bar = if light && !dark {
        let deep = |c: u8| (f32::from(c) * 0.64) as u8;
        format!("#{:02x}{:02x}{:02x}", deep(r), deep(g), deep(b))
    } else {
        accent.clone()
    };
    let (side, panel) = (w * 0.24, w * 0.76);
    let mut out = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}"><path d="M0 0h{w}v{h}H0Z" fill="{}"/><path d="M0 0h{side}v{h}H0ZM{panel} 0h{w}v{h}H{panel}Z" fill="{}"/><path d="M{side} 0v{h}M{panel} 0v{h}" stroke="{}"/>"##,
        pick("#ffffff", "#1f1f21"),
        pick("#f0f0f3", "#2a2a2e"),
        pick("#dcdce1", "#3f3f45"),
    );
    for (i, tone) in ["#4b74c9", "#1a7fe0", "#2f9a55", "#c9771a"]
        .iter()
        .enumerate()
    {
        let y = 9.0 + i as f32 * 11.0;
        out += &format!(
            r##"<rect x="7" y="{y}" width="7" height="7" rx="2" fill="{tone}"/><path d="M18 {m}h{l}" stroke="{ink}" stroke-width="2" stroke-linecap="round"/>"##,
            m = y + 3.5,
            l = side - 26.0,
            ink = pick("#b4b4bd", "#6c6c75"),
        );
    }
    let mid = panel - side;
    out += &format!(
        r##"<rect x="{x}" y="8" width="{rw}" height="13" rx="3.5" fill="{accent}"/>"##,
        x = side + 5.0,
        rw = mid - 10.0,
    );
    for (i, share) in [0.62_f32, 0.35, 0.8].iter().enumerate() {
        let y = 14.5 + i as f32 * 15.0;
        let chosen = i == 0;
        let track = if chosen {
            on_track
        } else {
            pick("#e2e2e7", "#3c3c42")
        };
        let fill = if chosen { on } else { bar.as_str() };
        let x = side + 11.0;
        let long = mid - 22.0;
        out += &format!(
            r##"<path d="M{x} {y}h{long}" stroke="{track}" stroke-width="3" stroke-linecap="round"/><path d="M{x} {y}h{part}" stroke="{fill}" stroke-width="3" stroke-linecap="round"/>"##,
            part = long * share,
        );
    }
    out += &format!(
        r##"<svg x="{x}" y="{y}" width="20" height="21.4" {file}</svg></svg>"##,
        x = panel + (w - panel) / 2.0 - 10.0,
        y = h / 2.0 - 11.0,
        file = drawing("PDF")
            .trim_end()
            .trim_start_matches(r#"<svg xmlns="http://www.w3.org/2000/svg" "#)
            .trim_end_matches("</svg>"),
    );
    crate::logo::svg(&out, width, height)
        .map(crate::land::image)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_graph_starts_at_the_right_and_stays_in_its_box() {
        let few: VecDeque<f32> = [4.0, 8.0].into();
        let text = line(&few);
        assert!(text.starts_with("M220.2 "), "{text}");
        assert!(text.ends_with(" 226.0 29.4"), "{text}");
        assert!(area(&text, 2).ends_with("L226 74L220.2 74Z"));
        // Nothing to divide by: along the ground.
        let still: VecDeque<f32> = [0.0; POINTS].into();
        assert!(line(&still).starts_with("M0.0 72.0"));
    }

    #[test]
    fn many_connections_become_a_dozen() {
        assert!(shares(&[]).is_empty());
        assert_eq!(shares(&[(100, 50), (100, 100), (0, 0)]), [0.5, 1.0, 0.0]);
        let many: Vec<(u64, u64)> = (0..64).map(|i| (10, i % 11)).collect();
        assert!(shares(&many).len() <= PARTS_MOST);
    }
}
