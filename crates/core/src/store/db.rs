//! The open database file, opened again after a failed write.
//!
//! After one failed write or flush (a full disk, a drive that was away for a
//! moment) redb refuses every later write until the file is opened again.
//! Without that, UDM could not save anything for the rest of its run, even
//! with the space long free.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use redb::{
    Database, DatabaseError, ReadTransaction, ReadableDatabase, StorageError, TransactionError,
    WriteTransaction,
};

/// Another thread may still be leaving the old handle, which holds the lock
/// of the file.
const REOPEN_TRIES: u32 = 20;
const REOPEN_PAUSE: Duration = Duration::from_millis(10);

#[derive(Debug)]
pub(super) struct Db {
    live: Mutex<Live>,
    path: PathBuf,
    reopened: AtomicBool,
    #[cfg(test)]
    pub(super) disk_full: Arc<AtomicBool>,
}

#[derive(Debug)]
struct Live {
    /// `None` while the file could not be opened again.
    database: Option<Arc<Database>>,
    /// Counts the openings, so that only one thread replaces a broken handle.
    opening: u64,
}

impl Db {
    /// Open the file, or create it when it is missing.
    pub(super) fn create(path: &Path) -> Result<Db, DatabaseError> {
        #[cfg(test)]
        let disk_full = Arc::new(AtomicBool::new(false));
        #[cfg(not(test))]
        let database = Database::create(path)?;
        #[cfg(test)]
        let database = fault::open(path, true, &disk_full)?;
        Ok(Db {
            live: Mutex::new(Live {
                database: Some(Arc::new(database)),
                opening: 0,
            }),
            path: path.to_path_buf(),
            reopened: AtomicBool::new(false),
            #[cfg(test)]
            disk_full,
        })
    }

    pub(super) fn begin_write(&self) -> Result<WriteTransaction, TransactionError> {
        let (database, opening) = self.current()?;
        match database.begin_write() {
            Err(TransactionError::Storage(StorageError::PreviousIo)) => {
                // Not one thread may keep the old handle while another waits
                // to open the file: the handle holds the lock of the file.
                drop(database);
                self.reopen(opening)?.begin_write()
            }
            other => other,
        }
    }

    pub(super) fn begin_read(&self) -> Result<ReadTransaction, TransactionError> {
        self.current()?.0.begin_read()
    }

    /// True once after the file was opened again. Commits that were only in
    /// memory are gone then, so the caller has to save its records anew.
    pub(super) fn take_reopened(&self) -> bool {
        self.reopened.swap(false, Ordering::AcqRel)
    }

    fn lock(&self) -> MutexGuard<'_, Live> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn current(&self) -> Result<(Arc<Database>, u64), TransactionError> {
        let mut live = self.lock();
        let database = match &live.database {
            Some(database) => database.clone(),
            None => self.open_into(&mut live)?,
        };
        Ok((database, live.opening))
    }

    /// `broken`: the opening whose handle refused to write.
    fn reopen(&self, broken: u64) -> Result<Arc<Database>, TransactionError> {
        let mut live = self.lock();
        if live.opening == broken {
            live.database = None;
        }
        match &live.database {
            Some(database) => Ok(database.clone()),
            None => self.open_into(&mut live),
        }
    }

    fn open_into(&self, live: &mut Live) -> Result<Arc<Database>, TransactionError> {
        let mut tries = 0;
        let database = loop {
            match self.open_existing() {
                Ok(database) => break Arc::new(database),
                Err(DatabaseError::DatabaseAlreadyOpen) if tries < REOPEN_TRIES => {
                    tries += 1;
                    std::thread::sleep(REOPEN_PAUSE);
                }
                Err(DatabaseError::Storage(error)) => return Err(error.into()),
                Err(error) => {
                    return Err(StorageError::Io(std::io::Error::other(error.to_string())).into())
                }
            }
        };
        tracing::warn!(path = %self.path.display(), "database opened again after a failed write");
        live.database = Some(database.clone());
        live.opening += 1;
        self.reopened.store(true, Ordering::Release);
        Ok(database)
    }

    /// Never creates: an empty new file would hide the list of downloads.
    fn open_existing(&self) -> Result<Database, DatabaseError> {
        #[cfg(not(test))]
        return Database::open(&self.path);
        #[cfg(test)]
        fault::open(&self.path, false, &self.disk_full)
    }
}

/// A file on a disk that can be full.
#[cfg(test)]
mod fault {
    use super::*;
    use redb::backends::FileBackend;
    use redb::{BackendError, StorageBackend};
    use std::io;
    use std::ops::Bound;

    #[derive(Debug)]
    struct Disk {
        file: FileBackend,
        full: Arc<AtomicBool>,
    }

    impl Disk {
        fn room(&self) -> io::Result<()> {
            if self.full.load(Ordering::Acquire) {
                return Err(io::ErrorKind::StorageFull.into());
            }
            Ok(())
        }
    }

    impl StorageBackend for Disk {
        fn len(&self) -> io::Result<u64> {
            self.file.len()
        }
        fn read(&self, offset: u64, out: &mut [u8]) -> io::Result<()> {
            self.file.read(offset, out)
        }
        fn set_len(&self, len: u64) -> io::Result<()> {
            self.room()?;
            self.file.set_len(len)
        }
        fn sync_data(&self) -> io::Result<()> {
            self.room()?;
            self.file.sync_data()
        }
        fn write(&self, offset: u64, data: &[u8]) -> io::Result<()> {
            self.room()?;
            self.file.write(offset, data)
        }
        fn close(&self) -> io::Result<()> {
            self.file.close()
        }
        fn try_lock_range(&self, from: Bound<u64>, to: Bound<u64>) -> Result<bool, BackendError> {
            self.file.try_lock_range(from, to)
        }
        fn try_lock_shared_range(
            &self,
            from: Bound<u64>,
            to: Bound<u64>,
        ) -> Result<bool, BackendError> {
            self.file.try_lock_shared_range(from, to)
        }
        fn lock_range(&self, from: Bound<u64>, to: Bound<u64>) -> Result<(), BackendError> {
            self.file.lock_range(from, to)
        }
        fn lock_shared_range(&self, from: Bound<u64>, to: Bound<u64>) -> Result<(), BackendError> {
            self.file.lock_shared_range(from, to)
        }
        fn unlock_range(&self, from: Bound<u64>, to: Bound<u64>) -> Result<(), BackendError> {
            self.file.unlock_range(from, to)
        }
        fn query_lock_range(&self, from: Bound<u64>, to: Bound<u64>) -> Result<bool, BackendError> {
            self.file.query_lock_range(from, to)
        }
    }

    pub(super) fn open(
        path: &Path,
        create: bool,
        full: &Arc<AtomicBool>,
    ) -> Result<Database, DatabaseError> {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(create)
            .truncate(false)
            .open(path)?;
        Database::builder().create_with_backend(Disk {
            file: FileBackend::new(file)?,
            full: full.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::store::Store;
    use std::sync::atomic::Ordering;

    #[test]
    fn a_full_disk_stops_saving_only_while_it_is_full() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("udm.redb")).unwrap();
        let first = store.next_task_id().unwrap();

        store.db.disk_full.store(true, Ordering::Release);
        for _ in 0..3 {
            assert!(store.next_task_id().is_err());
        }
        assert!(!store.take_reopened());

        store.db.disk_full.store(false, Ordering::Release);
        assert_eq!(store.next_task_id().unwrap(), first + 1);
        assert!(store.take_reopened());
        assert!(!store.take_reopened());
        drop(store);

        let store = Store::open(dir.path().join("udm.redb")).unwrap();
        assert_eq!(store.next_task_id().unwrap(), first + 2);
    }

    #[test]
    fn many_threads_get_past_a_full_disk_together() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("udm.redb")).unwrap();
        for _ in 0..5 {
            store.db.disk_full.store(true, Ordering::Release);
            assert!(store.next_task_id().is_err());
            store.db.disk_full.store(false, Ordering::Release);
            std::thread::scope(|threads| {
                for _ in 0..8 {
                    threads.spawn(|| store.next_task_id().unwrap());
                }
            });
        }
    }
}
