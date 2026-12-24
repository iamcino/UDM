//! Progress on UDM's taskbar button, for all running downloads together.

use usagi::TaskState;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Progress {
    #[default]
    None,
    /// Something runs, but a size is not known yet.
    Unknown,
    /// Thousandths.
    Part(u64),
}

/// `tasks`: state, bytes received and full size of each download.
pub fn progress(tasks: impl Iterator<Item = (TaskState, u64, Option<u64>)>) -> Progress {
    let (mut received, mut total, mut any) = (0u64, 0u64, false);
    for (state, got, size) in tasks {
        match state {
            TaskState::Probing | TaskState::Downloading | TaskState::Verifying => {
                any = true;
                match size {
                    Some(size) if size > 0 => {
                        received = received.saturating_add(got.min(size));
                        total = total.saturating_add(size);
                    }
                    _ => return Progress::Unknown,
                }
            }
            _ => {}
        }
    }
    if any {
        Progress::Part((u128::from(received) * 1000 / u128::from(total)) as u64)
    } else {
        Progress::None
    }
}

/// The taskbar button of one window.
#[derive(Default)]
pub struct Button {
    #[cfg(all(windows, not(test)))]
    list: Option<windows::Win32::UI::Shell::ITaskbarList3>,
    #[cfg(all(windows, not(test)))]
    failed: bool,
    shown: Progress,
}

impl Button {
    /// Show `next` on the button of `hwnd`. Windows makes a new button each
    /// time the window comes back from the tray, so a running progress is
    /// sent every time; "none" is sent once.
    pub fn show(&mut self, hwnd: isize, next: Progress) {
        if hwnd == 0 || (next == Progress::None && self.shown == Progress::None) {
            return;
        }
        self.shown = next;
        self.send(hwnd, next);
    }

    #[cfg(all(windows, not(test)))]
    fn send(&mut self, hwnd: isize, next: Progress) {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
        use windows::Win32::UI::Shell::{
            ITaskbarList3, TaskbarList, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL,
        };
        if self.failed {
            return;
        }
        if self.list.is_none() {
            // SAFETY: COM is initialised on the UI thread by winit (OLE).
            let made = unsafe {
                CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
                    .and_then(|list| list.HrInit().map(|()| list))
            };
            match made {
                Ok(list) => self.list = Some(list),
                Err(error) => {
                    tracing::warn!(%error, "no taskbar progress");
                    self.failed = true;
                    return;
                }
            }
        }
        let Some(list) = &self.list else { return };
        let hwnd = HWND(hwnd as *mut _);
        // A failed call only means there is no button right now.
        // SAFETY: `hwnd` is UDM's own window; a stale one is an error result.
        unsafe {
            let _ = match next {
                Progress::None => list.SetProgressState(hwnd, TBPF_NOPROGRESS),
                Progress::Unknown => list.SetProgressState(hwnd, TBPF_INDETERMINATE),
                Progress::Part(part) => list
                    .SetProgressState(hwnd, TBPF_NORMAL)
                    .and_then(|()| list.SetProgressValue(hwnd, part, 1000)),
            };
        }
    }

    #[cfg(not(all(windows, not(test))))]
    fn send(&mut self, _hwnd: isize, _next: Progress) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use TaskState::*;

    #[test]
    fn adds_up_what_runs_and_ignores_the_rest() {
        let tasks = [
            (Downloading, 50, Some(100)),
            (Verifying, 300, Some(300)),
            (Paused, 0, Some(9000)),
            (Completed, 9000, Some(9000)),
        ];
        assert_eq!(progress(tasks.into_iter()), Progress::Part(875));
        assert_eq!(progress(tasks[2..].iter().copied()), Progress::None);
    }

    #[test]
    fn one_unknown_size_makes_the_whole_unknown() {
        let tasks = [(Downloading, 50, Some(100)), (Probing, 0, None)];
        assert_eq!(progress(tasks.into_iter()), Progress::Unknown);
    }
}
