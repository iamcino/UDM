#[test]
fn ci_red_probe_deliberate_failure_round_one() {
    assert_eq!(2 + 2, 5, "deliberate CI-red watcher probe failure round one");
}
