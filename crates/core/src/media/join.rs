//! Make one file out of the pieces of a stream.

use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use super::mp4::{self, Track, TrackKind};
use super::resolve::join_subtitles;
use super::{ts, MediaError, MediaResult, MediaRole};

/// How much of a piece [`recognize`] wants to see.
pub(crate) const HEAD_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    /// MP4 fragments, or one whole MP4.
    Mp4,
    /// Transport stream or raw AAC that can become an MP4.
    Ts,
    /// Pieces that only make sense one after another, with their file ending.
    Plain(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Kind {
    pub format: Format,
    pub picture: bool,
}

/// What the first piece of a stream is.
pub(crate) fn recognize(head: &[u8]) -> MediaResult<Kind> {
    let has = |mark: &[u8]| head.windows(mark.len()).any(|window| window == mark);
    let kind = |format, picture| Ok(Kind { format, picture });
    if matches!(
        head.get(4..8),
        Some(b"ftyp" | b"styp" | b"moov" | b"moof" | b"sidx" | b"free")
    ) {
        if has(b"encv") || has(b"enca") {
            return Err(MediaError::DrmProtected("encrypted samples".into()));
        }
        // Sound alone only when the index is there to say so.
        return kind(Format::Mp4, has(b"vide") || !has(b"soun"));
    }
    if let Some(picture) = ts::has_picture(head) {
        return kind(Format::Ts, picture);
    }
    if head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        return kind(Format::Plain("webm"), true);
    }
    if head.first() == Some(&0x47) {
        return kind(Format::Plain("ts"), true);
    }
    if head.starts_with(b"ID3") || matches!(head, [0xff, second, ..] if second & 0xe0 == 0xe0) {
        return kind(Format::Plain("mp3"), false);
    }
    Err(MediaError::Unsupported("unknown stream format".into()))
}

/// The file ending for these streams, or why they cannot become one file.
pub(crate) fn ending(kinds: &[Kind], sound_only: bool) -> MediaResult<&'static str> {
    match kinds {
        [Kind {
            format: Format::Plain(ending),
            picture,
        }] => {
            if sound_only && *picture {
                return Err(MediaError::Unsupported(
                    "taking the sound out of this stream format".into(),
                ));
            }
            Ok(ending)
        }
        kinds if kinds.iter().any(|k| matches!(k.format, Format::Plain(_))) => Err(
            MediaError::Unsupported("joining sound and picture of this stream format".into()),
        ),
        kinds if sound_only || !kinds.iter().any(|kind| kind.picture) => Ok("m4a"),
        _ => Ok("mp4"),
    }
}

/// One downloaded file of a stream.
#[derive(Clone, Debug)]
pub(crate) struct Piece {
    pub path: PathBuf,
    pub init: bool,
    pub restart: bool,
}

/// Write `sources` into `out` and return its length. `scratch` is a folder
/// for working files.
pub(crate) fn join(
    sources: &[(MediaRole, Vec<Piece>)],
    sound_only: bool,
    scratch: &Path,
    out: &mut File,
    stop: &dyn Fn() -> bool,
) -> io::Result<u64> {
    if let [(MediaRole::Subtitle, pieces)] = sources {
        let pieces = pieces
            .iter()
            .map(|piece| Ok(String::from_utf8_lossy(&fs::read(&piece.path)?).into_owned()))
            .collect::<io::Result<Vec<_>>>()?;
        // One file needs no change; `join_subtitles` only knows WebVTT.
        let text = match &pieces[..] {
            [whole] => whole.clone(),
            pieces => join_subtitles(pieces),
        };
        out.set_len(0)?;
        out.seek(SeekFrom::Start(0))?;
        out.write_all(text.as_bytes())?;
        return Ok(text.len() as u64);
    }
    let apart = sources.iter().any(|(role, _)| *role == MediaRole::Audio);
    let mut tracks = Vec::new();
    for (index, (role, pieces)) in sources.iter().enumerate() {
        let mut head = Vec::new();
        for piece in pieces {
            File::open(&piece.path)?
                .take(HEAD_BYTES as u64)
                .read_to_end(&mut head)?;
            if !head.is_empty() {
                break;
            }
        }
        let kind = recognize(&head).map_err(io::Error::other)?;
        let sound = sound_only || *role == MediaRole::Audio;
        let found = match kind.format {
            Format::Plain(_) => return append(pieces, out, stop),
            Format::Ts => {
                let mut demuxer = ts::Demuxer::new(&scratch.join(format!("{index}.es")))?;
                for piece in pieces {
                    if stop() {
                        return Err(io::ErrorKind::Interrupted.into());
                    }
                    if fs::metadata(&piece.path)?.len() > 0 {
                        demuxer.piece(&piece.path, piece.restart)?;
                    }
                }
                demuxer.finish(!sound)?
            }
            Format::Mp4 => match fragments(pieces) {
                // Not fragments but one ordinary MP4: nothing to do.
                Err(_) if sources.len() == 1 && pieces.len() == 1 && !sound_only => {
                    return append(pieces, out, stop)
                }
                found => found?,
            },
        };
        tracks.extend(found.into_iter().filter(|track| {
            let is_sound = track.kind == TrackKind::Audio;
            if sound {
                is_sound
            } else {
                !(apart && is_sound)
            }
        }));
    }
    if tracks.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the stream has no sound of its own",
        ));
    }
    mp4::write(&tracks, out, stop)
}

/// Read MP4 pieces, starting over at every new clock or format.
fn fragments(pieces: &[Piece]) -> io::Result<Vec<Track>> {
    let mut groups: Vec<Vec<PathBuf>> = Vec::new();
    let mut init: Option<&Piece> = None;
    let mut fresh = true;
    for piece in pieces {
        if piece.init {
            init = Some(piece);
            fresh = true;
            continue;
        }
        if fresh || piece.restart {
            groups.push(init.iter().map(|init| init.path.clone()).collect());
            fresh = false;
        }
        groups
            .last_mut()
            .expect("pushed above")
            .push(piece.path.clone());
    }
    let mut all: Vec<Track> = Vec::new();
    for files in groups {
        let next = mp4::read_fragments(&files)?;
        if all.is_empty() {
            all = next;
        } else {
            mp4::follow(&mut all, next)?;
        }
    }
    Ok(all)
}

fn append(pieces: &[Piece], out: &mut File, stop: &dyn Fn() -> bool) -> io::Result<u64> {
    out.set_len(0)?;
    out.seek(SeekFrom::Start(0))?;
    let mut writer = BufWriter::with_capacity(1 << 20, out);
    let mut buffer = vec![0; 1 << 20];
    let mut total = 0;
    for piece in pieces {
        let mut file = File::open(&piece.path)?;
        loop {
            if stop() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let read = file.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            writer.write_all(&buffer[..read])?;
            total += read as u64;
        }
    }
    writer.flush()?;
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces(names: &[&str]) -> Vec<Piece> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/media/stream");
        names
            .iter()
            .map(|name| Piece {
                path: root.join(name.trim_start_matches('!')),
                init: name.starts_with('i'),
                restart: name.starts_with('!'),
            })
            .collect()
    }

    fn joined(sources: &[(MediaRole, Vec<Piece>)], sound_only: bool) -> Vec<Track> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out");
        let mut out = File::create(&path).unwrap();
        let length = join(sources, sound_only, dir.path(), &mut out, &|| false).unwrap();
        let bytes = fs::read(&path).unwrap();
        assert_eq!(bytes.len() as u64, length);
        assert_eq!(&bytes[4..8], b"ftyp");
        mp4::read_index(&path).unwrap()
    }

    /// Samples and seconds of each track.
    fn shape(tracks: &[Track]) -> Vec<(bool, usize, f64)> {
        tracks
            .iter()
            .map(|t| {
                let ticks: u32 = t.samples.iter().map(|s| s.duration).sum();
                let secs = f64::from(ticks) / f64::from(t.timescale);
                (
                    t.kind == TrackKind::Audio,
                    t.samples.len(),
                    (secs * 10.0).round() / 10.0,
                )
            })
            .collect()
    }

    const VIDEO: [&str; 4] = ["i0.mp4", "d0-1.m4s", "d0-2.m4s", "d0-3.m4s"];
    const AUDIO: [&str; 5] = ["i1.mp4", "d1-1.m4s", "d1-2.m4s", "d1-3.m4s", "d1-4.m4s"];

    #[test]
    fn transport_pieces_become_an_mp4() {
        let source = pieces(&["ts0.ts", "ts1.ts", "ts2.ts"]);
        let tracks = joined(&[(MediaRole::Video, source.clone())], false);
        assert_eq!(shape(&tracks), [(false, 30, 3.0), (true, 66, 3.1)]);
        assert_eq!(
            tracks[0].kind,
            TrackKind::Video {
                width: 96,
                height: 54
            }
        );
        let sound = joined(&[(MediaRole::Video, source)], true);
        assert_eq!(shape(&sound), [(true, 66, 3.1)]);
    }

    #[test]
    fn a_restarted_clock_goes_on_after_the_pieces_before() {
        let source = pieces(&["ts0.ts", "ts1.ts", "!ts0.ts", "ts1.ts"]);
        let tracks = joined(&[(MediaRole::Video, source)], false);
        let shape = shape(&tracks);
        assert!((3.9..=4.3).contains(&shape[0].2), "{shape:?}");
        assert!((3.9..=4.3).contains(&shape[1].2), "{shape:?}");
    }

    #[test]
    fn separate_sound_and_picture_are_joined() {
        let sources = [
            (MediaRole::Video, pieces(&VIDEO)),
            (MediaRole::Audio, pieces(&AUDIO)),
        ];
        let tracks = joined(&sources, false);
        assert_eq!(shape(&tracks), [(false, 30, 3.0), (true, 66, 3.0)]);
    }

    #[test]
    fn mp4_groups_follow_each_other() {
        let mut names = VIDEO.to_vec();
        names.extend(["i0.mp4", "!d0-1.m4s"]);
        let tracks = joined(&[(MediaRole::Video, pieces(&names))], false);
        assert_eq!(shape(&tracks), [(false, 40, 4.0)]);
        let mixed = pieces(&["i0.mp4", "d0-1.m4s", "i1.mp4", "!d1-1.m4s"]);
        assert!(fragments(&mixed).is_err());
    }

    #[test]
    fn formats_are_told_from_their_first_bytes() {
        let head = |name: &str| fs::read(&pieces(&[name])[0].path).unwrap();
        let kind = |head: &[u8]| recognize(head).unwrap();
        let ts = kind(&head("ts0.ts"));
        assert_eq!((ts.format, ts.picture), (Format::Ts, true));
        let sound = kind(&head("i1.mp4"));
        assert_eq!((sound.format, sound.picture), (Format::Mp4, false));
        assert_eq!(ending(&[ts], false).unwrap(), "mp4");
        assert_eq!(ending(&[ts], true).unwrap(), "m4a");
        assert_eq!(ending(&[sound], false).unwrap(), "m4a");
        let webm = kind(&[0x1a, 0x45, 0xdf, 0xa3, 0]);
        assert_eq!(ending(&[webm], false).unwrap(), "webm");
        assert!(ending(&[webm, webm], false).is_err());
        let locked = [&head("i0.mp4")[..], b"encv"].concat();
        assert!(matches!(
            recognize(&locked),
            Err(MediaError::DrmProtected(_))
        ));
        assert!(recognize(b"<!doctype html>").is_err());
    }
}
