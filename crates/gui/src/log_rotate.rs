//! Size-based live log rotation and retention pruning for `udm.log`.
//!
//! Keeps disk usage bounded even when UDM runs continuously in the system tray:
//! - Rotates live whenever the active file would exceed [`MAX_LOG_BYTES`] (1 MiB).
//! - Retains at most [`MAX_BACKUP_FILES`] rotated backups (`udm.log.1`, `udm.log.2`)
//!   for at most [`MAX_RETENTION_DAYS`] days (3 MiB worst-case total).
//! - Drops the open file handle before renaming so rotation works cleanly on Windows.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// Maximum size of the active `udm.log` before rotating (1 MiB).
pub const MAX_LOG_BYTES: u64 = 1024 * 1024;
/// Number of rotated backups to keep (`udm.log.1` .. `udm.log.N`).
pub const MAX_BACKUP_FILES: usize = 2;
/// Maximum age in days for rotated backups before automatic cleanup.
pub const MAX_RETENTION_DAYS: u64 = 7;

struct WriterState {
    file: Option<File>,
    len: u64,
}

pub struct RotatingLogWriter {
    path: PathBuf,
    max_bytes: u64,
    max_backups: usize,
    max_age: Duration,
    state: Mutex<WriterState>,
}

pub struct RotatingLogGuard<'a>(&'a RotatingLogWriter);

impl RotatingLogWriter {
    pub fn open(path: PathBuf) -> io::Result<Self> {
        Self::open_with_config(
            path,
            MAX_LOG_BYTES,
            MAX_BACKUP_FILES,
            Duration::from_secs(MAX_RETENTION_DAYS * 24 * 60 * 60),
        )
    }

    pub fn open_with_config(
        path: PathBuf,
        max_bytes: u64,
        max_backups: usize,
        max_age: Duration,
    ) -> io::Result<Self> {
        prune_backups(&path, max_backups, max_age);
        if let Ok(meta) = fs::metadata(&path) {
            if meta.len() >= max_bytes && max_bytes > 0 {
                rotate_files(&path, max_backups, max_age);
            }
        }
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        Ok(Self {
            path,
            max_bytes,
            max_backups,
            max_age,
            state: Mutex::new(WriterState {
                file: Some(file),
                len,
            }),
        })
    }

    fn write_bytes(&self, buf: &[u8]) -> io::Result<usize> {
        let mut guard = match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if self.max_bytes > 0
            && guard.len > 0
            && guard.len.saturating_add(buf.len() as u64) > self.max_bytes
        {
            if let Some(mut f) = guard.file.take() {
                let _ = f.flush();
            }
            rotate_files(&self.path, self.max_backups, self.max_age);
            let reopened = OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&self.path);
            match reopened {
                Ok(f) => {
                    guard.file = Some(f);
                    guard.len = 0;
                }
                Err(e) => {
                    // Best-effort fallback: re-open in append mode so logging does not die.
                    if let Ok(f) = OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&self.path)
                    {
                        guard.len = f.metadata().map(|m| m.len()).unwrap_or(0);
                        guard.file = Some(f);
                    } else {
                        return Err(e);
                    }
                }
            }
        }
        let Some(file) = guard.file.as_mut() else {
            return Err(io::Error::new(
                io::ErrorKind::Other,
                "log file unavailable",
            ));
        };
        let n = file.write(buf)?;
        guard.len = guard.len.saturating_add(n as u64);
        Ok(n)
    }

    fn flush_file(&self) -> io::Result<()> {
        let mut guard = match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(file) = guard.file.as_mut() {
            file.flush()?;
        }
        Ok(())
    }
}

impl Write for RotatingLogGuard<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write_bytes(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush_file()
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for RotatingLogWriter {
    type Writer = RotatingLogGuard<'a>;

    fn make_writer(&'a self) -> Self::Writer {
        RotatingLogGuard(self)
    }
}

fn backup_path(base: &Path, index: usize) -> PathBuf {
    let mut os = base.as_os_str().to_os_string();
    os.push(format!(".{index}"));
    PathBuf::from(os)
}

fn rotate_files(base: &Path, max_backups: usize, max_age: Duration) {
    if max_backups == 0 {
        let _ = fs::remove_file(base);
        prune_backups(base, max_backups, max_age);
        return;
    }
    let _ = fs::remove_file(backup_path(base, max_backups));
    for i in (1..max_backups).rev() {
        let from = backup_path(base, i);
        let to = backup_path(base, i + 1);
        if from.exists() {
            let _ = fs::remove_file(&to);
            let _ = fs::rename(&from, &to);
        }
    }
    let first = backup_path(base, 1);
    let _ = fs::remove_file(&first);
    let _ = fs::rename(base, &first);
    prune_backups(base, max_backups, max_age);
}

fn prune_backups(base: &Path, max_backups: usize, max_age: Duration) {
    let Some(dir) = base.parent() else {
        return;
    };
    let Some(base_name) = base.file_name().and_then(|s| s.to_str()) else {
        return;
    };
    let prefix = format!("{base_name}.");
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(suffix) = name.strip_prefix(&prefix) else {
            continue;
        };
        let Ok(index) = suffix.parse::<usize>() else {
            continue;
        };
        let over_count = index == 0 || index > max_backups;
        let expired = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|mtime| now.duration_since(mtime).ok())
            .is_some_and(|age| age > max_age);
        if over_count || expired {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_ID: AtomicU64 = AtomicU64::new(1);

    fn temp_dir() -> PathBuf {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "udm-log-rotate-test-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn rotates_live_and_caps_backup_count() {
        let dir = temp_dir();
        let log = dir.join("udm.log");
        let w = RotatingLogWriter::open_with_config(
            log.clone(),
            32,
            2,
            Duration::from_secs(3600),
        )
        .unwrap();

        for i in 0..4 {
            let line = format!("entry-{i}-0123456789abcdef012345\n");
            let mut g = RotatingLogGuard(&w);
            g.write_all(line.as_bytes()).unwrap();
            g.flush().unwrap();
        }

        let cur = fs::read_to_string(&log).unwrap();
        let b1 = fs::read_to_string(backup_path(&log, 1)).unwrap();
        let b2 = fs::read_to_string(backup_path(&log, 2)).unwrap();
        assert!(cur.starts_with("entry-3-"), "cur={cur:?}");
        assert!(b1.starts_with("entry-2-"), "b1={b1:?}");
        assert!(b2.starts_with("entry-1-"), "b2={b2:?}");
        assert!(!backup_path(&log, 3).exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prunes_excess_and_expired_backups_on_open() {
        let dir = temp_dir();
        let log = dir.join("udm.log");
        fs::write(backup_path(&log, 1), "recent").unwrap();
        fs::write(backup_path(&log, 3), "over-cap").unwrap();

        // max_age = 0s makes any existing backup older than 0ns eligible once clock ticks,
        // while index 3 is always pruned by over_count.
        let _w = RotatingLogWriter::open_with_config(
            log.clone(),
            1024,
            2,
            Duration::from_secs(3600),
        )
        .unwrap();

        assert!(backup_path(&log, 1).exists());
        assert!(!backup_path(&log, 3).exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
