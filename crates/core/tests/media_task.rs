//! A playlist address becomes one playable file, and a pause, a restart or an
//! expired link never costs the pieces already on disk.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use usagi::media::MediaChoice;
use usagi::store::TaskState;
use usagi::{AddRequest, Engine, EngineBuilder, Paths, Settings, TaskSnapshot};

type Headers = HashMap<String, String>;

#[derive(Default)]
struct Shared {
    /// Path without query, headers in lower case.
    seen: Vec<(String, Headers)>,
    /// Current value of `?sig=`; a part with an older one is refused.
    signature: u32,
    /// Parts served before the signature changes.
    expire_after: Option<u32>,
    /// Answer 503 for paths containing this.
    broken: Option<&'static str>,
    no_ranges: bool,
}

struct Origin {
    port: u16,
    shared: Mutex<Shared>,
}

fn fixture(name: &str) -> Option<Vec<u8>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/media");
    std::fs::read(root.join("stream").join(name))
        .or_else(|_| std::fs::read(root.join(name)))
        .ok()
}

fn long_file() -> Vec<u8> {
    let mut data = vec![0x1a, 0x45, 0xdf, 0xa3];
    data.extend((0..20_000_000_u32).map(|i| (i % 251) as u8));
    data
}

impl Origin {
    fn start() -> Arc<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = Arc::new(Self {
            port: listener.local_addr().unwrap().port(),
            shared: Mutex::default(),
        });
        let shared = origin.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let origin = shared.clone();
                std::thread::spawn(move || {
                    let _ = origin.serve(stream);
                });
            }
        });
        origin
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    fn count(&self, name: &str) -> usize {
        let shared = self.shared.lock().unwrap();
        shared
            .seen
            .iter()
            .filter(|(p, _)| p.ends_with(name))
            .count()
    }

    fn body(&self, path: &str, query: &str) -> Result<Vec<u8>, &'static str> {
        let name = path.rsplit('/').next().unwrap();
        let mut shared = self.shared.lock().unwrap();
        if shared.broken.is_some_and(|broken| path.contains(broken)) {
            return Err("503 Service Unavailable");
        }
        if path.starts_with("/signed/") && name.ends_with(".ts") {
            if query != format!("sig={}", shared.signature) {
                return Err("403 Forbidden");
            }
            if let Some(left) = &mut shared.expire_after {
                *left -= 1;
                if *left == 0 {
                    shared.expire_after = None;
                    shared.signature += 1;
                }
            }
        }
        let text = |s: String| Ok(s.into_bytes());
        let playlist = String::from_utf8(fixture("ts.m3u8").unwrap()).unwrap();
        match path {
            "/signed/film.m3u8" => {
                text(playlist.replace(".ts\n", &format!(".ts?sig={}\n", shared.signature)))
            }
            "/live.m3u8" => text(playlist.replace("#EXT-X-ENDLIST\n", "")),
            "/songs.m3u8" => text("#EXTM3U\n#EXTINF:3,Song\na.mp3\n".into()),
            "/long.mpd" => text(
                r#"<MPD mediaPresentationDuration="PT9S"><Period><AdaptationSet mimeType="video/webm"><Representation id="1"><BaseURL>long.webm</BaseURL></Representation></AdaptationSet></Period></MPD>"#
                    .into(),
            ),
            "/long.webm" => Ok(long_file()),
            // The same server under another name is another origin.
            "/apart.m3u8" => text(playlist.replace(
                "\nts",
                &format!("\nhttp://localhost:{}/ts", self.port),
            )),
            _ => fixture(name).ok_or("404 Not Found"),
        }
    }

    fn serve(&self, stream: TcpStream) -> std::io::Result<()> {
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut out = stream;
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let mut words = line.split_whitespace();
        let head = words.next() == Some("HEAD");
        let target = words.next().unwrap_or("/").to_string();
        let (path, query) = target.split_once('?').unwrap_or((&target, ""));
        let mut headers = Headers::new();
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header)? <= 2 {
                break;
            }
            if let Some((name, value)) = header.trim().split_once(": ") {
                headers.insert(name.to_ascii_lowercase(), value.to_string());
            }
        }
        let range = headers.get("range").cloned();
        if !head {
            let mut shared = self.shared.lock().unwrap();
            shared.seen.push((path.to_string(), headers));
        }
        let no_ranges = self.shared.lock().unwrap().no_ranges;
        let body = match self.body(path, query) {
            Ok(body) => body,
            Err(status) => {
                return write!(
                    out,
                    "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
            }
        };
        let range = range.filter(|_| !no_ranges).map(|range| {
            let (from, to) = range.trim_start_matches("bytes=").split_once('-').unwrap();
            let last = body.len() - 1;
            (from.parse().unwrap(), to.parse().unwrap_or(last).min(last))
        });
        match range {
            Some((from, to)) => write!(
                out,
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{to}/{}\r\n",
                body.len()
            )?,
            None => write!(out, "HTTP/1.1 200 OK\r\n")?,
        }
        if !no_ranges {
            write!(out, "Accept-Ranges: bytes\r\n")?;
        }
        let (from, to) = range.unwrap_or((0, body.len() - 1));
        let body = &body[from..=to];
        write!(
            out,
            "Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )?;
        if !head {
            out.write_all(body)?;
        }
        Ok(())
    }
}

fn engine(root: &Path, workers: u32) -> Engine {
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
            segments_per_task: workers,
            max_retries: 1,
            auto_retry: false,
            default_download_dir: root.join("downloads").to_string_lossy().into(),
            ..Settings::default()
        })
        .build()
        .unwrap()
}

fn wait(e: &Engine, id: u64, done: impl Fn(&TaskSnapshot) -> bool) -> TaskSnapshot {
    let started = Instant::now();
    loop {
        let task = e.task(id).unwrap();
        if done(&task) {
            return task;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "{task:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn finished(e: &Engine, id: u64) -> TaskSnapshot {
    let ended = |t: &TaskSnapshot| matches!(t.state, TaskState::Completed | TaskState::Failed);
    let task = wait(e, id, ended);
    assert_eq!(task.state, TaskState::Completed, "{:?}", task.error);
    task
}

fn failure(e: &Engine, request: AddRequest) -> String {
    let id = e.add(request).unwrap();
    wait(e, id, |t| t.state == TaskState::Failed).error.unwrap()
}

/// Everything under `dir`, folders included.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            all.extend(files(&path));
        }
        all.push(path);
    }
    all
}

fn is_leftover(path: &PathBuf) -> bool {
    path.to_string_lossy().contains(".part")
}

fn wait_until(done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn assert_mp4(task: &TaskSnapshot, name: &str) -> Vec<u8> {
    let path = Path::new(&task.final_path);
    assert_eq!(path.file_name().unwrap(), name);
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(&bytes[4..8], b"ftyp");
    assert_eq!(task.total_size, Some(bytes.len() as u64));
    assert_eq!(task.received, bytes.len() as u64);
    bytes
}

fn has(bytes: &[u8], mark: &[u8]) -> bool {
    bytes.windows(mark.len()).any(|window| window == mark)
}

#[test]
fn playlists_become_one_file() {
    let dir = tempfile::tempdir().unwrap();
    let origin = Origin::start();
    let e = engine(dir.path(), 4);

    let id = e
        .add(AddRequest::new(origin.url("/My%20Film/ts.m3u8")))
        .unwrap();
    let film = assert_mp4(&finished(&e, id), "ts.mp4");
    assert!(has(&film, b"avc1") && has(&film, b"mp4a"));

    let id = e
        .add(AddRequest::new(origin.url("/Talk/dash.mpd")).filename("dash.mpd"))
        .unwrap();
    let talk = assert_mp4(&finished(&e, id), "Talk.mp4");
    assert!(has(&talk, b"avc1") && has(&talk, b"mp4a"));

    let mut request = AddRequest::new(origin.url("/ts.m3u8")).filename("Song no. 1.m3u8");
    request.media = Some(MediaChoice::Audio);
    let id = e.add(request).unwrap();
    let song = assert_mp4(&finished(&e, id), "Song no. 1.m4a");
    assert!(!has(&song, b"avc1") && has(&song, b"mp4a"));

    wait_until(|| !files(&dir.path().join("downloads")).iter().any(is_leftover));
}

#[test]
fn what_cannot_be_downloaded_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let origin = Origin::start();
    let e = engine(dir.path(), 2);
    let why = failure(&e, AddRequest::new(origin.url("/live.m3u8")));
    assert!(why.contains("live stream"), "{why}");
    let why = failure(&e, AddRequest::new(origin.url("/hls-drm.m3u8")));
    assert!(why.contains("DRM"), "{why}");
    let why = failure(&e, AddRequest::new(origin.url("/gone/none.m3u8")));
    assert!(why.contains("404"), "{why}");
    // A list of songs is a file like any other.
    let id = e.add(AddRequest::new(origin.url("/songs.m3u8"))).unwrap();
    let task = finished(&e, id);
    assert!(task.final_path.ends_with("songs.m3u8"));
    assert!(std::fs::read(&task.final_path)
        .unwrap()
        .starts_with(b"#EXTM3U"));
}

#[test]
fn expired_parts_get_new_addresses() {
    let dir = tempfile::tempdir().unwrap();
    let origin = Origin::start();
    // The look at the format takes one, the first part another.
    origin.shared.lock().unwrap().expire_after = Some(2);
    let e = engine(dir.path(), 1);
    let id = e
        .add(AddRequest::new(origin.url("/signed/film.m3u8")))
        .unwrap();
    assert_mp4(&finished(&e, id), "film.mp4");
    assert_eq!(origin.count("film.m3u8"), 2);
    // Refused once, then fetched with the new signature.
    assert_eq!(origin.count("ts1.ts"), 2);
    assert_eq!(origin.count("ts0.ts"), 2);
}

#[test]
fn a_restart_keeps_finished_parts() {
    let dir = tempfile::tempdir().unwrap();
    let origin = Origin::start();
    origin.shared.lock().unwrap().broken = Some("ts2.ts");
    let id = {
        let e = engine(dir.path(), 1);
        let id = e.add(AddRequest::new(origin.url("/ts.m3u8"))).unwrap();
        let task = wait(&e, id, |t| t.state == TaskState::Failed);
        assert_eq!(task.received, 7144 + 6580);
        e.shutdown();
        id
    };
    origin.shared.lock().unwrap().broken = None;
    let e = engine(dir.path(), 1);
    assert_eq!(e.task(id).unwrap().received, 7144 + 6580);
    e.retry(id).unwrap();
    let task = wait(&e, id, |t| t.state == TaskState::Completed);
    assert_mp4(&task, "ts.mp4");
    // One look and one download.
    assert_eq!(origin.count("ts0.ts"), 2);
    assert_eq!(origin.count("ts1.ts"), 1);
}

#[test]
fn removing_a_stream_removes_its_parts() {
    let dir = tempfile::tempdir().unwrap();
    let origin = Origin::start();
    origin.shared.lock().unwrap().broken = Some("ts2.ts");
    let e = engine(dir.path(), 1);
    let id = e.add(AddRequest::new(origin.url("/ts.m3u8"))).unwrap();
    wait(&e, id, |t| t.state == TaskState::Failed);
    let downloads = dir.path().join("downloads");
    assert!(files(&downloads).iter().any(is_leftover));
    e.remove(id, true).unwrap();
    wait_until(|| !files(&downloads).iter().any(is_leftover));
}

#[test]
fn one_long_file_is_fetched_in_ranges() {
    for no_ranges in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let origin = Origin::start();
        origin.shared.lock().unwrap().no_ranges = no_ranges;
        let e = engine(dir.path(), 4);
        let id = e.add(AddRequest::new(origin.url("/long.mpd"))).unwrap();
        let task = finished(&e, id);
        assert!(
            task.final_path.ends_with("long.webm"),
            "{}",
            task.final_path
        );
        assert!(std::fs::read(&task.final_path).unwrap() == long_file());
    }
}

#[test]
fn another_host_learns_the_page_origin_only() {
    let dir = tempfile::tempdir().unwrap();
    let origin = Origin::start();
    let e = engine(dir.path(), 1);
    let mut request = AddRequest::new(origin.url("/apart.m3u8"));
    request.referer = Some("https://site.example/watch?private=1".into());
    let id = e.add(request).unwrap();
    finished(&e, id);
    let shared = origin.shared.lock().unwrap();
    for (path, headers) in &shared.seen {
        let referer = headers.get("referer").map(String::as_str);
        if path.ends_with(".ts") {
            assert_eq!(referer, Some("https://site.example/"));
            assert_eq!(headers["origin"], "https://site.example");
        } else {
            assert_eq!(referer, Some("https://site.example/watch?private=1"));
        }
    }
}
