#[path = "common/transport_guard.rs"]
mod guard;
use guard::ProgressGuard;
use std::time::Duration;
fn seconds(n: u64) -> Duration {
    Duration::from_secs(n)
}
#[test]
fn advancing_work_survives_old_wall_deadline() {
    let mut guard = ProgressGuard::new(seconds(90), seconds(540));
    // Metadata/admission, v6 completions, delayed v4 headers, final payload.
    for (at, progress) in [
        (60, [0, 0, 0, 2]),
        (85, [196711, 3, 3, 2]),
        (110, [196711, 3, 4, 2]),
        (160, [262281, 4, 4, 2]),
    ] {
        assert_eq!(guard.observe(seconds(at), progress), Ok(()));
    }
    assert_eq!(guard.idle_for(seconds(170)), seconds(10));
}
#[test]
fn repeated_or_rolled_back_samples_do_not_renew() {
    let mut guard = ProgressGuard::new(seconds(90), seconds(540));
    assert_eq!(guard.observe(seconds(20), [10, 1, 1, 1]), Ok(()));
    assert_eq!(guard.observe(seconds(100), [0, 0, 0, 0]), Ok(()));
    assert_eq!(guard.observe(seconds(109), [10, 1, 1, 1]), Ok(()));
    assert_eq!(
        guard.observe(seconds(110), [10, 1, 1, 1]),
        Err("no observable progress")
    );
    let mut pending_forever = ProgressGuard::new(seconds(90), seconds(540));
    assert_eq!(
        pending_forever.observe(seconds(90), [0; 4]),
        Err("no observable progress")
    );
}
#[test]
fn advancing_work_cannot_renew_absolute_cap() {
    let mut guard = ProgressGuard::new(seconds(90), seconds(540));
    for at in (60..540).step_by(60) {
        assert_eq!(guard.observe(seconds(at), [at, 0, 0, 0]), Ok(()));
    }
    assert_eq!(
        guard.observe(seconds(540), [540, 0, 0, 0]),
        Err("absolute cap")
    );
}
