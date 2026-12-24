//! Download-finished notifications as WinRT toasts that stay in the
//! Windows Notification Center (Action Center).
//!
//! The tray balloon ([`crate::tray::Tray::notify`]) shows on screen but
//! Windows does not keep it once it leaves the screen. A toast sent under
//! an AppUserModelID (AUMID) is kept, but for an unpackaged desktop app
//! only when the AUMID registration names an activator CLSID.
//!
//! That activator ([`ACTIVATOR_CLSID`]) is a COM class served by UDM.exe:
//! while UDM runs, [`listen`] answers it; when it does not, Windows starts
//! UDM hidden from the `LocalServer32` key and calls it then. The arguments
//! name a download by its number ([`Click`]), so a click can only open what
//! is in UDM's own list.
//!
//! The registration is per user under HKCU and is written by UDM itself,
//! before its first toast: no admin rights, the same for per-machine,
//! per-user, portable and development runs, and rewriting it is harmless.
//! The process AUMID is left alone, so taskbar pins group as before.
//!
//! When the toast cannot be shown the notification falls back to the tray
//! balloon with a named, logged reason ([`Fallback`]); it is never dropped.

use crate::notify::Note;

/// The AUMID UDM's toasts are sent under.
pub const AUMID: &str = "Cino.UDM";
/// The app name Windows shows on the toast and in Action Center.
pub const DISPLAY_NAME: &str = "UDM";
/// The COM class Windows calls when a toast is clicked.
pub const ACTIVATOR_CLSID: &str = "{E06DA550-1BFC-4C32-AFE1-43388E899B72}";
/// HKCU parent of COM class registrations.
pub const REG_CLSID: &str = r"Software\Classes\CLSID";
/// HKCU parent of the per-AUMID registration keys.
pub const REG_PARENT: &str = r"Software\Classes\AppUserModelId";
/// The toast icon, written into the data directory for `IconUri`.
pub const ICON_FILE: &str = "notify-icon.png";
const ICON_PNG: &[u8] = include_bytes!("../assets/icon-256.png");
const CHRISTMAS_PNG: &[u8] = include_bytes!("../assets/icon-christmas-256.png");

/// The toast XML for one notification: the ToastGeneric template with the
/// title and body lines. No `scenario` (default toasts go to Action
/// Center) and no expiration.
pub fn toast_xml(note: &Note) -> String {
    let mut lines = format!("<text>{}</text>", escape(&note.title));
    for line in note.body.lines() {
        lines.push_str(&format!("<text>{}</text>", escape(line)));
    }
    let (launch, actions) = match note.task {
        Some(id) => (
            Click::File(id).args(),
            format!(
                "<actions>{}{}</actions>",
                button(
                    if note.vi { "Mở tệp" } else { "Open file" },
                    Click::File(id)
                ),
                button(
                    if note.vi {
                        "Mở thư mục"
                    } else {
                        "Open folder"
                    },
                    Click::Folder(id)
                )
            ),
        ),
        None => (Click::Show.args(), String::new()),
    };
    let audio = if note.quiet {
        r#"<audio silent="true"/>"#
    } else {
        ""
    };
    format!(
        "<toast launch=\"{launch}\"><visual><binding template=\"ToastGeneric\">{lines}\
         </binding></visual>{audio}{actions}</toast>"
    )
}

fn button(label: &str, click: Click) -> String {
    format!(
        "<action content=\"{}\" arguments=\"{}\"/>",
        escape(label),
        click.args()
    )
}

/// What a click on a toast asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Show,
    File(u64),
    Folder(u64),
}

impl Click {
    fn args(self) -> String {
        match self {
            Click::Show => "show".into(),
            Click::File(id) => format!("file={id}"),
            Click::Folder(id) => format!("folder={id}"),
        }
    }

    /// Anything that is not understood just shows the window.
    fn parse(args: &str) -> Self {
        let id = |text: &str| text.parse::<u64>().ok();
        match args.split_once('=') {
            Some(("file", n)) => id(n).map_or(Click::Show, Click::File),
            Some(("folder", n)) => id(n).map_or(Click::Show, Click::Folder),
            _ => Click::Show,
        }
    }
}

/// Answer clicks on toasts for as long as UDM runs.
pub fn listen() -> std::sync::mpsc::Receiver<Click> {
    let (tx, rx) = std::sync::mpsc::channel();
    platform::serve(tx);
    rx
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

/// The string values of the AUMID registration key.
pub fn registration_values(icon: &std::path::Path) -> Vec<(&'static str, String)> {
    vec![
        ("DisplayName", DISPLAY_NAME.to_string()),
        ("IconUri", icon.display().to_string()),
        ("CustomActivator", ACTIVATOR_CLSID.to_string()),
    ]
}

/// How Windows starts UDM for a click when it is not running: hidden, the
/// click then opens the file or the window.
fn server_command() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot find UDM.exe: {e}"))?;
    Ok(format!("\"{}\" --minimized", exe.display()))
}

/// The switch-off Windows Settings records, as a fallback reason: the
/// per-app `Enabled` value under
/// `HKCU\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\<AUMID>`
/// and the global `ToastEnabled` value under
/// `HKCU\Software\Microsoft\Windows\CurrentVersion\PushNotifications`.
/// Read before `ToastNotifier.Setting()`, which lags a change and fails
/// before the AUMID's first toast, so a switched-off toast is never shown
/// into the void.
pub fn disabled_by_settings(
    app_enabled: Option<u32>,
    toasts_enabled: Option<u32>,
) -> Option<&'static str> {
    if toasts_enabled == Some(0) {
        Some("notifications-disabled-for-user")
    } else if app_enabled == Some(0) {
        Some("notifications-disabled-for-app")
    } else {
        None
    }
}

/// Why a notification went to the tray balloon instead of a toast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fallback {
    /// The AUMID registration could not be written.
    Registration(String),
    /// Windows reports toasts from UDM as switched off.
    Disabled(&'static str),
    /// A WinRT call failed.
    Api(String),
    /// No toast backend (non-Windows builds, test fixtures).
    #[cfg_attr(all(windows, not(test)), allow(dead_code))]
    Unavailable,
}

impl Fallback {
    /// Stable reason name for the log and the rig.
    pub fn name(&self) -> &'static str {
        match self {
            Fallback::Registration(_) => "aumid-registration-failed",
            Fallback::Disabled(setting) => setting,
            Fallback::Api(_) => "winrt-error",
            Fallback::Unavailable => "toast-unavailable",
        }
    }

    fn detail(&self) -> &str {
        match self {
            Fallback::Registration(d) | Fallback::Api(d) => d,
            Fallback::Disabled(_) | Fallback::Unavailable => "",
        }
    }
}

/// Something that can show a toast.
pub trait Toaster {
    fn show(&mut self, note: &Note) -> Result<(), Fallback>;
}

/// How one notification was shown.
#[derive(Debug, PartialEq, Eq)]
pub enum Shown {
    Toast,
    /// `accepted` is whether the tray icon took the balloon.
    Balloon {
        reason: Fallback,
        accepted: bool,
    },
}

/// Show `note` as a toast, or as a tray balloon when the toast fails.
pub fn deliver(
    note: &Note,
    toaster: &mut dyn Toaster,
    balloon: &mut dyn FnMut(&Note) -> bool,
) -> Shown {
    match toaster.show(note) {
        Ok(()) => {
            tracing::info!(aumid = AUMID, "notification shown as a toast");
            Shown::Toast
        }
        Err(reason) => {
            let accepted = balloon(note);
            tracing::warn!(
                reason = reason.name(),
                detail = reason.detail(),
                balloon_accepted = accepted,
                "toast not shown; notification fell back to the tray balloon"
            );
            Shown::Balloon { reason, accepted }
        }
    }
}

/// A toaster that never shows anything (test fixtures).
#[cfg(test)]
pub struct NoToaster;

#[cfg(test)]
impl Toaster for NoToaster {
    fn show(&mut self, _note: &Note) -> Result<(), Fallback> {
        Err(Fallback::Unavailable)
    }
}

/// The Windows toast backend. Registers the AUMID on first use.
pub struct SystemToaster {
    data_dir: std::path::PathBuf,
    registered: Option<Result<(), String>>,
}

impl SystemToaster {
    pub fn new(data_dir: std::path::PathBuf) -> Self {
        Self {
            data_dir,
            registered: None,
        }
    }

    /// Write the icon file and the AUMID registration once per run.
    fn ensure_registered(&mut self) -> Result<(), Fallback> {
        let data_dir = &self.data_dir;
        let result = self.registered.get_or_insert_with(|| {
            let icon = data_dir.join(ICON_FILE);
            let picture = if crate::season::christmas() {
                CHRISTMAS_PNG
            } else {
                ICON_PNG
            };
            if std::fs::read(&icon).ok().as_deref() != Some(picture) {
                std::fs::create_dir_all(data_dir)
                    .and_then(|()| std::fs::write(&icon, picture))
                    .map_err(|e| format!("cannot write {}: {e}", icon.display()))?;
            }
            platform::register(
                &format!(r"{REG_CLSID}\{ACTIVATOR_CLSID}\LocalServer32"),
                &[("", server_command()?)],
            )?;
            platform::register(
                &format!(r"{REG_PARENT}\{AUMID}"),
                &registration_values(&icon),
            )
        });
        result.clone().map_err(Fallback::Registration)
    }
}

impl Toaster for SystemToaster {
    fn show(&mut self, note: &Note) -> Result<(), Fallback> {
        self.ensure_registered()?;
        platform::show(&toast_xml(note))
    }
}

#[cfg(windows)]
mod platform {
    use super::{Click, Fallback};
    use std::sync::mpsc::Sender;
    use windows::core::{implement, IUnknown, Interface, Ref, BOOL, GUID, HSTRING, PCWSTR};
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Win32::Foundation::CLASS_E_NOAGGREGATION;
    use windows::Win32::System::Com::{
        CoInitializeEx, CoRegisterClassObject, IClassFactory, IClassFactory_Impl,
        CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, REGCLS_MULTIPLEUSE,
    };
    use windows::Win32::UI::Notifications::{
        INotificationActivationCallback, INotificationActivationCallback_Impl,
        NOTIFICATION_USER_INPUT_DATA,
    };
    use windows::UI::Notifications::{
        NotificationSetting, ToastNotification, ToastNotificationManager,
    };
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegGetValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_DWORD,
    };

    /// [`super::ACTIVATOR_CLSID`].
    pub(super) const ACTIVATOR: GUID = GUID::from_u128(0xe06da550_1bfc_4c32_afe1_43388e899b72);

    const NOTIFY_SETTINGS: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
    const PUSH_SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\PushNotifications";

    /// A REG_DWORD under HKCU, or None when the key or value is absent.
    fn read_dword(key: &str, name: &str) -> Option<u32> {
        let key_w = wide(key);
        let name_w = wide(name);
        let mut value: u32 = 0;
        let mut len = std::mem::size_of::<u32>() as u32;
        // SAFETY: NUL-terminated inputs; `value`/`len` describe a writable
        // 4-byte buffer that outlives the call.
        let rc = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key_w.as_ptr(),
                name_w.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                &mut value as *mut u32 as *mut _,
                &mut len,
            )
        };
        (rc == ERROR_SUCCESS).then_some(value)
    }

    pub(super) fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Create HKCU\`key` and set its string values. Rewrites in place.
    pub fn register(key: &str, values: &[(&str, String)]) -> Result<(), String> {
        let path = wide(key);
        let mut hkey: HKEY = 0;
        // SAFETY: `path` is NUL-terminated and outlives the call; `hkey`
        // receives the opened key, closed below.
        let rc = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                0,
                std::ptr::null_mut(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                std::ptr::null(),
                &mut hkey,
                std::ptr::null_mut(),
            )
        };
        if rc != ERROR_SUCCESS {
            return Err(format!(r"cannot create HKCU\{key} (code {rc})"));
        }
        let mut result = Ok(());
        for (name, value) in values {
            let name_w = wide(name);
            let data = wide(value);
            // SAFETY: `hkey` is open; both buffers are NUL-terminated
            // UTF-16 and outlive the call; the size includes the NUL.
            let rc = unsafe {
                RegSetValueExW(
                    hkey,
                    name_w.as_ptr(),
                    0,
                    REG_SZ,
                    data.as_ptr() as *const u8,
                    (data.len() * 2) as u32,
                )
            };
            if rc != ERROR_SUCCESS {
                result = Err(format!(r"cannot write HKCU\{key}\{name} (code {rc})"));
                break;
            }
        }
        // SAFETY: `hkey` was opened above.
        unsafe { RegCloseKey(hkey) };
        result
    }

    #[implement(INotificationActivationCallback)]
    struct Activator(Sender<Click>);

    impl INotificationActivationCallback_Impl for Activator_Impl {
        fn Activate(
            &self,
            _aumid: &PCWSTR,
            args: &PCWSTR,
            _data: *const NOTIFICATION_USER_INPUT_DATA,
            _count: u32,
        ) -> windows::core::Result<()> {
            let args = if args.is_null() {
                String::new()
            } else {
                // SAFETY: COM hands over a NUL-terminated string that lives
                // for this call.
                unsafe { args.to_string() }.unwrap_or_default()
            };
            tracing::info!(args, "notification clicked");
            let _ = self.0.send(Click::parse(&args));
            Ok(())
        }
    }

    #[implement(IClassFactory)]
    struct Factory(Sender<Click>);

    impl IClassFactory_Impl for Factory_Impl {
        fn CreateInstance(
            &self,
            outer: Ref<IUnknown>,
            iid: *const GUID,
            object: *mut *mut core::ffi::c_void,
        ) -> windows::core::Result<()> {
            if outer.is_some() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            let made: IUnknown = Activator(self.0.clone()).into();
            // SAFETY: COM passes a valid interface id and out pointer.
            unsafe { made.query(iid, object) }.ok()
        }

        fn LockServer(&self, _lock: BOOL) -> windows::core::Result<()> {
            Ok(())
        }
    }

    /// Register the class on a thread of its own, so a click never waits for
    /// the UI thread and the UI thread's COM setup stays as winit made it.
    pub fn serve(tx: Sender<Click>) {
        let spawned = std::thread::Builder::new()
            .name("toast-clicks".into())
            .spawn(move || {
                let factory: IClassFactory = Factory(tx).into();
                // SAFETY: COM is set up on this thread before the call, and
                // the thread keeps it (and the factory) until UDM ends.
                let result = unsafe {
                    CoInitializeEx(None, COINIT_MULTITHREADED)
                        .ok()
                        .and_then(|()| {
                            CoRegisterClassObject(
                                &ACTIVATOR,
                                &factory,
                                CLSCTX_LOCAL_SERVER,
                                REGCLS_MULTIPLEUSE,
                            )
                        })
                };
                match result {
                    Ok(_) => loop {
                        std::thread::park();
                    },
                    Err(error) => tracing::warn!(%error, "notification clicks are off"),
                }
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "notification clicks are off");
        }
    }

    pub fn show(xml: &str) -> Result<(), Fallback> {
        let api = |step: &str| {
            let step = step.to_string();
            move |e: windows::core::Error| Fallback::Api(format!("{step}: {e}"))
        };
        let doc = XmlDocument::new().map_err(api("XmlDocument"))?;
        doc.LoadXml(&HSTRING::from(xml)).map_err(api("LoadXml"))?;
        let toast = ToastNotification::CreateToastNotification(&doc)
            .map_err(api("CreateToastNotification"))?;
        let notifier =
            ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(super::AUMID))
                .map_err(api("CreateToastNotifierWithId"))?;
        // The Settings switches are read first: Windows writes them at once,
        // while Setting() picks a change up later and fails outright
        // ("Element not found") before the AUMID's first toast.
        let app = format!(r"{NOTIFY_SETTINGS}\{}", super::AUMID);
        if let Some(reason) = super::disabled_by_settings(
            read_dword(&app, "Enabled"),
            read_dword(PUSH_SETTINGS, "ToastEnabled"),
        ) {
            return Err(Fallback::Disabled(reason));
        }
        match notifier.Setting() {
            Ok(NotificationSetting::Enabled) => {}
            Ok(setting) => {
                return Err(Fallback::Disabled(match setting {
                    NotificationSetting::DisabledForApplication => "notifications-disabled-for-app",
                    NotificationSetting::DisabledForUser => "notifications-disabled-for-user",
                    NotificationSetting::DisabledByGroupPolicy => {
                        "notifications-disabled-by-policy"
                    }
                    NotificationSetting::DisabledByManifest => "notifications-disabled-by-manifest",
                    _ => "notifications-disabled",
                }))
            }
            Err(e) => tracing::debug!(error = %e, "toast setting unreadable; showing"),
        }
        notifier.Show(&toast).map_err(api("Show"))
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{Click, Fallback};

    pub fn register(_key: &str, _values: &[(&str, String)]) -> Result<(), String> {
        Err("toast registration exists only on Windows".to_string())
    }

    pub fn serve(_tx: std::sync::mpsc::Sender<Click>) {}

    pub fn show(_xml: &str) -> Result<(), Fallback> {
        Err(Fallback::Unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(title: &str, body: &str) -> Note {
        Note {
            title: title.into(),
            body: body.into(),
            warning: false,
            task: None,
            vi: true,
            quiet: false,
        }
    }

    #[test]
    fn toast_xml_carries_title_and_each_body_line() {
        let xml = toast_xml(&note("Đã tải xong 2 tệp", "a.zip\nb & <c>.iso"));
        assert_eq!(
            xml,
            "<toast launch=\"show\"><visual><binding template=\"ToastGeneric\">\
             <text>Đã tải xong 2 tệp</text><text>a.zip</text>\
             <text>b &amp; &lt;c&gt;.iso</text></binding></visual></toast>"
        );
    }

    #[test]
    fn toast_xml_is_a_default_toast_that_action_center_keeps() {
        let xml = toast_xml(&note("t", "b"));
        for banned in ["scenario=", "expir", "duration="] {
            assert!(!xml.contains(banned), "{banned} in {xml}");
        }
    }

    #[test]
    fn a_toast_is_silent_when_udm_made_the_sound() {
        let loud = toast_xml(&note("t", "b"));
        let quiet = toast_xml(&Note {
            quiet: true,
            ..note("t", "b")
        });
        assert!(!loud.contains("<audio"), "{loud}");
        assert!(quiet.contains("<audio silent=\"true\"/>"), "{quiet}");
    }

    #[test]
    fn a_toast_about_one_file_opens_it() {
        let xml = toast_xml(&Note {
            task: Some(7),
            ..note("t", "b")
        });
        assert!(xml.contains("launch=\"file=7\""), "{xml}");
        assert!(
            xml.contains("content=\"Mở tệp\" arguments=\"file=7\""),
            "{xml}"
        );
        assert!(
            xml.contains("content=\"Mở thư mục\" arguments=\"folder=7\""),
            "{xml}"
        );
    }

    #[test]
    fn click_arguments_round_trip_and_junk_only_shows_the_window() {
        for click in [Click::Show, Click::File(7), Click::Folder(u64::MAX)] {
            assert_eq!(Click::parse(&click.args()), click);
        }
        for junk in [
            "",
            "file=",
            "file=../x",
            "file=-1",
            "run=calc",
            "folder=1=2",
        ] {
            assert_eq!(Click::parse(junk), Click::Show, "{junk}");
        }
    }

    /// The way Windows delivers a click, minus the notification itself.
    #[cfg(windows)]
    #[test]
    fn a_click_reaches_udm_through_com() {
        use windows::core::{HSTRING, PCWSTR};
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED,
        };
        use windows::Win32::UI::Notifications::INotificationActivationCallback;
        let clicks = listen();
        let args = HSTRING::from("folder=42");
        // SAFETY: COM is initialised on this thread first; the strings
        // outlive the call.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            let mut made = Err(windows::core::Error::empty());
            for _ in 0..50 {
                made = CoCreateInstance::<_, INotificationActivationCallback>(
                    &platform::ACTIVATOR,
                    None,
                    CLSCTX_LOCAL_SERVER,
                );
                if made.is_ok() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            made.expect("the class is registered")
                .Activate(PCWSTR::null(), &args, &[])
                .unwrap();
        }
        let click = clicks.recv_timeout(std::time::Duration::from_secs(5));
        assert_eq!(click, Ok(Click::Folder(42)));
    }

    #[test]
    fn registration_names_the_app_icon_and_an_activator() {
        let values = registration_values(std::path::Path::new(r"C:\d\notify-icon.png"));
        assert_eq!(
            values,
            vec![
                ("DisplayName", "UDM".to_string()),
                ("IconUri", r"C:\d\notify-icon.png".to_string()),
                ("CustomActivator", ACTIVATOR_CLSID.to_string()),
            ]
        );
        let clsid = ACTIVATOR_CLSID;
        assert!(clsid.len() == 38 && clsid.starts_with('{') && clsid.ends_with('}'));
    }

    #[test]
    fn switched_off_toasts_are_detected_from_the_settings_values() {
        assert_eq!(disabled_by_settings(None, None), None);
        assert_eq!(disabled_by_settings(Some(1), Some(1)), None);
        assert_eq!(
            disabled_by_settings(Some(0), None),
            Some("notifications-disabled-for-app")
        );
        assert_eq!(
            disabled_by_settings(None, Some(0)),
            Some("notifications-disabled-for-user")
        );
        assert_eq!(
            disabled_by_settings(Some(0), Some(0)),
            Some("notifications-disabled-for-user")
        );
    }

    struct Fake(Result<(), Fallback>, usize);

    impl Toaster for Fake {
        fn show(&mut self, _note: &Note) -> Result<(), Fallback> {
            self.1 += 1;
            self.0.clone()
        }
    }

    #[test]
    fn a_shown_toast_does_not_also_raise_a_balloon() {
        let mut balloons = 0;
        let mut toaster = Fake(Ok(()), 0);
        let shown = deliver(&note("t", "b"), &mut toaster, &mut |_| {
            balloons += 1;
            true
        });
        assert_eq!(shown, Shown::Toast);
        assert_eq!((toaster.1, balloons), (1, 0));
    }

    #[test]
    fn a_failed_toast_falls_back_to_the_balloon_with_a_named_reason() {
        let cases = [
            (
                Fallback::Registration("denied".into()),
                "aumid-registration-failed",
            ),
            (
                Fallback::Disabled("notifications-disabled-for-app"),
                "notifications-disabled-for-app",
            ),
            (Fallback::Api("0x80070490".into()), "winrt-error"),
            (Fallback::Unavailable, "toast-unavailable"),
        ];
        for (reason, name) in cases {
            let mut got: Vec<Note> = Vec::new();
            let mut toaster = Fake(Err(reason.clone()), 0);
            let n = note("Download finished", "a.zip");
            let shown = deliver(&n, &mut toaster, &mut |n| {
                got.push(n.clone());
                true
            });
            assert_eq!(reason.name(), name);
            assert_eq!(
                shown,
                Shown::Balloon {
                    reason,
                    accepted: true
                }
            );
            assert_eq!(got, vec![n], "the balloon carries the same note");
        }
    }

    #[test]
    fn registration_failure_is_reported_on_every_show_without_retrying() {
        let dir = std::env::temp_dir().join(format!("udm-toast-test-{}", std::process::id()));
        let mut toaster = SystemToaster::new(dir);
        toaster.registered = Some(Err("denied".into()));
        for _ in 0..2 {
            assert_eq!(
                toaster.show(&note("t", "b")),
                Err(Fallback::Registration("denied".into()))
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn registration_writes_readable_values_and_is_idempotent() {
        use windows_sys::Win32::Foundation::ERROR_SUCCESS;
        use windows_sys::Win32::System::Registry::{
            RegDeleteTreeW, RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ,
        };
        let parent = format!(r"Software\UDM-test-toast-{}", std::process::id());
        let key = format!(r"{parent}\AppUserModelId\{AUMID}");
        let read = |name: &str| -> Option<String> {
            let key_w = platform::wide(&key);
            let name_w = platform::wide(name);
            let mut buf = [0u16; 512];
            let mut len = (buf.len() * 2) as u32;
            // SAFETY: NUL-terminated inputs, `buf`/`len` describe a
            // writable buffer that outlives the call.
            let rc = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    key_w.as_ptr(),
                    name_w.as_ptr(),
                    RRF_RT_REG_SZ,
                    std::ptr::null_mut(),
                    buf.as_mut_ptr() as *mut _,
                    &mut len,
                )
            };
            (rc == ERROR_SUCCESS).then(|| {
                String::from_utf16_lossy(&buf[..len as usize / 2])
                    .trim_end_matches('\0')
                    .to_string()
            })
        };
        let values = registration_values(std::path::Path::new(r"C:\x\notify-icon.png"));
        let first = platform::register(&key, &values);
        let after_first: Vec<_> = values.iter().map(|(n, _)| read(n)).collect();
        let second = platform::register(&key, &values);
        let after_second: Vec<_> = values.iter().map(|(n, _)| read(n)).collect();
        let parent_w = platform::wide(&parent);
        // SAFETY: NUL-terminated path; deletes only this test's own key.
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, parent_w.as_ptr()) };
        assert_eq!((first, second), (Ok(()), Ok(())));
        let expected: Vec<_> = values.iter().map(|(_, v)| Some(v.clone())).collect();
        assert_eq!(after_first, expected);
        assert_eq!(after_second, expected);
    }
}
