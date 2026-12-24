//! Unpack a finished archive next to itself.
//!
//! The reading is done by libarchive, which Windows ships as
//! `archiveint.dll` for its own `tar.exe`, so UDM grows by nothing. The
//! library only reads: every file on disk is made here, from checked names.
//! An archive never decides where it lands, never makes links and never
//! replaces a file that was there before.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

/// More files than any honest archive people download.
const MAX_ENTRIES: u32 = 500_000;
/// An archive that grows past both of these is a decompression bomb.
const BOMB_RATIO: u64 = 200;
const BOMB_FLOOR: u64 = 4 << 30;
/// Space that stays free on the disk.
const HEADROOM: u64 = 512 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Zip,
    SevenZip,
    Rar,
    Tar,
    TarGz,
    TarBz2,
    TarXz,
    TarZst,
}

const ENDINGS: [(&str, Kind); 12] = [
    (".tar.gz", Kind::TarGz),
    (".tgz", Kind::TarGz),
    (".tar.bz2", Kind::TarBz2),
    (".tbz2", Kind::TarBz2),
    (".tar.xz", Kind::TarXz),
    (".txz", Kind::TarXz),
    (".tar.zst", Kind::TarZst),
    (".tzst", Kind::TarZst),
    (".tar", Kind::Tar),
    (".zip", Kind::Zip),
    (".7z", Kind::SevenZip),
    (".rar", Kind::Rar),
];

/// Why an archive stayed packed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// It needs a password.
    Password,
    /// One piece of an archive that was split into several files.
    Parts,
    /// It holds a path that points outside its own folder.
    Unsafe,
    /// Not enough room on the disk, or it grows without end.
    TooBig,
    /// This Windows cannot read this kind of archive.
    Unsupported,
    /// UDM is closing.
    Stopped,
    /// Damaged, or the disk said no.
    Failed(String),
}

/// What came out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unpacked {
    pub folder: PathBuf,
    pub files: u32,
    /// Links and devices, which are never made.
    pub skipped: u32,
}

fn split_name(path: &Path) -> Option<(String, Kind)> {
    let name = path.file_name()?.to_str()?;
    let lower = name.to_ascii_lowercase();
    ENDINGS.iter().find_map(|(ending, kind)| {
        let stem = &name[..lower.strip_suffix(ending)?.len()];
        (!stem.trim_matches(['.', ' ']).is_empty()).then(|| (stem.to_string(), *kind))
    })
}

/// Whether the name says this is an archive UDM unpacks. Office files, APKs
/// and comics are ZIP files inside, and stay whole.
pub fn is_archive(path: &Path) -> bool {
    split_name(path).is_some()
}

/// `name.part2.rar`: one of several.
fn is_piece(stem: &str) -> bool {
    stem.rsplit_once('.').is_some_and(|(_, last)| {
        let last = last.to_ascii_lowercase();
        last.strip_prefix("part")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// One path from an archive as path below the folder it goes to. `None`
/// when it climbs out of it.
fn safe_path(raw: &str) -> Option<PathBuf> {
    let mut path = PathBuf::new();
    for part in raw.split(['/', '\\']) {
        match part {
            "" | "." => continue,
            ".." => return None,
            _ => path.push(safe_part(part)),
        }
    }
    debug_assert!(path.components().all(|c| matches!(c, Component::Normal(_))));
    Some(path)
}

/// A name Windows accepts and that means only itself: no drive, no stream,
/// no device.
fn safe_part(part: &str) -> String {
    let mut name: String = part
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let kept = name.trim_end_matches([' ', '.']).len();
    name.truncate(kept);
    let base = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_uppercase();
    let device = matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|port| {
        base.strip_prefix(port).is_some_and(|n| {
            matches!(n.chars().next(), Some('0'..='9' | '¹' | '²' | '³')) && n.chars().count() == 1
        })
    });
    if device || name.is_empty() {
        name.insert(0, '_');
    }
    name
}

/// `folder/name`, or `folder/name (2)` and so on when that is taken.
fn free_name(folder: &Path, name: &str) -> PathBuf {
    let mut path = folder.join(name);
    let mut n = 2;
    while path.symlink_metadata().is_ok() {
        path = folder.join(format!("{name} ({n})"));
        n += 1;
    }
    path
}

fn disk_error(error: std::io::Error) -> Refusal {
    // ERROR_DISK_FULL, ERROR_HANDLE_DISK_FULL
    let full = cfg!(windows) && matches!(error.raw_os_error(), Some(112 | 39));
    if full {
        Refusal::TooBig
    } else {
        Refusal::Failed(error.to_string())
    }
}

/// A virus scanner that still reads the new files holds their folder for a
/// moment, and Windows refuses to rename it meanwhile.
fn settle(mut rename: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    for wait in [50, 100, 200, 400, 800, 1600] {
        match rename() {
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                std::thread::sleep(Duration::from_millis(wait));
            }
            done => return done,
        }
    }
    rename()
}

/// The folder being filled. It disappears unless everything went well.
struct Workbench(PathBuf);

impl Drop for Workbench {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Unpack `archive` into a new folder beside it. The archive stays. `url` is
/// where it came from: files inherit its "from the Internet" note, so
/// SmartScreen and Office treat them as they would the archive. `free` is
/// the space on the disk, 0 when unknown. `stop` ends the work early and
/// leaves nothing behind.
pub fn unpack(
    archive: &Path,
    url: &str,
    free: u64,
    stop: &AtomicBool,
) -> Result<Unpacked, Refusal> {
    let (stem, kind) = split_name(archive).ok_or(Refusal::Unsupported)?;
    if kind == Kind::Rar && is_piece(&stem) {
        return Err(Refusal::Parts);
    }
    let parent = archive.parent().ok_or(Refusal::Unsupported)?;
    let packed = fs::metadata(archive).map_err(disk_error)?.len();
    let mut room = packed.saturating_mul(BOMB_RATIO).max(BOMB_FLOOR);
    if free > 0 {
        room = room.min(free.saturating_sub(HEADROOM));
    }

    let mut reader = libarchive::Reader::open(archive, kind)?;
    let folder = safe_part(&stem);
    let bench = Workbench(free_name(parent, &format!("{folder}.unpacking")));
    fs::create_dir(&bench.0).map_err(disk_error)?;
    let mut out = Unpacked {
        folder: PathBuf::new(),
        files: 0,
        skipped: 0,
    };
    let mut buffer = vec![0u8; 256 * 1024];
    let mut entries = 0u32;
    while let Some(entry) = reader.next()? {
        if stop.load(Ordering::Relaxed) {
            return Err(Refusal::Stopped);
        }
        entries += 1;
        if entries > MAX_ENTRIES {
            return Err(Refusal::TooBig);
        }
        let inside = safe_path(&entry.name).ok_or(Refusal::Unsafe)?;
        if inside.as_os_str().is_empty() {
            continue;
        }
        let path = bench.0.join(inside);
        match entry.what {
            libarchive::What::Folder => fs::create_dir_all(&path).map_err(disk_error)?,
            libarchive::What::Other => out.skipped += 1,
            libarchive::What::File => {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent).map_err(disk_error)?;
                }
                let mut file = File::create(&path).map_err(disk_error)?;
                loop {
                    if stop.load(Ordering::Relaxed) {
                        return Err(Refusal::Stopped);
                    }
                    let n = reader.read(&mut buffer)?;
                    if n == 0 {
                        break;
                    }
                    room = room.checked_sub(n as u64).ok_or(Refusal::TooBig)?;
                    file.write_all(&buffer[..n]).map_err(disk_error)?;
                }
                #[cfg(windows)]
                crate::finalize::mark_from_internet(&path, url);
                #[cfg(not(windows))]
                let _ = url;
                // After the note, which counts as a change to the file.
                if let Some(at) = entry.modified {
                    let _ = file.set_modified(at);
                }
                out.files += 1;
            }
        }
    }
    if out.files == 0 {
        return Err(Refusal::Failed("the archive is empty".into()));
    }

    // One folder inside is the folder; a second one around it helps nobody.
    let mut top = fs::read_dir(&bench.0).map_err(disk_error)?;
    let only = match (top.next(), top.next()) {
        (Some(Ok(entry)), None) if entry.file_type().is_ok_and(|t| t.is_dir()) => Some(entry),
        _ => None,
    };
    drop(top);
    let (from, name) = match only {
        Some(entry) => (
            entry.path(),
            entry.file_name().to_string_lossy().into_owned(),
        ),
        None => (bench.0.clone(), folder),
    };
    out.folder = free_name(parent, &name);
    settle(|| fs::rename(&from, &out.folder)).map_err(disk_error)?;
    Ok(out)
}

/// The few calls UDM needs from libarchive, loaded when first used.
#[allow(unsafe_code)]
mod libarchive {
    use std::ffi::{c_char, c_int, c_void, CStr};
    use std::marker::PhantomData;
    use std::sync::OnceLock;

    use super::{Duration, Kind, Path, Refusal, SystemTime};

    const OK: c_int = 0;
    const EOF: c_int = 1;
    const RETRY: c_int = -10;
    const WARN: c_int = -20;

    type Handle = *mut c_void;
    type OnHandle = unsafe extern "C" fn(Handle) -> c_int;
    type Text = unsafe extern "C" fn(Handle) -> *const c_char;

    macro_rules! calls {
        ($($name:ident: $kind:ty = $symbol:expr;)*) => {
            struct Calls { $($name: $kind,)* }
            impl Calls {
                fn load() -> Option<Calls> {
                    let library = Library::open()?;
                    // SAFETY: each type is the prototype in archive.h or
                    // archive_entry.h, stable since libarchive 3.2.
                    Some(Calls { $($name: unsafe {
                        std::mem::transmute::<*mut c_void, $kind>(library.find($symbol)?)
                    },)* })
                }
            }
        };
    }

    calls! {
        new: unsafe extern "C" fn() -> Handle = c"archive_read_new";
        free: OnHandle = c"archive_read_free";
        zip: OnHandle = c"archive_read_support_format_zip";
        seven_zip: OnHandle = c"archive_read_support_format_7zip";
        rar: OnHandle = c"archive_read_support_format_rar";
        tar: OnHandle = c"archive_read_support_format_tar";
        gzip: OnHandle = c"archive_read_support_filter_gzip";
        bzip2: OnHandle = c"archive_read_support_filter_bzip2";
        xz: OnHandle = c"archive_read_support_filter_xz";
        open: Open = OPEN;
        next: unsafe extern "C" fn(Handle, *mut Handle) -> c_int = c"archive_read_next_header";
        data: unsafe extern "C" fn(Handle, *mut c_void, usize) -> isize = c"archive_read_data";
        error: Text = c"archive_error_string";
        path: Path8Or16 = PATH;
        hardlink: Text = c"archive_entry_hardlink";
        filetype: unsafe extern "C" fn(Handle) -> u32 = c"archive_entry_filetype";
        encrypted: OnHandle = c"archive_entry_is_encrypted";
        any_encrypted: OnHandle = c"archive_read_has_encrypted_entries";
        has_mtime: OnHandle = c"archive_entry_mtime_is_set";
        mtime: unsafe extern "C" fn(Handle) -> i64 = c"archive_entry_mtime";
    }

    /// Newer than the rest: Windows 10 may not have them.
    fn optional(symbol: &CStr) -> Option<OnHandle> {
        let found = Library::open()?.find(symbol)?;
        // SAFETY: only asked for `int f(struct archive *)` functions.
        Some(unsafe { std::mem::transmute::<*mut c_void, OnHandle>(found) })
    }

    #[cfg(windows)]
    type Open = unsafe extern "C" fn(Handle, *const u16, usize) -> c_int;
    #[cfg(windows)]
    const OPEN: &CStr = c"archive_read_open_filename_w";
    // On Windows libarchive keeps names as UTF-16. Its UTF-8 getter goes
    // through the ANSI code page in older versions and loses letters.
    #[cfg(windows)]
    type Path8Or16 = unsafe extern "C" fn(Handle) -> *const u16;
    #[cfg(windows)]
    const PATH: &CStr = c"archive_entry_pathname_w";
    #[cfg(not(windows))]
    type Open = unsafe extern "C" fn(Handle, *const c_char, usize) -> c_int;
    #[cfg(not(windows))]
    const OPEN: &CStr = c"archive_read_open_filename";
    #[cfg(not(windows))]
    type Path8Or16 = Text;
    #[cfg(not(windows))]
    const PATH: &CStr = c"archive_entry_pathname_utf8";

    /// Never unloaded: the calls live as long as the process.
    struct Library(*mut c_void);

    #[cfg(windows)]
    impl Library {
        fn open() -> Option<Library> {
            use windows_sys::Win32::System::LibraryLoader::{
                LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
            };
            let name: Vec<u16> = "archiveint.dll\0".encode_utf16().collect();
            // SAFETY: a terminated name; System32 only, so no file beside
            // UDM or in the download folder can take its place.
            let library = unsafe { LoadLibraryExW(name.as_ptr(), 0, LOAD_LIBRARY_SEARCH_SYSTEM32) };
            (library != 0).then_some(Library(library as *mut c_void))
        }

        fn find(&self, symbol: &CStr) -> Option<*mut c_void> {
            use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
            // SAFETY: a loaded module and a terminated name.
            unsafe { GetProcAddress(self.0 as isize, symbol.as_ptr().cast()) }
                .map(|f| f as *mut c_void)
        }
    }

    #[cfg(not(windows))]
    impl Library {
        fn open() -> Option<Library> {
            let names = [c"libarchive.so.13", c"libarchive.13.dylib"];
            // Names pass through the locale here, and "C" has only ASCII.
            #[cfg(target_os = "linux")]
            const LC_CTYPE: c_int = 0;
            #[cfg(not(target_os = "linux"))]
            const LC_CTYPE: c_int = 2;
            // SAFETY: terminated names; RTLD_NOW.
            unsafe { setlocale(LC_CTYPE, c"C.UTF-8".as_ptr()) };
            names
                .iter()
                .map(|name| unsafe { dlopen(name.as_ptr(), 2) })
                .find(|library| !library.is_null())
                .map(Library)
        }

        fn find(&self, symbol: &CStr) -> Option<*mut c_void> {
            // SAFETY: a loaded library and a terminated name.
            let found = unsafe { dlsym(self.0, symbol.as_ptr()) };
            (!found.is_null()).then_some(found)
        }
    }

    #[cfg(not(windows))]
    extern "C" {
        fn setlocale(category: c_int, locale: *const c_char) -> *mut c_char;
        fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(library: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }

    fn calls() -> Option<&'static Calls> {
        static CALLS: OnceLock<Option<Calls>> = OnceLock::new();
        CALLS.get_or_init(Calls::load).as_ref()
    }

    pub(super) enum What {
        File,
        Folder,
        /// Links, pipes and devices.
        Other,
    }

    pub(super) struct Entry {
        pub name: String,
        pub what: What,
        pub modified: Option<SystemTime>,
    }

    pub(super) struct Reader {
        calls: &'static Calls,
        archive: Handle,
        /// A handle belongs to the thread that made it.
        _here: PhantomData<*mut c_void>,
    }

    impl Drop for Reader {
        fn drop(&mut self) {
            // SAFETY: made by `archive_read_new`, freed once. Closes the file.
            unsafe { (self.calls.free)(self.archive) };
        }
    }

    impl Reader {
        pub(super) fn open(path: &Path, kind: Kind) -> Result<Reader, Refusal> {
            let calls = calls().ok_or(Refusal::Unsupported)?;
            // SAFETY: no arguments; null is checked.
            let archive = unsafe { (calls.new)() };
            if archive.is_null() {
                return Err(Refusal::Unsupported);
            }
            let reader = Reader {
                calls,
                archive,
                _here: PhantomData,
            };
            // Only what the name promises. A filter that answers "warning"
            // would start a program such as `xz` from the PATH: refused.
            let wanted: Vec<OnHandle> = match kind {
                Kind::Zip => vec![calls.zip],
                Kind::SevenZip => vec![calls.seven_zip],
                Kind::Rar => std::iter::once(calls.rar)
                    .chain(optional(c"archive_read_support_format_rar5"))
                    .collect(),
                Kind::Tar => vec![calls.tar],
                Kind::TarGz => vec![calls.tar, calls.gzip],
                Kind::TarBz2 => vec![calls.tar, calls.bzip2],
                Kind::TarXz => vec![calls.tar, calls.xz],
                Kind::TarZst => vec![
                    calls.tar,
                    optional(c"archive_read_support_filter_zstd").ok_or(Refusal::Unsupported)?,
                ],
            };
            for support in wanted {
                // SAFETY: a live handle that is not open yet.
                if unsafe { support(archive) } != OK {
                    return Err(Refusal::Unsupported);
                }
            }
            const BLOCK: usize = 128 * 1024;
            #[cfg(windows)]
            let opened = {
                use std::os::windows::ffi::OsStrExt;
                let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
                // SAFETY: a terminated path that outlives the call.
                unsafe { (calls.open)(archive, wide.as_ptr(), BLOCK) }
            };
            #[cfg(not(windows))]
            let opened = {
                use std::os::unix::ffi::OsStrExt;
                let name = std::ffi::CString::new(path.as_os_str().as_bytes())
                    .map_err(|_| Refusal::Unsupported)?;
                // SAFETY: a terminated path that outlives the call.
                unsafe { (calls.open)(archive, name.as_ptr(), BLOCK) }
            };
            if opened != OK {
                return Err(reader.problem());
            }
            Ok(reader)
        }

        fn problem(&self) -> Refusal {
            // SAFETY: a live handle.
            if unsafe { (self.calls.any_encrypted)(self.archive) } > 0 {
                return Refusal::Password;
            }
            // SAFETY: a live handle; the text is copied before the next call.
            let text = unsafe { text(self.calls.error, self.archive) };
            Refusal::Failed(text.unwrap_or_else(|| "the archive cannot be read".into()))
        }

        pub(super) fn next(&mut self) -> Result<Option<Entry>, Refusal> {
            let calls = self.calls;
            let mut entry: Handle = std::ptr::null_mut();
            let mut tries = 0;
            // SAFETY: a live, open handle. The entry stays valid until the
            // next header is read, and everything is copied out of it here.
            unsafe {
                loop {
                    match (calls.next)(self.archive, &mut entry) {
                        OK | WARN => break,
                        EOF => return Ok(None),
                        RETRY if tries < 3 => tries += 1,
                        _ => return Err(self.problem()),
                    }
                }
                if (calls.encrypted)(entry) > 0 {
                    return Err(Refusal::Password);
                }
                let name = path_text(calls.path, entry).ok_or_else(|| self.problem())?;
                let what = if !(calls.hardlink)(entry).is_null() {
                    What::Other
                } else {
                    match (calls.filetype)(entry) & 0o170000 {
                        0o100000 => What::File,
                        0o040000 => What::Folder,
                        _ => What::Other,
                    }
                };
                let modified = ((calls.has_mtime)(entry) != 0)
                    .then(|| (calls.mtime)(entry))
                    .and_then(|at| u64::try_from(at).ok())
                    .and_then(|at| SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(at)));
                Ok(Some(Entry {
                    name,
                    what,
                    modified,
                }))
            }
        }

        /// The next bytes of the current file; 0 at its end.
        pub(super) fn read(&mut self, buffer: &mut [u8]) -> Result<usize, Refusal> {
            for _ in 0..4 {
                // SAFETY: a live handle and a buffer of the stated length.
                let n = unsafe {
                    (self.calls.data)(self.archive, buffer.as_mut_ptr().cast(), buffer.len())
                };
                match usize::try_from(n) {
                    Ok(n) => return Ok(n.min(buffer.len())),
                    Err(_) if n == RETRY as isize => continue,
                    Err(_) => break,
                }
            }
            Err(self.problem())
        }
    }

    #[cfg(windows)]
    unsafe fn path_text(call: Path8Or16, entry: Handle) -> Option<String> {
        let start = call(entry);
        if start.is_null() {
            return None;
        }
        let mut len = 0;
        while *start.add(len) != 0 {
            len += 1;
        }
        Some(String::from_utf16_lossy(std::slice::from_raw_parts(
            start, len,
        )))
    }

    #[cfg(not(windows))]
    unsafe fn path_text(call: Path8Or16, entry: Handle) -> Option<String> {
        text(call, entry)
    }

    unsafe fn text(call: Text, handle: Handle) -> Option<String> {
        let text = call(handle);
        (!text.is_null()).then(|| CStr::from_ptr(text).to_string_lossy().into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Small archives written by libarchive 3.7, and one RAR put together by
    /// hand, since only RARLAB's own program writes those.
    fn fixture(name: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let from = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/extract")
            .join(name);
        let to = dir.path().join(name);
        fs::copy(from, &to).unwrap();
        (dir, to)
    }

    fn go(archive: &Path) -> Result<Unpacked, Refusal> {
        unpack(archive, "https://example.com/a", 0, &AtomicBool::new(false))
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn several_files_get_a_folder_named_after_the_archive() {
        for name in ["two.zip", "two.7z"] {
            let (dir, archive) = fixture(name);
            let out = go(&archive).unwrap();
            assert_eq!(out.folder, dir.path().join("two"), "{name}");
            assert_eq!((out.files, out.skipped), (2, 0), "{name}");
            let readme = out.folder.join("readme.txt");
            assert_eq!(fs::read(&readme).unwrap(), b"spring rolls\n".repeat(40));
            assert_eq!(
                fs::read(out.folder.join("ảnh/tết.txt")).unwrap(),
                b"chuc mung nam moi"
            );
            assert!(out.folder.join("ảnh/empty").is_dir());
            assert_eq!(names(dir.path()), ["two", name], "the archive stays");
        }
    }

    #[test]
    fn a_single_folder_inside_is_not_wrapped_in_another() {
        for name in ["one.tar.gz", "one.tar.bz2", "one.tar.xz", "one.tar.zst"] {
            let (dir, archive) = fixture(name);
            let out = go(&archive).unwrap();
            assert_eq!(names(dir.path()), ["album", name]);
            assert_eq!(names(&out.folder), ["a.txt", "b"]);
            let at = fs::metadata(out.folder.join("a.txt")).unwrap();
            assert_eq!(
                at.modified().unwrap(),
                SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000)
            );
        }
    }

    #[test]
    fn rar_opens_and_backslashes_are_folders() {
        let (dir, archive) = fixture("one.rar");
        go(&archive).unwrap();
        assert_eq!(
            fs::read(dir.path().join("docs/note.txt")).unwrap(),
            b"stored in a rar"
        );
    }

    #[test]
    fn what_is_already_there_is_never_touched() {
        let (dir, archive) = fixture("one.tar.gz");
        fs::create_dir(dir.path().join("album")).unwrap();
        fs::write(dir.path().join("album/a.txt"), "mine").unwrap();
        let out = go(&archive).unwrap();
        assert_eq!(out.folder, dir.path().join("album (2)"));
        assert_eq!(fs::read(dir.path().join("album/a.txt")).unwrap(), b"mine");
    }

    #[test]
    fn a_refused_archive_leaves_nothing_behind() {
        for (name, why) in [
            ("climb.tar.gz", Refusal::Unsafe),
            ("locked.zip", Refusal::Password),
        ] {
            let (dir, archive) = fixture(name);
            assert_eq!(go(&archive), Err(why));
            assert_eq!(names(dir.path()), [name]);
        }

        let (dir, archive) = fixture("two.zip");
        let cut = fs::read(&archive).unwrap();
        fs::write(&archive, &cut[..cut.len() / 3]).unwrap();
        assert!(matches!(go(&archive), Err(Refusal::Failed(_))));
        assert_eq!(names(dir.path()), ["two.zip"]);

        let stopped = unpack(&archive, "", 0, &AtomicBool::new(true));
        assert!(stopped.is_err());
        let part = dir.path().join("film.part2.rar");
        fs::write(&part, "Rar!").unwrap();
        assert_eq!(go(&part), Err(Refusal::Parts));
    }

    #[test]
    fn links_are_left_out_and_nothing_is_written_through_them() {
        let (_dir, archive) = fixture("links.tar.gz");
        let out = go(&archive).unwrap();
        assert_eq!((out.files, out.skipped), (2, 2));
        let inside = out.folder.join("out/passwd");
        assert!(fs::symlink_metadata(out.folder.join("out"))
            .unwrap()
            .is_dir());
        assert_eq!(fs::read(inside).unwrap(), b"x");
        assert!(!out.folder.join("hard").exists());
    }

    #[test]
    fn it_stops_before_the_disk_is_full() {
        let (dir, archive) = fixture("bomb.zip");
        let tight = unpack(&archive, "", HEADROOM + 1_000_000, &AtomicBool::new(false));
        assert_eq!(tight, Err(Refusal::TooBig));
        assert_eq!(names(dir.path()), ["bomb.zip"]);
        let roomy = unpack(&archive, "", HEADROOM + 4_000_000, &AtomicBool::new(false));
        assert_eq!(roomy.unwrap().files, 1);
    }

    #[test]
    fn names_from_an_archive_mean_only_themselves() {
        let path = |raw: &str| safe_path(raw).map(|p| p.to_string_lossy().replace('\\', "/"));
        assert_eq!(path("/etc/passwd").as_deref(), Some("etc/passwd"));
        assert_eq!(
            path(r"C:\Windows\a.dll").as_deref(),
            Some("C_/Windows/a.dll")
        );
        assert_eq!(path("a.txt:evil").as_deref(), Some("a.txt_evil"));
        assert_eq!(path("nul.txt").as_deref(), Some("_nul.txt"));
        assert_eq!(path("COM1").as_deref(), Some("_COM1"));
        assert_eq!(path("common/a. ").as_deref(), Some("common/a"));
        assert_eq!(path("a/ ... /b").as_deref(), Some("a/_/b"));
        assert_eq!(path("a/../b"), None);
        assert_eq!(path(r"..\b"), None);
        assert_eq!(path("./").as_deref(), Some(""));
    }

    #[test]
    fn only_real_archives_count() {
        for yes in ["a.zip", "A.ZIP", "b.tar.gz", "c.7z", "d.TGZ", "e.rar"] {
            assert!(is_archive(Path::new(yes)), "{yes}");
        }
        for no in [
            "a.docx", "b.gz", "c.apk", ".zip", "d.7z.001", "e.exe", "zip",
        ] {
            assert!(!is_archive(Path::new(no)), "{no}");
        }
        assert!(is_piece("film.part01") && !is_piece("film.party") && !is_piece("part1"));
    }
}
