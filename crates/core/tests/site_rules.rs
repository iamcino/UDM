//! Per-site folder and connections at the point a download is added, and the
//! limit that follows the clock.

use std::path::Path;
use std::time::{Duration, Instant};

use usagi::config::SpeedHours;
use usagi::sites::SiteRule;
use usagi::{AddRequest, Engine, EngineBuilder, Paths, Settings};

fn engine(root: &Path, settings: Settings) -> Engine {
    EngineBuilder::new()
        .paths(Paths {
            root: root.into(),
            db_file: root.join("udm.redb"),
            log_file: root.join("logs/udm.log"),
            temp_dir: root.join("tmp"),
            default_download_dir: root.join("downloads"),
            portable: true,
            exe_dir: Some(root.into()),
        })
        .settings(Settings {
            http3_enabled: false,
            use_system_proxy: false,
            default_download_dir: root.join("downloads").to_string_lossy().into_owned(),
            ..settings
        })
        .worker_threads(1)
        .build()
        .unwrap()
}

#[test]
fn a_site_rule_fills_in_what_the_person_left_open() {
    let dir = tempfile::tempdir().unwrap();
    let films = dir.path().join("films");
    let engine = engine(
        dir.path(),
        Settings {
            auto_categorize: true,
            site_rules: vec![SiteRule {
                site: "films.test".into(),
                folder: films.to_string_lossy().into_owned(),
                connections: 2,
                ..SiteRule::default()
            }],
            ..Settings::default()
        },
    );
    let add = |request: AddRequest| {
        let id = engine.add(request.start_paused(true)).unwrap();
        engine.task(id).unwrap()
    };
    let ruled = add(AddRequest::new("http://dl.films.test/a.mkv"));
    assert_eq!(Path::new(&ruled.dest_dir), films);
    // A folder the person chose wins.
    let chosen = dir.path().join("chosen");
    let asked = add(AddRequest::new("http://films.test/b.mkv").dest_dir(&chosen));
    assert_eq!(Path::new(&asked.dest_dir), chosen);
    let other = add(AddRequest::new("http://other.test/c.mkv"));
    assert_eq!(Path::new(&other.dest_dir), dir.path().join("downloads"));

    let planned = |id| {
        engine
            .store()
            .get_task(id)
            .unwrap()
            .unwrap()
            .segments_planned
    };
    assert_eq!(planned(ruled.id), 2);
    assert_eq!(planned(other.id), 8);
    engine.shutdown();
}

#[test]
fn the_limit_of_the_speed_hours_replaces_the_usual_one() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), Settings::default());
    engine.set_speed_limit(Some(5_000_000)).unwrap();
    assert_eq!(engine.speed_hours_now(), None);

    let until = |wanted: Option<Option<u64>>| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while engine.speed_hours_now() != wanted {
            assert!(Instant::now() < deadline, "never became {wanted:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    // The same time twice is no time at all. One minute less than a whole
    // day, away from the current one, is "now".
    let noon = engine.queue_local_now().1.hour != 12;
    let (from, to) = if noon {
        ("12:01", "12:00")
    } else {
        ("00:01", "00:00")
    };
    let mut settings = engine.settings();
    settings.speed_hours = SpeedHours {
        on: true,
        from: "00:00".into(),
        to: "00:00".into(),
        bytes_per_sec: 250_000,
    };
    engine.update_settings(settings.clone()).unwrap();
    until(None);
    settings.speed_hours.from = from.into();
    settings.speed_hours.to = to.into();
    engine.update_settings(settings.clone()).unwrap();
    until(Some(Some(250_000)));
    settings.speed_hours.bytes_per_sec = 0;
    engine.update_settings(settings.clone()).unwrap();
    until(Some(None));
    // The usual limit was never touched.
    assert_eq!(engine.speed_limit(), Some(5_000_000));
    settings.speed_hours.on = false;
    engine.update_settings(settings).unwrap();
    until(None);
    engine.shutdown();
}
