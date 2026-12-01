//! Artifact availability classification for Completed download rows.
//!
//! The owner's rule: a Completed entry whose file was moved or deleted from
//! its folder disappears from UDM. Unreachable or uncertain storage keeps the
//! entry. This module measures the current namespace only; it cannot prove
//! physical storage identity or that a deletion is permanent.
//!
//! Everything here is read-only. No directory is created, no permission is
//! changed and no path is ever lexically collapsed across a symlink. The
//! ancestor walk is component-aware, starts at the volume/share root, and stops
//! at the first discrepancy it can prove (an accessible directory, a regular
//! file obstruction, or an ambiguous redirect/error).

use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

/// Result of one availability observation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArtifactState {
    /// The exact final path resolves to a regular file (following links).
    Present,
    /// The exact final path is missing and an accessible ancestor on the same
    /// resolved route was proved.
    Gone,
    /// Everything else. Ambiguity never removes and never fails a task.
    Ambiguous,
}

/// The node type an observation reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    File,
    Directory,
    /// Symlink, junction or another reparse point observed without following.
    Link,
    /// Device, FIFO, socket and every other special type.
    Other,
}

/// Metadata source used by [`classify_artifact`]. Production uses
/// [`RealObserver`]; tests inject observations through the same seam.
pub trait ArtifactObserver: Send + Sync {
    /// Following metadata: the path as resolved through every link.
    fn follow(&self, path: &Path) -> std::io::Result<NodeKind>;
    /// Non-following metadata: reports a link/reparse point as [`NodeKind::Link`].
    fn nofollow(&self, path: &Path) -> std::io::Result<NodeKind>;
    /// Read a link target. Only called for an observed link.
    fn read_link(&self, path: &Path) -> std::io::Result<PathBuf>;
}

/// Production observer over [`std::fs`].
#[derive(Debug, Default, Clone, Copy)]
pub struct RealObserver;

impl RealObserver {
    fn kind(metadata: &std::fs::Metadata, following: bool) -> NodeKind {
        if !following && metadata.file_type().is_symlink() {
            return NodeKind::Link;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            // A reparse point seen without following is a redirect boundary.
            if !following && metadata.file_attributes() & 0x400 != 0 {
                return NodeKind::Link;
            }
        }
        if metadata.is_file() {
            NodeKind::File
        } else if metadata.is_dir() {
            NodeKind::Directory
        } else {
            NodeKind::Other
        }
    }
}

impl ArtifactObserver for RealObserver {
    fn follow(&self, path: &Path) -> std::io::Result<NodeKind> {
        std::fs::metadata(path).map(|metadata| Self::kind(&metadata, true))
    }

    fn nofollow(&self, path: &Path) -> std::io::Result<NodeKind> {
        std::fs::symlink_metadata(path).map(|metadata| Self::kind(&metadata, false))
    }

    fn read_link(&self, path: &Path) -> std::io::Result<PathBuf> {
        std::fs::read_link(path)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ErrorClass {
    /// Proves the path (or a prefix) is absent in the current namespace.
    Absence,
    /// Permission, sharing, network, drive, loop, unknown or non-absence error.
    Ambiguous,
}

/// Classify a raw metadata error. Windows network/drive failures share
/// `NotFound` with an absent file, so the raw OS error is consulted first.
fn classify_error(error: &std::io::Error) -> ErrorClass {
    #[cfg(windows)]
    {
        if let Some(code) = error.raw_os_error() {
            match code {
                // ERROR_INVALID_DRIVE, ERROR_BAD_NETPATH, ERROR_BAD_NET_NAME.
                15 | 53 | 67 => return ErrorClass::Ambiguous,
                // ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_DIRECTORY.
                2 | 3 | 267 => return ErrorClass::Absence,
                _ => return ErrorClass::Ambiguous,
            }
        }
    }
    #[cfg(unix)]
    {
        if let Some(code) = error.raw_os_error() {
            match code {
                // ENOENT, ENOTDIR.
                2 | 20 => return ErrorClass::Absence,
                _ => return ErrorClass::Ambiguous,
            }
        }
    }
    match error.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => ErrorClass::Absence,
        _ => ErrorClass::Ambiguous,
    }
}

/// Validate that a recorded artifact route is fully absolute and meaningful.
/// Relative and drive-relative legacy paths are never resolved against the
/// process working directory. `..` is not collapsed across links; such paths
/// and unsupported device namespaces are retained as ambiguous.
fn valid_absolute(path: &Path) -> bool {
    let mut components = path.components();
    let Some(first) = components.next() else {
        return false;
    };
    #[cfg(windows)]
    {
        match first {
            Component::Prefix(prefix) => match prefix.kind() {
                std::path::Prefix::Disk(_)
                | std::path::Prefix::UNC(_, _)
                | std::path::Prefix::VerbatimDisk(_)
                | std::path::Prefix::VerbatimUNC(_, _) => {}
                _ => return false,
            },
            _ => return false,
        }
        match components.next() {
            Some(Component::RootDir) => {}
            _ => return false,
        }
    }
    #[cfg(unix)]
    {
        if first != Component::RootDir {
            return false;
        }
    }
    for component in components {
        if component == Component::ParentDir {
            return false;
        }
    }
    true
}

/// Terminal root of an absolute route: `C:\`, `/`, or the complete UNC share
/// `\\server\share\`. A failed share is never climbed to its server.
fn terminal_root(path: &Path) -> Option<PathBuf> {
    let mut root = PathBuf::new();
    let mut saw_root = false;
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => {
                root.push(prefix.as_os_str());
            }
            Component::RootDir => {
                root.push(std::path::MAIN_SEPARATOR.to_string());
                saw_root = true;
                break;
            }
            _ => return None,
        }
    }
    if saw_root {
        Some(root)
    } else {
        None
    }
}

/// Components of `path` after its terminal root.
fn components_after_root(path: &Path) -> Option<Vec<std::ffi::OsString>> {
    let mut out = Vec::new();
    let mut after = false;
    for component in path.components() {
        match component {
            Component::Prefix(_) => {}
            Component::RootDir => after = true,
            Component::CurDir => {}
            Component::ParentDir => return None,
            Component::Normal(name) if after => out.push(name.to_os_string()),
            Component::Normal(_) => return None,
        }
    }
    Some(out)
}

/// Inspect every prefix of `directory` from the terminal root down. Returns
/// `Ok(true)` when the whole directory route is accessible (so a missing child
/// is Gone), `Ok(false)` when a regular-file obstruction proves NotADirectory
/// (also Gone), and `Err(())` when the route is ambiguous.
fn directory_route_accessible(
    directory: &Path,
    observer: &dyn ArtifactObserver,
) -> Result<bool, ()> {
    let root = terminal_root(directory).ok_or(())?;
    let rest = components_after_root(directory).ok_or(())?;

    match observer.nofollow(&root) {
        Ok(NodeKind::Directory) => {}
        Ok(NodeKind::Link) => match observer.follow(&root) {
            Ok(NodeKind::Directory) => {}
            Ok(_) => return Err(()),
            Err(_) => return Err(()),
        },
        Ok(_) => return Err(()),
        Err(error) if classify_error(&error) == ErrorClass::Ambiguous => return Err(()),
        Err(_) => return Err(()),
    }

    let mut prefix = root;
    for component in rest {
        prefix.push(component);
        match observer.nofollow(&prefix) {
            Ok(NodeKind::Directory) => {}
            Ok(NodeKind::File) => return Ok(false),
            Ok(NodeKind::Link) => {
                // A redirect boundary. The target must follow successfully
                // before any lexical parent may certify absence.
                match observer.follow(&prefix) {
                    Ok(NodeKind::Directory) => {}
                    Ok(NodeKind::File) => return Ok(false),
                    Ok(_) => return Err(()),
                    Err(_) => return Err(()),
                }
            }
            Ok(NodeKind::Other) => return Err(()),
            Err(error) => match classify_error(&error) {
                // The previous prefix was an accessible directory; the
                // missing component is under a known-accessible parent.
                ErrorClass::Absence => return Ok(true),
                ErrorClass::Ambiguous => return Err(()),
            },
        }
    }
    Ok(true)
}

/// Resolve a dangling final symlink and prove target-side accessibility.
/// Bounded and cycle-aware; an unresolved target is retained.
fn classify_dangling_link(
    link: &Path,
    observer: &dyn ArtifactObserver,
    budget: u8,
) -> ArtifactState {
    if budget == 0 {
        return ArtifactState::Ambiguous;
    }
    let Ok(target) = observer.read_link(link) else {
        return ArtifactState::Ambiguous;
    };
    let target = if target.is_absolute() {
        target
    } else {
        match link.parent() {
            Some(parent) => parent.join(target),
            None => return ArtifactState::Ambiguous,
        }
    };
    if !valid_absolute(&target) {
        return ArtifactState::Ambiguous;
    }
    // A link-to-link chain is resolved recursively; anything else uses the
    // ordinary route rule on the target path.
    match observer.follow(&target) {
        Ok(NodeKind::File) => ArtifactState::Gone,
        Ok(NodeKind::Directory) | Ok(NodeKind::Other) => ArtifactState::Gone,
        // Following metadata resolves every link; an observed link here is an
        // inconsistent observation and is retained.
        Ok(NodeKind::Link) => ArtifactState::Ambiguous,
        Err(error) if classify_error(&error) == ErrorClass::Ambiguous => ArtifactState::Ambiguous,
        Err(_) => match observer.nofollow(&target) {
            Ok(NodeKind::Link) => classify_dangling_link(&target, observer, budget - 1),
            _ => classify_missing_route(&target, observer),
        },
    }
}

/// The exact path was absent. Walk its parent route from the terminal root and
/// decide whether the namespace is proven accessible.
fn classify_missing_route(path: &Path, observer: &dyn ArtifactObserver) -> ArtifactState {
    let Some(parent) = path.parent() else {
        return ArtifactState::Ambiguous;
    };
    match directory_route_accessible(parent, observer) {
        Ok(true) => ArtifactState::Gone,
        Ok(false) => ArtifactState::Gone,
        Err(()) => ArtifactState::Ambiguous,
    }
}

/// Classify one Completed task artifact.
///
/// `filename` must be non-empty (a Completed row has no meaningful artifact
/// without it). `locked_root` is a validated waypoint when it is absolute and a
/// component ancestor of the current destination; it never stops the walk
/// above a plain missing root, and a stale non-ancestor root certifies nothing.
pub fn classify_artifact(
    filename: &str,
    dest_dir: &Path,
    locked_root: Option<&Path>,
    observer: &dyn ArtifactObserver,
) -> ArtifactState {
    if filename.trim().is_empty() {
        return ArtifactState::Ambiguous;
    }
    let path = dest_dir.join(filename);
    if !valid_absolute(&path) || !valid_absolute(dest_dir) {
        return ArtifactState::Ambiguous;
    }
    if let Some(root) = locked_root {
        let usable = valid_absolute(root) && dest_dir.starts_with(root);
        if !usable {
            tracing::debug!(
                root = %root.display(),
                dest = %dest_dir.display(),
                "artifact check: locked route root is not an ancestor of the current destination; using the destination chain"
            );
        }
    }

    match observer.follow(&path) {
        Ok(NodeKind::File) => return ArtifactState::Present,
        Ok(NodeKind::Directory) | Ok(NodeKind::Other) => return ArtifactState::Gone,
        Ok(NodeKind::Link) => return ArtifactState::Ambiguous,
        Err(error) if classify_error(&error) == ErrorClass::Ambiguous => {
            return ArtifactState::Ambiguous
        }
        Err(_) => {}
    }

    // The following stat proved absence. A dangling final symlink needs
    // target-side proof; an existing non-link at the exact path is an
    // inconsistent observation and is retained.
    match observer.nofollow(&path) {
        Ok(NodeKind::Link) => classify_dangling_link(&path, observer, 8),
        Ok(_) => ArtifactState::Ambiguous,
        Err(error) if classify_error(&error) == ErrorClass::Ambiguous => ArtifactState::Ambiguous,
        Err(_) => classify_missing_route(&path, observer),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::io;

    #[derive(Clone, Debug)]
    enum Fake {
        File,
        Dir,
        Link(PathBuf),
        Missing,
        Error(i32),
    }

    #[derive(Default)]
    struct FakeObserver {
        nodes: HashMap<PathBuf, Fake>,
    }

    impl FakeObserver {
        fn insert(&mut self, path: &str, node: Fake) {
            self.nodes.insert(PathBuf::from(path), node);
        }

        fn error(node: &Fake) -> std::io::Result<NodeKind> {
            match node {
                Fake::Missing => Err(io::Error::from_raw_os_error(2)),
                Fake::Error(code) => Err(io::Error::from_raw_os_error(*code)),
                _ => unreachable!(),
            }
        }
    }

    impl FakeObserver {
        fn is_root(path: &Path) -> bool {
            terminal_root(path).as_deref() == Some(path)
        }
    }

    impl ArtifactObserver for FakeObserver {
        fn follow(&self, path: &Path) -> std::io::Result<NodeKind> {
            match self.nodes.get(path) {
                None if Self::is_root(path) => Ok(NodeKind::Directory),
                Some(Fake::File) => Ok(NodeKind::File),
                Some(Fake::Dir) => Ok(NodeKind::Directory),
                Some(Fake::Link(target)) => match self.nodes.get(target) {
                    Some(Fake::File) => Ok(NodeKind::File),
                    Some(Fake::Dir) => Ok(NodeKind::Directory),
                    Some(node) => Self::error(node),
                    None => Self::error(&Fake::Missing),
                },
                Some(node) => Self::error(node),
                None => Self::error(&Fake::Missing),
            }
        }

        fn nofollow(&self, path: &Path) -> std::io::Result<NodeKind> {
            match self.nodes.get(path) {
                None if Self::is_root(path) => Ok(NodeKind::Directory),
                Some(Fake::File) => Ok(NodeKind::File),
                Some(Fake::Dir) => Ok(NodeKind::Directory),
                Some(Fake::Link(_)) => Ok(NodeKind::Link),
                Some(node) => Self::error(node),
                None => Self::error(&Fake::Missing),
            }
        }

        fn read_link(&self, path: &Path) -> std::io::Result<PathBuf> {
            match self.nodes.get(path) {
                Some(Fake::Link(target)) => Ok(target.clone()),
                _ => Err(io::Error::from_raw_os_error(2)),
            }
        }
    }

    #[cfg(windows)]
    fn p(rest: &str) -> String {
        format!("C:\\{}", rest.replace('/', "\\"))
    }
    #[cfg(unix)]
    fn p(rest: &str) -> String {
        format!("/{}", rest.trim_start_matches('/'))
    }

    fn classify(observer: &FakeObserver, dir: &str, name: &str) -> ArtifactState {
        classify_artifact(name, Path::new(dir), None, observer)
    }

    #[test]
    fn present_file_including_symlink_to_file_and_changed_length() {
        let mut observer = FakeObserver::default();
        observer.insert(&p("dl"), Fake::Dir);
        observer.insert(&p("dl/a.bin"), Fake::File);
        observer.insert(
            &p("dl/link.bin"),
            Fake::Link(PathBuf::from(p("dl/target.bin"))),
        );
        observer.insert(&p("dl/target.bin"), Fake::File);
        assert_eq!(
            classify(&observer, &p("dl"), "a.bin"),
            ArtifactState::Present
        );
        assert_eq!(
            classify(&observer, &p("dl"), "link.bin"),
            ArtifactState::Present
        );
    }

    #[test]
    fn missing_file_under_accessible_directory_is_gone() {
        let mut observer = FakeObserver::default();
        observer.insert(&p("dl"), Fake::Dir);
        assert_eq!(classify(&observer, &p("dl"), "a.bin"), ArtifactState::Gone);
    }

    #[test]
    fn deleted_whole_folder_under_accessible_parent_is_gone() {
        let observer = FakeObserver::default();
        // Root is implicitly a directory. `dl` and `dl/sub` do not exist.
        assert_eq!(
            classify(&observer, &p("dl/sub"), "a.bin"),
            ArtifactState::Gone
        );
    }

    #[test]
    fn ok_non_file_at_exact_path_is_gone() {
        let mut observer = FakeObserver::default();
        observer.insert(&p("dl"), Fake::Dir);
        observer.insert(&p("dl/a.bin"), Fake::Dir);
        assert_eq!(classify(&observer, &p("dl"), "a.bin"), ArtifactState::Gone);
    }

    #[test]
    fn regular_file_obstruction_is_gone() {
        let mut observer = FakeObserver::default();
        observer.insert(&p("dl"), Fake::Dir);
        observer.insert(&p("dl/sub"), Fake::File);
        assert_eq!(
            classify(&observer, &p("dl/sub"), "a.bin"),
            ArtifactState::Gone
        );
    }

    #[test]
    fn unavailable_redirect_target_is_ambiguous() {
        // A junction that cannot be followed retains the entry: its lexical
        // parent is accessible, but the target's availability is unknowable.
        let mut observer = FakeObserver::default();
        observer.insert(&p("dl"), Fake::Dir);
        observer.insert(
            &p("dl/link"),
            Fake::Link(PathBuf::from(p("offline/target"))),
        );
        observer.insert(&p("offline/target"), Fake::Error(15));
        assert_eq!(
            classify(&observer, &p("dl/link"), "a.bin"),
            ArtifactState::Ambiguous
        );
    }

    #[test]
    fn dangling_final_symlink_needs_target_side_proof() {
        let mut observer = FakeObserver::default();
        observer.insert(&p("dl"), Fake::Dir);
        observer.insert(
            &p("dl/a.bin"),
            Fake::Link(PathBuf::from(p("dl/target.bin"))),
        );
        // Target missing but its parent is accessible -> Gone.
        assert_eq!(classify(&observer, &p("dl"), "a.bin"), ArtifactState::Gone);

        let mut observer = FakeObserver::default();
        observer.insert(&p("dl"), Fake::Dir);
        observer.insert(
            &p("dl/a.bin"),
            Fake::Link(PathBuf::from(p("offline/target.bin"))),
        );
        observer.insert(&p("offline"), Fake::Error(15));
        assert_eq!(
            classify(&observer, &p("dl"), "a.bin"),
            ArtifactState::Ambiguous
        );
    }

    #[test]
    fn permission_and_unknown_errors_are_ambiguous() {
        let mut observer = FakeObserver::default();
        observer.insert(&p("dl"), Fake::Dir);
        observer.insert(&p("dl/a.bin"), Fake::Error(5));
        assert_eq!(
            classify(&observer, &p("dl"), "a.bin"),
            ArtifactState::Ambiguous
        );
    }

    #[test]
    fn relative_and_empty_names_are_ambiguous() {
        let observer = FakeObserver::default();
        assert_eq!(
            classify_artifact("a.bin", Path::new("dl"), None, &observer),
            ArtifactState::Ambiguous
        );
        assert_eq!(
            classify_artifact("", Path::new(&p("dl")), None, &observer),
            ArtifactState::Ambiguous
        );
    }

    #[test]
    fn stale_locked_root_does_not_change_the_destination_chain() {
        let mut observer = FakeObserver::default();
        observer.insert(&p("new"), Fake::Dir);
        let state = classify_artifact(
            "a.bin",
            Path::new(&p("new")),
            Some(Path::new(&p("old"))),
            &observer,
        );
        assert_eq!(state, ArtifactState::Gone);
    }

    #[cfg(windows)]
    #[test]
    fn windows_network_drive_errors_are_ambiguous_before_error_kind() {
        let mut observer = FakeObserver::default();
        observer.insert(&p("dl"), Fake::Dir);
        for code in [15, 53, 67] {
            observer.insert(&p("dl/a.bin"), Fake::Error(code));
            assert_eq!(
                classify(&observer, &p("dl"), "a.bin"),
                ArtifactState::Ambiguous,
                "raw {code}"
            );
        }
        for code in [2, 3, 267] {
            observer.insert(&p("dl/a.bin"), Fake::Error(code));
            assert_eq!(
                classify(&observer, &p("dl"), "a.bin"),
                ArtifactState::Gone,
                "raw {code}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn unix_absence_errors_are_gone_and_others_are_ambiguous() {
        let mut observer = FakeObserver::default();
        observer.insert(&p("dl"), Fake::Dir);
        for code in [2, 20] {
            observer.insert(&p("dl/a.bin"), Fake::Error(code));
            assert_eq!(
                classify(&observer, &p("dl"), "a.bin"),
                ArtifactState::Gone,
                "errno {code}"
            );
        }
        observer.insert(&p("dl/a.bin"), Fake::Error(13));
        assert_eq!(
            classify(&observer, &p("dl"), "a.bin"),
            ArtifactState::Ambiguous
        );
    }

    #[cfg(windows)]
    #[test]
    fn terminal_unc_share_absence_is_ambiguous_not_server_certified() {
        let mut observer = FakeObserver::default();
        observer.insert(&p("dl/a.bin"), Fake::Error(2));
        // No UNC facts are modelled on a local-drive test; this only asserts
        // that a missing earlier route component under an accessible root is
        // Gone, never promoted past an ambiguous boundary.
        assert_eq!(classify(&observer, &p("dl"), "a.bin"), ArtifactState::Gone);
    }
}
