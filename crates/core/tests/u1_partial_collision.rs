//! U1 stage b: destination claims treat foreign `.udm.part` files as occupied.

#[allow(dead_code)]
#[path = "common/b3_origin.rs"]
mod origin;
#[path = "common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use origin::{payload, Gate, PlainOrigin};
use usagi::config::ConflictPolicy;
use usagi::engine::{AddRequest, Engine, EngineBuilder};
use usagi::paths::Paths;
use usagi::{Settings, TaskState};

const SIZE: usize = 96 * 1024;

fn make_engine(tmp: &Path, policy: ConflictPolicy) -> Engine {
    let paths = Paths {
        root: tmp.into(),
        db_file: tmp.join("test.redb"),
        log_file: tmp.join("logs/test.log"),
        temp_dir: tmp.join("tmp"),
        default_download_dir: tmp.join("downloads"),
        portable: true,
        exe_dir: Some(tmp.into()),
    };
    let settings = Settings {
        http3_enabled: false,
        use_system_proxy: false,
        segments_per_task: 1,
        auto_categorize: false,
        conflict_policy: policy,
        default_download_dir: tmp.join("downloads").to_string_lossy().into(),
        ..Settings::default()
    };
    EngineBuilder::new()
        .paths(paths)
        .settings(settings)
        .build()
        .unwrap()
}

fn fixture(policy: ConflictPolicy) -> (tempfile::TempDir, PathBuf, Engine) {
    let dir = tempfile::tempdir().unwrap();
    let downloads = dir.path().join("downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let engine = make_engine(dir.path(), policy);
    (dir, downloads, engine)
}

fn add(engine: &Engine, url: &str, downloads: &Path, name: &str) -> u64 {
    engine
        .add(AddRequest::new(url).dest_dir(downloads).filename(name))
        .unwrap()
}

fn wait_terminal(engine: &Engine, id: u64) -> usagi::TaskSnapshot {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let task = engine.task(id).unwrap();
        if task.state.is_terminal() {
            return task;
        }
        assert!(Instant::now() < deadline, "task {id} stuck: {task:?}");
        thread::sleep(Duration::from_millis(15));
    }
}

fn wait_state(engine: &Engine, id: u64, state: TaskState) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while engine.task(id).unwrap().state != state {
        assert!(Instant::now() < deadline, "task {id} did not reach {state:?}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn wait_until(mut ready: impl FnMut() -> bool, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn wait_removed(engine: &Engine, id: u64) {
    wait_until(|| engine.task(id).is_none(), "task removal");
}

fn stray_collision_completes_as_suffixed(stray_bytes: usize) {
    let (_tmp, downloads, engine) = fixture(ConflictPolicy::UniqueSuffix);
    let origin = PlainOrigin::start(SIZE);
    let stray = downloads.join("file.bin.udm.part");
    let junk = vec![0xA5; stray_bytes];
    std::fs::write(&stray, &junk).unwrap();

    let id = add(&engine, &origin.url, &downloads, "file.bin");
    let task = wait_terminal(&engine, id);
    assert_eq!(task.state, TaskState::Completed, "unexpected error: {:?}", task.error);
    assert_eq!(task.filename, "file (1).bin");
    assert_eq!(std::fs::read(downloads.join("file (1).bin")).unwrap(), payload(SIZE));
    assert_eq!(std::fs::read(&stray).unwrap(), junk, "stray part bytes must be untouched");
    assert!(!downloads.join("file.bin").exists());
    engine.shutdown();
}

#[test]
fn unique_suffix_avoids_zero_byte_stray_part() {
    stray_collision_completes_as_suffixed(0);
}

#[test]
fn unique_suffix_avoids_stray_part_with_partial_bytes() {
    stray_collision_completes_as_suffixed(4096);
}

#[test]
fn unique_suffix_avoids_live_owned_part_without_touching_owner() {
    let (_tmp, downloads, engine) = fixture(ConflictPolicy::UniqueSuffix);
    let gate = Gate::new(4096);
    let origin = PlainOrigin::start_gated(SIZE, gate.clone());
    let a = add(&engine, &origin.url, &downloads, "file.bin");
    let part = downloads.join("file.bin.udm.part");
    wait_until(|| part.exists() && std::fs::metadata(&part).unwrap().len() > 0, "task A partial");

    let b = add(&engine, &origin.url, &downloads, "file.bin");
    let task_b = wait_terminal(&engine, b);
    assert_eq!(task_b.state, TaskState::Completed, "unexpected error: {:?}", task_b.error);
    assert_eq!(task_b.filename, "file (1).bin");
    assert!(downloads.join("file (1).bin").exists());
    assert!(!matches!(engine.task(a).unwrap().state, TaskState::Completed | TaskState::Failed));

    gate.release();
    engine.cancel(a).unwrap();
    engine.shutdown();
}

fn pause_midway(engine: &Engine, id: u64, part: &Path) {
    wait_until(|| part.exists() && std::fs::metadata(part).unwrap().len() > 0, "partial bytes");
    engine.pause(id).unwrap();
    wait_state(engine, id, TaskState::Paused);
}

#[test]
fn same_task_pause_resume_keeps_own_part_and_name() {
    let (_tmp, downloads, engine) = fixture(ConflictPolicy::UniqueSuffix);
    let gate = Gate::new(4096);
    let origin = PlainOrigin::start_gated(SIZE, gate.clone());
    let id = add(&engine, &origin.url, &downloads, "file.bin");
    let part = downloads.join("file.bin.udm.part");
    pause_midway(&engine, id, &part);
    gate.release();
    engine.resume(id).unwrap();
    let task = wait_terminal(&engine, id);
    assert_eq!(task.state, TaskState::Completed, "unexpected error: {:?}", task.error);
    assert_eq!(task.filename, "file.bin");
    assert!(downloads.join("file.bin").exists());
    assert!(!downloads.join("file (1).bin").exists());
    engine.shutdown();
}

#[test]
fn same_task_resume_after_engine_restart_keeps_own_part_and_name() {
    let (tmp, downloads, engine) = fixture(ConflictPolicy::UniqueSuffix);
    let gate = Gate::new(4096);
    let origin = PlainOrigin::start_gated(SIZE, gate.clone());
    let id = add(&engine, &origin.url, &downloads, "file.bin");
    let part = downloads.join("file.bin.udm.part");
    pause_midway(&engine, id, &part);
    gate.release();
    engine.shutdown();
    drop(engine);

    let engine = make_engine(tmp.path(), ConflictPolicy::UniqueSuffix);
    engine.resume(id).unwrap();
    let task = wait_terminal(&engine, id);
    assert_eq!(task.state, TaskState::Completed, "unexpected error: {:?}", task.error);
    assert_eq!(task.filename, "file.bin");
    assert!(downloads.join("file.bin").exists());
    assert!(!downloads.join("file (1).bin").exists());
    engine.shutdown();
}

#[test]
fn fail_policy_names_partial_and_final_conflicts() {
    let (_tmp, downloads, engine) = fixture(ConflictPolicy::Fail);
    let origin = PlainOrigin::start(SIZE);
    let stray = downloads.join("file.bin.udm.part");
    std::fs::write(&stray, b"stray").unwrap();
    let id = add(&engine, &origin.url, &downloads, "file.bin");
    let task = wait_terminal(&engine, id);
    assert_eq!(task.state, TaskState::Failed);
    assert_eq!(
        task.error.as_deref(),
        Some(format!("partial file in use: {}", stray.display())).as_deref()
    );

    let final_path = downloads.join("final.bin");
    std::fs::write(&final_path, b"final").unwrap();
    let id = add(&engine, &origin.url, &downloads, "final.bin");
    let task = wait_terminal(&engine, id);
    assert_eq!(task.state, TaskState::Failed);
    assert_eq!(
        task.error.as_deref(),
        Some(format!("destination already exists: {}", final_path.display())).as_deref()
    );
    engine.shutdown();
}

#[test]
fn overwrite_reuses_stray_part_but_rejects_live_owned_part() {
    let (_tmp, downloads, engine) = fixture(ConflictPolicy::Overwrite);
    let origin = PlainOrigin::start(SIZE);
    let stray = downloads.join("plain.bin.udm.part");
    std::fs::write(&stray, vec![0xCC; 4096]).unwrap();
    let id = add(&engine, &origin.url, &downloads, "plain.bin");
    let task = wait_terminal(&engine, id);
    assert_eq!(task.state, TaskState::Completed, "unexpected error: {:?}", task.error);
    assert_eq!(task.filename, "plain.bin");
    assert_eq!(std::fs::read(downloads.join("plain.bin")).unwrap(), payload(SIZE));

    let gate = Gate::new(4096);
    let gated = PlainOrigin::start_gated(SIZE, gate.clone());
    let a = add(&engine, &gated.url, &downloads, "live.bin");
    let live_part = downloads.join("live.bin.udm.part");
    wait_until(|| live_part.exists() && std::fs::metadata(&live_part).unwrap().len() > 0, "live partial");
    let b = add(&engine, &gated.url, &downloads, "live.bin");
    let task_b = wait_terminal(&engine, b);
    assert_eq!(task_b.state, TaskState::Failed);
    assert!(
        task_b.error.as_deref().is_some_and(|error| error.starts_with("partial file in use: ")),
        "unexpected error: {:?}",
        task_b.error
    );
    gate.release();
    engine.cancel(a).unwrap();
    engine.shutdown();
}

#[test]
fn final_file_collisions_still_suffix_for_empty_and_complete_files() {
    let (_tmp, downloads, engine) = fixture(ConflictPolicy::UniqueSuffix);
    let origin = PlainOrigin::start(SIZE);
    for (name, bytes) in [("empty.bin", Vec::new()), ("full.bin", payload(SIZE))] {
        let final_path = downloads.join(name);
        std::fs::write(&final_path, &bytes).unwrap();
        let id = add(&engine, &origin.url, &downloads, name);
        let task = wait_terminal(&engine, id);
        assert_eq!(task.state, TaskState::Completed, "unexpected error: {:?}", task.error);
        let stem = name.trim_end_matches(".bin");
        assert_eq!(task.filename, format!("{stem} (1).bin"));
        assert_eq!(std::fs::read(&final_path).unwrap(), bytes, "existing final file changed");
    }
    engine.shutdown();
}

#[test]
fn remove_with_files_deletes_only_the_owned_part() {
    let (_tmp, downloads, engine) = fixture(ConflictPolicy::UniqueSuffix);
    let gate = Gate::new(4096);
    let gated = PlainOrigin::start_gated(SIZE, gate.clone());
    let owner = add(&engine, &gated.url, &downloads, "owned.bin");
    let owned_part = downloads.join("owned.bin.udm.part");
    pause_midway(&engine, owner, &owned_part);
    engine.remove(owner, true).unwrap();
    wait_removed(&engine, owner);
    assert!(!owned_part.exists(), "owner part survived remove --files");
    gate.release();

    let origin = PlainOrigin::start(SIZE);
    let foreign_part = downloads.join("foreign.bin.udm.part");
    let foreign_bytes = vec![0x77; 4096];
    std::fs::write(&foreign_part, &foreign_bytes).unwrap();
    let non_owner = add(&engine, &origin.url, &downloads, "foreign.bin");
    let task = wait_terminal(&engine, non_owner);
    assert_eq!(task.state, TaskState::Completed, "unexpected error: {:?}", task.error);
    assert_eq!(task.filename, "foreign (1).bin");
    engine.remove(non_owner, true).unwrap();
    wait_removed(&engine, non_owner);
    assert!(!downloads.join("foreign (1).bin").exists());
    assert_eq!(std::fs::read(&foreign_part).unwrap(), foreign_bytes, "foreign part was deleted or changed");
    engine.shutdown();
}
