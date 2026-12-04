//! Offline queue commands. They open the store directly and never start a worker.

use std::fs;
use std::path::Path;
use std::process::Command;

use usagi::store::{Store, TaskRecord, TaskState};

fn bin() -> Command {
    let path = std::env::var("CARGO_BIN_EXE_UDM_cli")
        .or_else(|_| std::env::var("CARGO_BIN_EXE_UDM-cli"))
        .unwrap_or_else(|_| {
            let found = std::env::vars()
                .filter(|(key, _)| key.starts_with("CARGO_BIN_EXE_"))
                .map(|(key, value)| format!("{key}={value}"))
                .collect::<Vec<_>>()
                .join(", ");
            panic!("UDM-cli binary path is not set; known bin vars: {found}");
        });
    Command::new(path)
}

fn scratch() -> (tempfile_dir::Guard, std::path::PathBuf) {
    // Windows SystemTime quantizes nanos, so parallel test threads can hit the
    // same pid+nanos pair; the counter guarantees unique scratch paths.
    static SCRATCH_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SCRATCH_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "udm-queue-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        seq
    ));
    std::fs::create_dir_all(&path).unwrap();
    (tempfile_dir::Guard(path.clone()), path)
}

mod tempfile_dir {
    pub struct Guard(pub std::path::PathBuf);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

fn data(dir: &Path) -> Command {
    let mut cmd = bin();
    cmd.arg("--data-dir").arg(dir);
    cmd
}

fn output(cmd: &mut Command) -> std::process::Output {
    cmd.output().expect("UDM-cli")
}

#[test]
fn help_names_watch_and_does_not_claim_the_gui() {
    let help = output(bin().arg("queue").arg("--help"));
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(help.status.success(), "{text}");
    assert!(text.contains("UDM-cli watch"), "{text}");
    assert!(
        text.contains("does not control a running UDM window"),
        "{text}"
    );
    let start = output(bin().arg("queue").arg("start").arg("--help"));
    let start_text = String::from_utf8_lossy(&start.stdout);
    assert!(start_text.contains("UDM-cli watch"), "{start_text}");
    assert!(
        start_text.contains("does not control a running UDM window"),
        "{start_text}"
    );
}

#[test]
fn creating_main_first_lists_managed_on_and_work_still_yields_both() {
    let (_guard, dir) = scratch();
    let created = output(data(&dir).args(["queue", "create", "Main"]));
    let text = String::from_utf8_lossy(&created.stdout);
    let err = String::from_utf8_lossy(&created.stderr);
    assert!(created.status.success(), "{err}{text}");
    assert!(text.contains("created queue"), "{text}");
    assert!(text.contains("Main"), "{text}");
    assert!(!err.contains("already exists"), "{err}");

    let listed = output(data(&dir).args(["queue", "list"]));
    let list_text = String::from_utf8_lossy(&listed.stdout);
    assert!(
        listed.status.success(),
        "{}",
        String::from_utf8_lossy(&listed.stderr)
    );
    assert!(!list_text.contains("managed queues are off"), "{list_text}");
    assert_eq!(queue_names(&list_text), vec!["Main".to_string()]);

    let (_guard, dir) = scratch();
    let created = output(data(&dir).args(["queue", "create", "Work"]));
    let text = String::from_utf8_lossy(&created.stdout);
    let err = String::from_utf8_lossy(&created.stderr);
    assert!(created.status.success(), "{err}{text}");
    let listed = output(data(&dir).args(["queue", "list"]));
    let list_text = String::from_utf8_lossy(&listed.stdout);
    assert!(
        listed.status.success(),
        "{}",
        String::from_utf8_lossy(&listed.stderr)
    );
    assert_eq!(
        queue_names(&list_text),
        vec!["Main".to_string(), "Work".to_string()]
    );
}

const ENABLE_LINE: &str = "the first queue also enables managed queues and creates Main; existing tasks are left as they are";
const WATCH_LINE: &str = "this does not transfer files and does not control a running UDM window; `UDM-cli watch` performs the transfers";

fn stdout_lines(output: &std::process::Output) -> Vec<String> {
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn the_enable_line_prints_only_on_the_create_that_turns_managed_queues_on() {
    let (_guard, dir) = scratch();
    let first = output(data(&dir).args(["queue", "create", "Work"]));
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert_eq!(
        stdout_lines(&first),
        vec![
            "created queue 2 Work".to_string(),
            ENABLE_LINE.to_string(),
            WATCH_LINE.to_string(),
        ]
    );

    let later = output(data(&dir).args(["queue", "create", "Night"]));
    assert!(
        later.status.success(),
        "{}",
        String::from_utf8_lossy(&later.stderr)
    );
    assert_eq!(
        stdout_lines(&later),
        vec!["created queue 3 Night".to_string(), WATCH_LINE.to_string(),]
    );

    let (_guard, dir) = scratch();
    let main = output(data(&dir).args(["queue", "create", "Main"]));
    assert!(
        main.status.success(),
        "{}",
        String::from_utf8_lossy(&main.stderr)
    );
    assert_eq!(
        stdout_lines(&main),
        vec![
            "created queue 1 Main".to_string(),
            ENABLE_LINE.to_string(),
            WATCH_LINE.to_string(),
        ]
    );
    let after_main = output(data(&dir).args(["queue", "create", "Work"]));
    assert!(
        after_main.status.success(),
        "{}",
        String::from_utf8_lossy(&after_main.stderr)
    );
    assert_eq!(
        stdout_lines(&after_main),
        vec!["created queue 2 Work".to_string(), WATCH_LINE.to_string(),]
    );
}

fn queue_names(list_text: &str) -> Vec<String> {
    list_text
        .lines()
        .filter(|line| !line.starts_with("queue commands"))
        .filter(|line| !line.contains("managed queues are off"))
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let _id = parts.next()?;
            parts.next().map(str::to_string)
        })
        .collect()
}

#[test]
fn a_zero_cap_is_rejected_before_the_database_is_created() {
    let (_guard, dir) = scratch();
    let out = output(data(&dir).args(["queue", "create", "Night", "--cap", "0"]));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{err}");
    assert!(err.contains("cap of 0"), "{err}");
    assert!(
        !dir.join("udm.redb").exists(),
        "a rejected cap must not create the database"
    );
}

#[test]
fn offline_commands_survive_reopen_and_leave_ordinary_tasks_unenrolled() {
    let (_guard, dir) = scratch();
    let db = dir.join("udm.redb");
    let ordinary = {
        let store = Store::open(&db).unwrap();
        let mut record = TaskRecord::new(
            store.next_task_id().unwrap(),
            "http://example.test/plain",
            dir.as_path(),
            Some("plain.bin".into()),
        );
        record.state = TaskState::Paused;
        store.put_task(&record).unwrap();
        record.id
    };

    let created = output(data(dir.as_path()).args(["queue", "create", "Night", "--cap", "2"]));
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let added = output(data(dir.as_path()).args([
        "queue",
        "add",
        "Night",
        "http://127.0.0.1/1",
        "-o",
        "one.bin",
        "-d",
        &dir.display().to_string(),
    ]));
    assert!(
        added.status.success(),
        "{}",
        String::from_utf8_lossy(&added.stderr)
    );

    let store = Store::open(&db).unwrap();
    let snap = store.load_managed().unwrap();
    let night = snap.queues.values().find(|q| q.name == "Night").unwrap();
    assert_eq!(snap.members.len(), 1);
    assert!(!snap.members.contains_key(&ordinary));
    let member = snap.members.values().next().unwrap().clone();
    let added_id = *snap.members.keys().next().unwrap();
    assert_eq!(member.queue, Some(night.id));
    assert_eq!(
        store.get_task(ordinary).unwrap().unwrap().state,
        TaskState::Paused
    );
    assert_eq!(
        store.get_task(added_id).unwrap().unwrap().state,
        TaskState::Paused
    );
    drop(store);

    let started = output(data(dir.as_path()).args(["queue", "start", "Night"]));
    let start_text = String::from_utf8_lossy(&started.stdout);
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    assert!(start_text.contains("UDM-cli watch"), "{start_text}");
    let store = Store::open(&db).unwrap();
    assert_eq!(
        store.get_task(added_id).unwrap().unwrap().state,
        TaskState::Paused,
        "start must not requeue a user-paused add"
    );
    drop(store);

    let second = output(data(dir.as_path()).args([
        "queue",
        "add",
        "2",
        "http://127.0.0.1/2",
        "-o",
        "two.bin",
        "-d",
        &dir.display().to_string(),
    ]));
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    let bad = output(data(dir.as_path()).args(["queue", "reorder", "Night", "1"]));
    assert!(!bad.status.success(), "a partial reorder was accepted");
    let unknown = output(data(dir.as_path()).args(["queue", "start", "Missing"]));
    assert!(!unknown.status.success());
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("unknown queue"));

    let store = Store::open(&db).unwrap();
    let snap = store.load_managed().unwrap();
    let night = snap.queues.values().find(|q| q.name == "Night").unwrap();
    let mut members: Vec<_> = snap
        .members
        .iter()
        .filter(|(_, member)| member.queue == Some(night.id))
        .map(|(id, member)| (*id, member.ordinal.unwrap()))
        .collect();
    members.sort_by_key(|(_, ordinal)| *ordinal);
    let ids: Vec<u64> = members.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids.len(), 2, "rejected commands must not drop members");
    drop(store);

    let flipped = format!("{},{}", ids[1], ids[0]);
    let ok = output(
        data(&dir)
            .arg("queue")
            .arg("reorder")
            .arg("Night")
            .arg(ids[1].to_string())
            .arg(ids[0].to_string()),
    );
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let _ = flipped;
    let store = Store::open(&db).unwrap();
    let snap = store.load_managed().unwrap();
    let mut after: Vec<_> = snap
        .members
        .iter()
        .map(|(id, member)| (*id, member.ordinal.unwrap()))
        .collect();
    after.sort_by_key(|(_, ordinal)| *ordinal);
    assert_eq!(after[0].0, ids[1]);
    assert_eq!(
        store.get_task(ordinary).unwrap().unwrap().state,
        TaskState::Paused
    );
}

#[test]
fn a_locked_database_is_refused_before_a_worker_and_succeeds_after_release() {
    let (_guard, dir) = scratch();
    let db = dir.join("udm.redb");
    let held = Store::open(&db).unwrap();
    let denied = output(data(dir.as_path()).args(["queue", "create", "Night"]));
    let err = String::from_utf8_lossy(&denied.stderr);
    assert!(!denied.status.success(), "{err}");
    assert!(err.to_ascii_lowercase().contains("locked"), "{err}");
    drop(held);
    let allowed = output(data(dir.as_path()).args(["queue", "create", "Night"]));
    assert!(
        allowed.status.success(),
        "{}",
        String::from_utf8_lossy(&allowed.stderr)
    );
    let store = Store::open(&db).unwrap();
    assert!(store
        .load_managed()
        .unwrap()
        .queues
        .values()
        .any(|q| q.name == "Night"));
    // The refused attempt must not have left a worker or a second database.
    let extras: Vec<_> = fs::read_dir(dir.as_path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains("worker") || name.ends_with(".exe"))
        .collect();
    assert!(extras.is_empty(), "{extras:?}");
}
