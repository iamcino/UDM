//! Settings that belong to [`usagi::sites`] and the speed hours: UDM's own
//! proxy, what each site gets by itself, and the limit for part of the day.
//!
//! A typed password goes straight to Windows encryption and is never shown
//! again; an empty password field keeps the stored one.

use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use usagi::config::{Settings, SpeedHours};
use usagi::engine::schedule::LocalTime;
use usagi::request_context::seal_text;
use usagi::sites::{self, OwnProxy, SiteRule};

use crate::speed_limit;
use crate::state::{toast, Gui};
use crate::{AppWindow, NetPage, SiteRow};

fn tr(ui: &AppWindow, key: &'static str) -> SharedString {
    if ui.get_language_index() == 1 {
        crate::i18n::vi(key).into()
    } else {
        key.into()
    }
}

/// The folder a new download from `url` gets when the person picks none.
pub(crate) fn usual_dir(settings: &Settings, url: &str) -> String {
    site_dir(settings, url).unwrap_or_else(|| usagi::util::display_path(&settings.download_dir()))
}

/// The folder the person set for the site of `url`.
pub(crate) fn site_dir(settings: &Settings, url: &str) -> Option<String> {
    sites::rule_for(&settings.site_rules, url)
        .filter(|rule| !rule.folder.is_empty())
        .map(|rule| rule.folder.clone())
}

fn site_detail(rule: &SiteRule, vi: bool) -> String {
    let mut parts = Vec::new();
    if !rule.folder.is_empty() {
        parts.push(rule.folder.clone());
    }
    match (rule.connections, vi) {
        (0, _) => {}
        (n, true) => parts.push(format!("{n} kết nối")),
        (1, false) => parts.push("1 connection".into()),
        (n, false) => parts.push(format!("{n} connections")),
    }
    if !rule.user.is_empty() {
        parts.push(if vi {
            format!("đăng nhập {}", rule.user)
        } else {
            format!("login {}", rule.user)
        });
    }
    parts.join("  ·  ")
}

/// Show the stored values. Called with the rest of the settings.
pub(crate) fn publish(ui: &AppWindow, s: &Settings) {
    let vi = ui.get_language_index() == 1;
    let page = ui.global::<NetPage>();
    let hours = &s.speed_hours;
    page.set_hours_on(hours.on);
    page.set_hours_from(hours.from.as_str().into());
    page.set_hours_to(hours.to.as_str().into());
    let (labels, index) = speed_limit::options(Some(hours.bytes_per_sec).filter(|b| *b > 0), vi);
    page.set_hours_options(ModelRc::new(VecModel::from(
        labels
            .into_iter()
            .map(SharedString::from)
            .collect::<Vec<_>>(),
    )));
    page.set_hours_index(index);
    page.set_hours_error(SharedString::default());

    let own = &s.own_proxy;
    // "My own" was just chosen and its address is still being typed.
    if page.get_proxy_mode() != 2 || own.on {
        publish_proxy(&page, s);
    }

    page.set_sites(ModelRc::new(VecModel::from(
        s.site_rules
            .iter()
            .map(|rule| SiteRow {
                site: rule.site.as_str().into(),
                detail: site_detail(rule, vi).into(),
            })
            .collect::<Vec<_>>(),
    )));
}

fn publish_proxy(page: &NetPage<'_>, s: &Settings) {
    let own = &s.own_proxy;
    page.set_proxy_mode(match (own.on, s.use_system_proxy) {
        (true, _) => 2,
        (false, true) => 0,
        (false, false) => 1,
    });
    page.set_proxy_address(own.address.as_str().into());
    page.set_proxy_user(own.user.as_str().into());
    page.set_proxy_password(SharedString::default());
    page.set_proxy_has_password(!own.password_sealed.is_empty());
    page.set_proxy_error(SharedString::default());
}

/// The one thing on these pages that changes by itself.
pub(crate) fn tick(g: &Gui, ui: &AppWindow) {
    ui.global::<NetPage>()
        .set_hours_now(g.engine.speed_hours_now().is_some());
}

fn store(g: &Rc<Gui>, ui: &AppWindow, change: impl FnOnce(&mut Settings)) {
    let mut settings = g.engine.settings();
    change(&mut settings);
    settings.sanitize();
    match g.engine.save_settings(settings) {
        Ok(()) => publish(ui, &g.engine.settings()),
        Err(error) => toast(g, error.to_string(), true),
    }
}

fn save_hours(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    let page = ui.global::<NetPage>();
    let time = |text: SharedString| text.parse::<LocalTime>();
    let (Ok(from), Ok(to)) = (time(page.get_hours_from()), time(page.get_hours_to())) else {
        page.set_hours_error(tr(&ui, "Write the time like 23:00"));
        return;
    };
    if from == to {
        page.set_hours_error(tr(&ui, "Start and stop cannot be the same time"));
        return;
    }
    let current = g.engine.settings().speed_hours.bytes_per_sec;
    let shown = Some(current).filter(|b| *b > 0);
    let bytes_per_sec = match speed_limit::choice(page.get_hours_index(), shown) {
        speed_limit::Choice::Off => 0,
        speed_limit::Choice::BytesPerSec(b) => b,
        speed_limit::Choice::Keep => current,
    };
    let on = page.get_hours_on();
    store(g, &ui, |s| {
        s.speed_hours = SpeedHours {
            on,
            from: from.to_string(),
            to: to.to_string(),
            bytes_per_sec,
        };
    });
}

/// The stored password to keep: a new one sealed, or the old one while the
/// user name stays.
fn password(typed: &str, user: &str, old: (&str, &str)) -> Result<String, &'static str> {
    if user.is_empty() {
        return Ok(String::new());
    }
    if typed.is_empty() {
        let (old_user, old_sealed) = old;
        return Ok(if old_user == user {
            old_sealed.to_string()
        } else {
            String::new()
        });
    }
    seal_text(typed).ok_or("Windows could not encrypt the password, so it was not saved")
}

fn save_proxy(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    let page = ui.global::<NetPage>();
    let old = g.engine.settings().own_proxy;
    let mode = page.get_proxy_mode();
    if mode != 2 {
        store(g, &ui, |s| {
            s.use_system_proxy = mode == 0;
            s.own_proxy.on = false;
        });
        return;
    }
    // Until the address is complete the proxy in use stays as it was.
    let typed = page.get_proxy_address();
    if typed.trim().is_empty() {
        page.set_proxy_error(SharedString::default());
        return;
    }
    let Ok(address) = sites::parse_proxy(&typed) else {
        page.set_proxy_error(tr(
            &ui,
            "Write the address like http://host:3128 or socks5://host:1080, without the login",
        ));
        return;
    };
    let user = page.get_proxy_user().trim().to_string();
    let kept = password(
        &page.get_proxy_password(),
        &user,
        (&old.user, &old.password_sealed),
    );
    match kept {
        Err(why) => page.set_proxy_error(tr(&ui, why)),
        Ok(password_sealed) => store(g, &ui, |s| {
            s.own_proxy = OwnProxy {
                on: true,
                address,
                user,
                password_sealed,
            };
        }),
    }
}

fn edit_site(g: &Rc<Gui>, index: i32) {
    let Some(ui) = g.ui.upgrade() else { return };
    let page = ui.global::<NetPage>();
    let rule = usize::try_from(index)
        .ok()
        .and_then(|i| g.engine.settings().site_rules.get(i).cloned());
    page.set_dialog_index(if rule.is_some() { index } else { -1 });
    let rule = rule.unwrap_or_default();
    page.set_site(rule.site.into());
    page.set_folder(rule.folder.into());
    page.set_connections(rule.connections.min(16) as i32);
    page.set_user(rule.user.into());
    page.set_password(SharedString::default());
    page.set_has_password(!rule.password_sealed.is_empty());
    page.set_error(SharedString::default());
    page.set_dialog_open(true);
}

/// The rule in the dialog, or why it cannot be one.
fn site_from(
    page: &NetPage<'_>,
    rules: &[SiteRule],
    index: Option<usize>,
) -> Result<SiteRule, &'static str> {
    let site = sites::parse_site(&page.get_site())
        .map_err(|_| "Write the site like example.com or nas.local:5001")?;
    if rules
        .iter()
        .enumerate()
        .any(|(i, rule)| rule.site == site && Some(i) != index)
    {
        return Err("This site is already in the list");
    }
    let folder = page.get_folder().trim().to_string();
    if !folder.is_empty() && !std::path::Path::new(&folder).is_absolute() {
        return Err("Choose a full folder path");
    }
    let user = page.get_user().trim().to_string();
    if user.contains(':') {
        return Err("A user name cannot contain a colon");
    }
    let old = index.and_then(|i| rules.get(i));
    // A password never follows the entry to another address.
    let kept = old.filter(|rule| rule.site == site);
    let password_sealed = password(
        &page.get_password(),
        &user,
        kept.map_or(("", ""), |rule| (&rule.user, &rule.password_sealed)),
    )?;
    let connections = page.get_connections().clamp(0, 16) as u32;
    if folder.is_empty() && connections == 0 && user.is_empty() {
        return Err("Set a folder, the connections or a login");
    }
    Ok(SiteRule {
        site,
        folder,
        connections,
        user,
        password_sealed,
    })
}

fn save_site(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    let page = ui.global::<NetPage>();
    let rules = g.engine.settings().site_rules;
    let index = usize::try_from(page.get_dialog_index()).ok();
    if index.is_none() && rules.len() >= sites::MAX_SITES {
        page.set_error(tr(&ui, "The list is full"));
        return;
    }
    match site_from(&page, &rules, index) {
        Err(why) => page.set_error(tr(&ui, why)),
        Ok(rule) => {
            store(g, &ui, |s| match index {
                Some(i) if i < s.site_rules.len() => s.site_rules[i] = rule,
                _ => s.site_rules.push(rule),
            });
            page.set_password(SharedString::default());
            page.set_dialog_open(false);
        }
    }
}

pub(crate) fn wire(ui: &AppWindow, g: &Rc<Gui>) {
    let page = ui.global::<NetPage>();
    let gui = g.clone();
    page.on_hours_edited(move || save_hours(&gui));
    let gui = g.clone();
    page.on_proxy_edited(move || save_proxy(&gui));
    let gui = g.clone();
    page.on_edit(move |index| edit_site(&gui, index));
    let gui = g.clone();
    page.on_save(move || save_site(&gui));
    let gui = g.clone();
    page.on_browse(move || {
        let Some(ui) = gui.ui.upgrade() else { return };
        let title = tr(&ui, "Choose a download folder");
        if let Some(dir) = rfd::FileDialog::new()
            .set_title(title.as_str())
            .pick_folder()
        {
            ui.global::<NetPage>()
                .set_folder(usagi::util::display_path(&dir).into());
        }
    });
    let gui = g.clone();
    page.on_remove(move || {
        let Some(ui) = gui.ui.upgrade() else { return };
        let page = ui.global::<NetPage>();
        if let Ok(index) = usize::try_from(page.get_dialog_index()) {
            store(&gui, &ui, |s| {
                if index < s.site_rules.len() {
                    s.site_rules.remove(index);
                }
            });
        }
        page.set_dialog_open(false);
    });
}
