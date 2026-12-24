//! The Queues page against a real, idle engine: what a person sees and what
//! each control asks for. `UDM_A1_RENDER_DIR` keeps the frames.

use slint::{ComponentHandle, Model};
use usagi::engine::schedule::WeekdaySet;

use super::a1_render_tests::{fixture, Fixture};
use crate::QueuePage;

fn page(f: &Fixture) -> QueuePage<'_> {
    f.ui.global::<QueuePage>()
}

fn tick(f: &Fixture) {
    crate::state::refresh(&f.g);
}

fn names(f: &Fixture) -> Vec<String> {
    page(f)
        .get_files()
        .iter()
        .map(|file| file.name.to_string())
        .collect()
}

/// A queue with two waiting files and one the person paused.
fn with_queue(f: &Fixture) {
    page(f).invoke_set_up();
    for id in f.ids.clone() {
        page(f).invoke_add(id as f32, 0);
    }
}

#[test]
fn a_first_queue_takes_files_and_the_list_says_so() {
    let f = fixture();
    f.ui.set_view(4);
    tick(&f);
    assert_eq!(page(&f).get_current(), 0, "no queue until it is asked for");
    f.render("queues-empty", (1060, 640));

    // "Add to queue" on a download makes the queue by itself.
    page(&f).invoke_add(f.ids[0] as f32, 0);
    assert_ne!(page(&f).get_current(), 0);
    assert_eq!(names(&f), ["alpha.bin"]);
    assert_eq!(
        page(&f).invoke_queue_of(f.ids[0] as f32),
        page(&f).get_current()
    );
    assert_eq!(page(&f).invoke_queue_of(f.ids[1] as f32), 0);
    assert_eq!(f.ui.get_queue_waiting(), 1);
    assert_eq!(page(&f).get_headline(), "Stopped, 1 file waiting");
    assert_eq!(page(&f).get_next_text(), "No schedule.");
    let label = |name: &str| {
        f.ui.get_tasks()
            .iter()
            .find(|row| row.name == name)
            .unwrap()
            .state_label
    };
    assert_eq!(label("alpha.bin"), "In queue");
    assert_eq!(label("beta.bin"), "Paused");

    // "Resume all" leaves the queue alone.
    f.ui.invoke_menu_command("resume-all".into());
    f.engine.save_settings(f.engine.settings()).unwrap();
    tick(&f);
    assert!(f.engine.queue_waiting().contains(&f.ids[0]));
    assert!(!f.engine.queue_waiting().contains(&f.ids[1]));

    page(&f).invoke_leave(f.ids[0] as i32);
    assert!(names(&f).is_empty());
    assert_eq!(label("alpha.bin"), "Paused");
}

#[test]
fn files_move_by_what_the_page_shows() {
    let f = fixture();
    with_queue(&f);
    assert_eq!(names(&f), ["alpha.bin", "beta.bin", "gamma.bin"]);
    page(&f).invoke_move(f.ids[2] as i32, -1);
    assert_eq!(names(&f), ["alpha.bin", "gamma.bin", "beta.bin"]);
    // Past either end nothing happens.
    page(&f).invoke_move(f.ids[0] as i32, -1);
    page(&f).invoke_move(f.ids[1] as i32, 1);
    assert_eq!(names(&f), ["alpha.bin", "gamma.bin", "beta.bin"]);
    let files = page(&f).get_files();
    assert!(files.row_data(0).unwrap().first && files.row_data(2).unwrap().last);

    page(&f).set_at_once(2);
    page(&f).invoke_at_once_edited();
    assert_eq!(f.engine.queue_views()[0].cap, Some(2));
    page(&f).set_at_once(0);
    page(&f).invoke_at_once_edited();
    assert_eq!(f.engine.queue_views()[0].cap, None);
}

#[test]
fn a_plan_is_saved_only_when_it_makes_sense() {
    let f = fixture();
    with_queue(&f);
    let plan = || f.engine.queue_views()[0].plan.clone();
    assert_eq!(plan(), None);

    page(&f).set_plan_on(true);
    page(&f).invoke_plan_edited();
    let saved = plan().unwrap();
    assert!(saved.enabled);
    assert_eq!(saved.start.to_string(), "23:00");
    assert_eq!(saved.stop.unwrap().to_string(), "06:00");
    assert_eq!(saved.days, WeekdaySet::from_days(0..7).unwrap());
    let next = page(&f).get_next_text().to_string();
    assert!(
        next.starts_with("Next: ") && next.ends_with("stops at 06:00"),
        "{next}"
    );

    // A bad time says so and keeps the old plan; the poll keeps the text.
    page(&f).set_start_time("25:00".into());
    page(&f).invoke_plan_edited();
    tick(&f);
    assert_eq!(page(&f).get_plan_error(), "Write the time like 23:00");
    assert_eq!(page(&f).get_start_time(), "25:00");
    assert_eq!(plan().unwrap(), saved);
    page(&f).set_start_time("6:0".into());
    page(&f).invoke_plan_edited();
    assert_eq!(
        page(&f).get_plan_error(),
        "Start and stop cannot be the same time"
    );
    page(&f).set_start_time("1:30".into());
    page(&f).invoke_plan_edited();
    assert_eq!(page(&f).get_plan_error(), "");
    assert_eq!(page(&f).get_start_time(), "01:30");

    // "Chosen days" opens on the whole week and stays chosen.
    page(&f).set_repeat(2);
    page(&f).invoke_day_clicked(0);
    page(&f).invoke_day_clicked(0);
    tick(&f);
    assert_eq!(page(&f).get_repeat(), 2);

    // Chosen days: Monday off, then all off.
    page(&f).set_repeat(2);
    page(&f).invoke_plan_edited();
    page(&f).invoke_day_clicked(0);
    let days = plan().unwrap().days;
    assert!(!days.contains(1) && days.contains(0) && days.contains(2));
    for day in 1..7 {
        page(&f).invoke_day_clicked(day);
    }
    assert_eq!(page(&f).get_plan_error(), "Choose at least one day");
    assert!(
        plan().unwrap().days.contains(0),
        "the last valid plan stays"
    );

    page(&f).set_repeat(0);
    page(&f).set_stop_on(false);
    page(&f).invoke_plan_edited();
    let once = plan().unwrap();
    assert!(once.days.is_empty() && once.stop.is_none());

    page(&f).set_plan_on(false);
    page(&f).invoke_plan_edited();
    assert!(!plan().unwrap().enabled);
    assert_eq!(page(&f).get_next_text(), "No schedule.");
}

#[test]
fn queues_get_names_and_deleting_one_keeps_its_files() {
    let f = fixture();
    with_queue(&f);
    let main = page(&f).get_current();
    for taken in ["main queue", "MAIN", "Hàng đợi chính"] {
        page(&f).set_naming(1);
        page(&f).set_naming_text(taken.into());
        page(&f).invoke_name_accepted();
        assert_eq!(
            page(&f).get_naming_error(),
            "Another queue has this name",
            "{taken}"
        );
    }
    page(&f).set_naming_text(" Movies ".into());
    page(&f).invoke_name_accepted();
    assert_eq!(page(&f).get_naming(), 0);
    let movies = page(&f).get_current();
    assert_ne!(movies, main);
    assert_eq!(page(&f).get_name(), "Movies");
    assert_eq!(page(&f).get_tabs().row_count(), 2);

    page(&f).invoke_add(f.ids[0] as f32, movies);
    assert_eq!(names(&f), ["alpha.bin"]);
    page(&f).set_naming(2);
    page(&f).set_naming_text("movies".into());
    page(&f).invoke_name_accepted();
    assert_eq!(
        page(&f).get_name(),
        "movies",
        "a queue may change its own case"
    );

    page(&f).invoke_delete();
    assert_eq!(page(&f).get_current(), main);
    assert_eq!(names(&f), ["beta.bin", "gamma.bin"]);
    assert!(f.engine.task(f.ids[0]).is_some());
    assert_eq!(page(&f).invoke_queue_of(f.ids[0] as f32), 0);
}

/// Frames for the eye: both languages, both themes, small and large.
#[test]
fn the_page_renders_in_both_languages_and_themes() {
    if std::env::var_os("UDM_A1_RENDER_DIR").is_none() {
        return;
    }
    let f = fixture();
    with_queue(&f);
    f.engine.queue_unassign(&[f.ids[1]]).unwrap();
    f.engine.queue_open_new(Some("Movies".into())).unwrap();
    page(&f).set_plan_on(true);
    page(&f).set_repeat(2);
    page(&f).invoke_plan_edited();
    f.ui.set_view(4);
    for (language, tag) in [(0, "en"), (1, "vi")] {
        f.ui.set_language_index(language);
        for (theme, name) in [(1, "light"), (0, "dark")] {
            f.ui.set_theme_pref(theme);
            f.ui.set_theme_index(theme);
            f.ui.invoke_apply_native_theme();
            tick(&f);
            f.render(&format!("queues-{name}-{tag}"), (1060, 900));
        }
    }
    f.render("queues-min-vi", (1060, 600));
    page(&f).set_naming(1);
    f.render("queues-name-vi", (1060, 640));
    page(&f).set_naming(0);
    f.ui.set_view(1);
    f.render("queues-add-vi", (1060, 640));
}

/// The page fits the width it gets: at the default size it once grew a
/// sideways scroll bar in the strip below the content.
#[test]
fn the_page_has_no_sideways_scroll_bar() {
    let f = fixture();
    with_queue(&f);
    f.ui.set_view(4);
    tick(&f);
    let (w, h) = (1040usize, 640usize);
    let pixels = f.render("queues-width", (w as u32, h as u32));
    f.ui.window().dispatch_event(slint::platform::WindowEvent::PointerScrolled {
        position: slint::LogicalPosition::new(600.0, 300.0),
        delta_x: -200.0,
        delta_y: 0.0,
    });
    crate::state::test_platform::settle_animations();
    let after = f.render("queues-width-after", (w as u32, h as u32));
    assert!(pixels == after, "the page moves sideways");
}

#[test]
fn the_computer_may_sleep_or_shut_down_after_the_last_file() {
    let f = fixture();
    let done = f.ui.global::<crate::AfterDonePage>();
    with_queue(&f);
    f.ui.set_view(4);
    f.render("queues-after-done-off", (1060, 700));

    done.invoke_choose(2);
    assert_eq!(done.get_choice(), 2);
    tick(&f);
    f.render("queues-after-done-on", (1060, 700));
    // Nothing has downloaded yet, so nothing counts down.
    crate::after_done::tick(&f.g);
    assert_eq!(done.get_seconds(), 0);

    crate::after_done::show_countdown_for_test(&f.g, 42);
    f.render("after-done-countdown", (1060, 700));
    done.invoke_cancel();
    assert_eq!((done.get_choice(), done.get_seconds()), (0, 0));

    for (language, name) in [(0, "settings-general-en"), (1, "settings-general-vi")] {
        f.ui.set_view(2);
        f.ui.set_language_index(language);
        f.render(name, (1060, 1100));
    }
}

#[test]
fn sites_proxy_and_hours_are_saved_from_settings() {
    let f = fixture();
    let net = f.ui.global::<crate::NetPage>();
    let settings = || f.engine.settings();

    net.set_hours_on(true);
    net.set_hours_from("22:00".into());
    net.set_hours_to("nope".into());
    net.invoke_hours_edited();
    assert_eq!(net.get_hours_error(), "Write the time like 23:00");
    assert!(!settings().speed_hours.on);
    net.set_hours_to("6:30".into());
    net.set_hours_index(2);
    net.invoke_hours_edited();
    let hours = settings().speed_hours;
    assert_eq!(
        (hours.on, hours.to.as_str(), hours.bytes_per_sec),
        (true, "06:30", 512 * 1024)
    );

    // "My own" changes nothing until its address makes sense.
    let system = settings().use_system_proxy;
    net.set_proxy_mode(2);
    net.invoke_proxy_edited();
    assert_eq!((settings().own_proxy.on, net.get_proxy_mode()), (false, 2));
    net.set_proxy_address("http://me:pw@p.test:1".into());
    net.invoke_proxy_edited();
    assert_ne!(net.get_proxy_error(), "");
    assert!(!settings().own_proxy.on);
    net.set_proxy_address("socks5://127.0.0.1:9".into());
    net.invoke_proxy_edited();
    assert!(settings().own_proxy.on);
    assert_eq!(settings().use_system_proxy, system);
    f.ui.set_view(2);
    f.ui.set_settings_page(3);
    f.render("settings-connection", (1060, 1000));
    f.ui.set_settings_page(1);
    f.render("settings-downloads", (1060, 1100));
    net.set_proxy_mode(1);
    net.invoke_proxy_edited();
    assert!(!settings().own_proxy.on && !settings().use_system_proxy);

    let folder = std::env::temp_dir().join("udm-films").display().to_string();
    net.invoke_edit(-1);
    assert!(net.get_dialog_open());
    net.set_site("https://Films.test/some/page".into());
    net.invoke_save();
    assert_eq!(net.get_error(), "Set a folder, the connections or a login");
    net.set_folder(folder.as_str().into());
    net.set_connections(4);
    f.ui.set_settings_page(3);
    f.render("site-dialog", (1060, 760));
    net.invoke_save();
    assert!(!net.get_dialog_open());
    let rule = settings().site_rules[0].clone();
    assert_eq!((rule.site.as_str(), rule.connections), ("films.test", 4));
    f.render("settings-sites", (1060, 900));

    // The add dialog names the folder the file will really go to.
    let url = "http://dl.films.test/a.mkv";
    assert_eq!(crate::net_page::usual_dir(&settings(), url), folder);
    assert_ne!(
        crate::net_page::usual_dir(&settings(), "http://other.test/a"),
        folder
    );

    net.invoke_edit(-1);
    net.set_site("films.test".into());
    net.set_connections(2);
    net.invoke_save();
    assert_eq!(net.get_error(), "This site is already in the list");
    net.invoke_edit(0);
    net.invoke_remove();
    assert!(settings().site_rules.is_empty());

    // A password that cannot be encrypted is refused, never stored plainly.
    if usagi::request_context::seal_text("x").is_none() {
        net.invoke_edit(-1);
        net.set_site("nas.local:5001".into());
        net.set_user("me".into());
        net.set_password("pw".into());
        net.invoke_save();
        assert!(net.get_error().contains("could not encrypt"));
        assert!(settings().site_rules.is_empty());
    }
}
