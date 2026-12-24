//! "Extract archives": unpack a finished download on a thread of its own,
//! one at a time, and say how it went.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;

use usagi::extract::{self, Refusal, Unpacked};

use crate::sound::Cue;
use crate::state::{tell, Gui};

struct Job {
    archive: PathBuf,
    url: String,
}

struct Done {
    name: String,
    result: Result<Unpacked, Refusal>,
}

struct Worker {
    jobs: Sender<Job>,
    done: Receiver<Done>,
    thread: JoinHandle<()>,
}

/// Starts its thread with the first archive.
#[derive(Default)]
pub(crate) struct Unpacker {
    worker: Option<Worker>,
    waiting: usize,
    stop: Arc<AtomicBool>,
}

impl Unpacker {
    /// Archives still to unpack. The computer stays awake for them, and
    /// "When everything is done" waits for them.
    pub(crate) fn busy(&self) -> bool {
        self.waiting > 0
    }

    fn add(&mut self, job: Job) {
        let stop = &self.stop;
        let worker = self.worker.get_or_insert_with(|| {
            let (jobs, inbox) = channel::<Job>();
            let (outbox, done) = channel();
            let stop = stop.clone();
            let thread = std::thread::spawn(move || {
                for job in inbox {
                    let folder = job.archive.parent().unwrap_or(&job.archive);
                    let (free, _) = crate::state::disk_stats(folder);
                    let result = extract::unpack(&job.archive, &job.url, free, &stop);
                    match &result {
                        Ok(out) => tracing::info!(
                            files = out.files,
                            skipped = out.skipped,
                            "archive unpacked"
                        ),
                        Err(why) => tracing::warn!(?why, "archive stays packed"),
                    }
                    let name = file_name(&job.archive);
                    if outbox.send(Done { name, result }).is_err() {
                        return;
                    }
                }
            });
            Worker { jobs, done, thread }
        });
        if worker.jobs.send(job).is_ok() {
            self.waiting += 1;
        }
    }

    fn take(&mut self) -> Option<Done> {
        let done = self.worker.as_ref()?.done.try_recv().ok()?;
        self.waiting -= 1;
        Some(done)
    }

    /// UDM is closing: a half-unpacked folder is taken away again.
    pub(crate) fn close(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            drop(worker.jobs);
            let _ = worker.thread.join();
        }
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// Take a finished download if it is an archive.
pub(crate) fn offer(g: &Gui, id: u64) -> bool {
    let Some(task) = g.engine.task(id) else {
        return false;
    };
    let archive = PathBuf::from(&task.final_path);
    if !extract::is_archive(&archive) {
        return false;
    }
    g.unpacker.borrow_mut().add(Job {
        archive,
        url: task.url.clone(),
    });
    true
}

/// Tell what became of the archives that are through.
pub(crate) fn poll(g: &Rc<Gui>) {
    loop {
        let Some(done) = g.unpacker.borrow_mut().take() else {
            return;
        };
        let settings = g.engine.settings();
        let vi = crate::look::speaks_vietnamese(&settings);
        let text = message(&done, vi);
        match done.result {
            Ok(out) => {
                tell(g, text, false);
                if settings.open_file_on_complete {
                    crate::state::shell_open(&out.folder, false);
                }
            }
            Err(Refusal::Stopped) => {}
            Err(_) => {
                tell(g, text.clone(), true);
                let heard = crate::sound::notice(Cue::Warning);
                if settings.notify_on_finish {
                    let note = crate::notify::Note {
                        title: if vi {
                            "Chưa giải nén được".into()
                        } else {
                            "Not extracted".into()
                        },
                        body: text,
                        warning: true,
                        quiet: heard,
                        task: None,
                        vi,
                    };
                    let mut tray = g.tray.borrow_mut();
                    crate::toast::deliver(&note, g.toaster.borrow_mut().as_mut(), &mut |n| {
                        tray.as_mut().is_some_and(|t| t.notify(n))
                    });
                }
            }
        }
    }
}

fn message(done: &Done, vi: bool) -> String {
    let name = &done.name;
    let why = match &done.result {
        Ok(out) => {
            let folder = file_name(&out.folder);
            return match (out.skipped, vi) {
                (0, true) => format!("Đã giải nén vào thư mục {folder}"),
                (0, false) => format!("Extracted to the folder {folder}"),
                (n, true) => format!("Đã giải nén vào thư mục {folder}, bỏ qua {n} liên kết"),
                (n, false) => format!("Extracted to the folder {folder}, {n} links left out"),
            };
        }
        Err(why) => why,
    };
    let why = match (why, vi) {
        (Refusal::Password, true) => "cần mật khẩu".into(),
        (Refusal::Password, false) => "it needs a password".into(),
        (Refusal::Parts, true) => "tệp nén chia làm nhiều phần".into(),
        (Refusal::Parts, false) => "it is one of several parts".into(),
        (Refusal::Unsafe, true) => "có tệp muốn ghi ra ngoài thư mục".into(),
        (Refusal::Unsafe, false) => "it tries to write outside its folder".into(),
        (Refusal::TooBig, true) => "không đủ chỗ trống".into(),
        (Refusal::TooBig, false) => "not enough free space".into(),
        (Refusal::Unsupported, true) => "bản Windows này không đọc được loại tệp nén đó".into(),
        (Refusal::Unsupported, false) => "this Windows cannot read that kind of archive".into(),
        (Refusal::Stopped, true) => "UDM đang đóng".into(),
        (Refusal::Stopped, false) => "UDM is closing".into(),
        (Refusal::Failed(reason), _) => reason.clone(),
    };
    format!("{name}: {why}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(unpacker: &mut Unpacker) -> Done {
        for _ in 0..500 {
            if let Some(done) = unpacker.take() {
                return done;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("no answer");
    }

    #[test]
    fn archives_are_unpacked_in_turn_and_reported_in_both_languages() {
        let dir = std::env::temp_dir().join(format!("udm-unpack-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/extract");
        let mut unpacker = Unpacker::default();
        assert!(!unpacker.busy());
        for name in ["two.zip", "locked.zip", "links.tar.gz"] {
            let archive = dir.join(name);
            std::fs::copy(fixtures.join(name), &archive).unwrap();
            unpacker.add(Job {
                archive,
                url: "https://example.com/".into(),
            });
        }
        assert!(unpacker.busy());
        let done = wait(&mut unpacker);
        assert_eq!(message(&done, true), "Đã giải nén vào thư mục two");
        assert!(dir.join("two/readme.txt").is_file());
        let done = wait(&mut unpacker);
        assert_eq!(message(&done, true), "locked.zip: cần mật khẩu");
        assert_eq!(message(&done, false), "locked.zip: it needs a password");
        let done = wait(&mut unpacker);
        assert_eq!(
            message(&done, false),
            "Extracted to the folder links, 2 links left out"
        );
        assert!(!unpacker.busy());
        unpacker.close();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
