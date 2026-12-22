//! Join downloaded media pieces into one ordinary MP4 without re-encoding.
//!
//! Streams arrive as many fragments, often with sound and picture apart.
//! [`read_fragments`] indexes the samples of fragmented MP4 pieces and
//! [`write`] lays any set of tracks out as a plain MP4 with one index, which
//! every player can seek in.

use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;

/// A `moov` or `moof` larger than this is a broken file, not an index.
const MAX_INDEX_BYTES: u64 = 256 * 1024 * 1024;
const MOVIE_TIMESCALE: u64 = 1000;

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sample {
    /// Index into [`Track::files`].
    pub file: u32,
    pub offset: u64,
    pub size: u32,
    /// Ticks until the next sample.
    pub duration: u32,
    /// Presentation time minus decode time.
    pub shift: i32,
    /// A player can start here.
    pub sync: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrackKind {
    Video { width: u16, height: u16 },
    Audio,
}

#[derive(Debug, Clone)]
pub(crate) struct Track {
    pub kind: TrackKind,
    /// Ticks per second.
    pub timescale: u32,
    pub language: u16,
    /// The one sample entry (`avc1`, `mp4a`, ...), box header included.
    pub entry: Vec<u8>,
    /// Decode time of the first sample, in ticks.
    pub start: i64,
    /// Ticks to skip at the beginning, such as an AAC encoder's lead-in.
    pub skip: i64,
    pub files: Vec<PathBuf>,
    pub samples: Vec<Sample>,
}

impl Track {
    fn ticks(&self) -> u64 {
        self.samples.iter().map(|s| u64::from(s.duration)).sum()
    }

    /// Ticks a player shows: up to the end of the last picture on screen.
    fn shown(&self) -> u64 {
        let mut clock = 0;
        let mut end = 0;
        for sample in &self.samples {
            clock += i64::from(sample.duration);
            end = end.max(clock + i64::from(sample.shift));
        }
        (end - self.skip).max(0) as u64
    }
}

// ---------------------------------------------------------------------------
// reading
// ---------------------------------------------------------------------------

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        if n > self.0.len() {
            return Err(bad("a media box ends early"));
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }

    fn uint(&mut self, n: usize) -> io::Result<u64> {
        Ok(self
            .take(n)?
            .iter()
            .fold(0, |value, byte| value << 8 | u64::from(*byte)))
    }

    fn u32(&mut self) -> io::Result<u32> {
        Ok(self.uint(4)? as u32)
    }

    /// Version and flags of a full box.
    fn version(&mut self) -> io::Result<(u8, u32)> {
        let value = self.u32()?;
        Ok(((value >> 24) as u8, value & 0x00ff_ffff))
    }

    /// Next child box as `(type, body)`.
    fn child(&mut self) -> io::Result<Option<([u8; 4], &'a [u8])>> {
        if self.0.len() < 8 {
            return Ok(None);
        }
        let size = self.uint(4)? as usize;
        let kind = self.take(4)?.try_into().expect("four bytes");
        let body = match size {
            0 => self.0.len(),
            1 => (self.uint(8)? as usize)
                .checked_sub(16)
                .ok_or_else(|| bad("a media box is too small"))?,
            _ => size
                .checked_sub(8)
                .ok_or_else(|| bad("a media box is too small"))?,
        };
        Ok(Some((kind, self.take(body)?)))
    }
}

fn find<'a>(body: &'a [u8], path: &[&[u8; 4]]) -> io::Result<Option<&'a [u8]>> {
    let Some((first, rest)) = path.split_first() else {
        return Ok(Some(body));
    };
    let mut bytes = Bytes(body);
    while let Some((kind, child)) = bytes.child()? {
        if kind == **first {
            return find(child, rest);
        }
    }
    Ok(None)
}

fn need<'a>(body: &'a [u8], path: &[&[u8; 4]]) -> io::Result<&'a [u8]> {
    find(body, path)?.ok_or_else(|| bad("the media index is incomplete"))
}

/// What a fragment leaves unsaid about its samples.
#[derive(Debug, Clone, Copy, Default)]
struct Defaults {
    duration: u32,
    size: u32,
    flags: u32,
}

struct Reading {
    id: u32,
    defaults: Defaults,
    /// Decode time after the last sample read.
    clock: i64,
    track: Track,
}

const NOT_SYNC: u32 = 0x0001_0000;

/// Index the samples of `files`: an initialization piece, then fragments, or
/// whole fragmented files.
pub(crate) fn read_fragments(files: &[PathBuf]) -> io::Result<Vec<Track>> {
    let mut tracks: Vec<Reading> = Vec::new();
    for (index, path) in files.iter().enumerate() {
        let mut file = File::open(path)?;
        let length = file.metadata()?.len();
        let mut at = 0;
        while at + 8 <= length {
            file.seek(SeekFrom::Start(at))?;
            let mut header = [0; 16];
            file.read_exact(&mut header[..8])?;
            let mut size = u64::from(u32::from_be_bytes(header[..4].try_into().expect("four")));
            let mut head = 8;
            if size == 1 {
                file.read_exact(&mut header[8..])?;
                size = u64::from_be_bytes(header[8..].try_into().expect("eight"));
                head = 16;
            } else if size == 0 {
                size = length - at;
            }
            if size < head || at.checked_add(size).is_none_or(|end| end > length) {
                return Err(bad("a media piece is cut short"));
            }
            let kind = &header[4..8];
            if kind == b"moov" || kind == b"moof" {
                if size > MAX_INDEX_BYTES {
                    return Err(bad("a media index is too large"));
                }
                let mut body = vec![0; (size - head) as usize];
                file.read_exact(&mut body)?;
                if kind == b"moof" {
                    read_moof(&body, at, index as u32, &mut tracks)?;
                } else if tracks.is_empty() {
                    tracks = read_moov(&body, files)?;
                }
            }
            at += size;
        }
    }
    let tracks: Vec<Track> = tracks
        .into_iter()
        .map(|reading| reading.track)
        .filter(|track| !track.samples.is_empty())
        .collect();
    if tracks.is_empty() {
        return Err(bad("no sound or picture in the media pieces"));
    }
    Ok(tracks)
}

fn read_moov(moov: &[u8], files: &[PathBuf]) -> io::Result<Vec<Reading>> {
    let mut defaults = Vec::new();
    if let Some(mvex) = find(moov, &[b"mvex"])? {
        let mut bytes = Bytes(mvex);
        while let Some((kind, body)) = bytes.child()? {
            if &kind == b"trex" {
                let mut b = Bytes(body);
                b.version()?;
                let id = b.u32()?;
                b.u32()?;
                let value = Defaults {
                    duration: b.u32()?,
                    size: b.u32()?,
                    flags: b.u32()?,
                };
                defaults.push((id, value));
            }
        }
    }
    let mut tracks = Vec::new();
    let mut bytes = Bytes(moov);
    while let Some((kind, trak)) = bytes.child()? {
        if &kind != b"trak" {
            continue;
        }
        let mut tkhd = Bytes(need(trak, &[b"tkhd"])?);
        let wide = tkhd.version()?.0 == 1;
        tkhd.take(if wide { 16 } else { 8 })?;
        let id = tkhd.u32()?;
        tkhd.take(if wide { 12 } else { 8 } + 52)?;
        let (width, height) = (tkhd.u32()? >> 16, tkhd.u32()? >> 16);

        let mut mdhd = Bytes(need(trak, &[b"mdia", b"mdhd"])?);
        let wide = mdhd.version()?.0 == 1;
        mdhd.take(if wide { 16 } else { 8 })?;
        let timescale = mdhd.u32()?.max(1);
        mdhd.take(if wide { 8 } else { 4 })?;
        let language = mdhd.uint(2)? as u16;

        let mut hdlr = Bytes(need(trak, &[b"mdia", b"hdlr"])?);
        hdlr.take(8)?;
        let kind = match hdlr.take(4)? {
            b"vide" => TrackKind::Video {
                width: width as u16,
                height: height as u16,
            },
            b"soun" => TrackKind::Audio,
            _ => continue,
        };

        let mut stsd = Bytes(need(trak, &[b"mdia", b"minf", b"stbl", b"stsd"])?);
        stsd.take(8)?;
        let all = stsd.0;
        let (name, body) = stsd
            .child()?
            .ok_or_else(|| bad("the media index names no format"))?;
        if matches!(&name, b"encv" | b"enca") {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "protected media",
            ));
        }
        let entry = all[..body.len() + 8].to_vec();

        let mut skip = 0;
        if let Some(elst) = find(trak, &[b"edts", b"elst"])? {
            let mut b = Bytes(elst);
            let wide = b.version()?.0 == 1;
            for _ in 0..b.u32()? {
                b.take(if wide { 8 } else { 4 })?;
                let time = if wide {
                    b.uint(8)? as i64
                } else {
                    i64::from(b.u32()? as i32)
                };
                b.take(4)?;
                if time >= 0 {
                    skip = time;
                    break;
                }
            }
        }
        tracks.push(Reading {
            id,
            defaults: defaults
                .iter()
                .find(|(trex, _)| *trex == id)
                .map(|(_, value)| *value)
                .unwrap_or_default(),
            clock: 0,
            track: Track {
                kind,
                timescale,
                language,
                entry,
                start: 0,
                skip,
                files: files.to_vec(),
                samples: Vec::new(),
            },
        });
    }
    Ok(tracks)
}

fn read_moof(moof: &[u8], moof_at: u64, file: u32, tracks: &mut [Reading]) -> io::Result<()> {
    let mut bytes = Bytes(moof);
    // Data of a track fragment without its own base follows the previous one.
    let mut following = moof_at;
    while let Some((kind, traf)) = bytes.child()? {
        if &kind != b"traf" {
            continue;
        }
        let mut b = Bytes(need(traf, &[b"tfhd"])?);
        let (_, flags) = b.version()?;
        let id = b.u32()?;
        let Some(reading) = tracks.iter_mut().find(|reading| reading.id == id) else {
            continue;
        };
        let mut defaults = reading.defaults;
        let base = if flags & 0x01 != 0 {
            b.uint(8)?
        } else if flags & 0x02_0000 != 0 {
            moof_at
        } else {
            following
        };
        if flags & 0x02 != 0 {
            b.u32()?;
        }
        if flags & 0x08 != 0 {
            defaults.duration = b.u32()?;
        }
        if flags & 0x10 != 0 {
            defaults.size = b.u32()?;
        }
        if flags & 0x20 != 0 {
            defaults.flags = b.u32()?;
        }
        if let Some(tfdt) = find(traf, &[b"tfdt"])? {
            let mut b = Bytes(tfdt);
            let wide = b.version()?.0 == 1;
            let time = b.uint(if wide { 8 } else { 4 })? as i64;
            let gap = time - reading.clock;
            match reading.track.samples.last_mut() {
                None => reading.track.start = time,
                // Hold the last picture over a hole. An overlap is left as is.
                Some(last) if gap > 0 => {
                    last.duration = (u64::from(last.duration) + gap as u64)
                        .try_into()
                        .map_err(|_| bad("the media timeline has an impossible gap"))?;
                }
                Some(_) => {}
            }
            reading.clock = reading.clock.max(time);
        }

        let mut position = base;
        let mut runs = Bytes(traf);
        while let Some((kind, trun)) = runs.child()? {
            if &kind != b"trun" {
                continue;
            }
            let mut b = Bytes(trun);
            let (_, flags) = b.version()?;
            let count = b.u32()?;
            if flags & 0x01 != 0 {
                position = base
                    .checked_add_signed(i64::from(b.u32()? as i32))
                    .ok_or_else(|| bad("a media sample lies outside its file"))?;
            }
            let first = if flags & 0x04 != 0 {
                Some(b.u32()?)
            } else {
                None
            };
            for n in 0..count {
                let duration = if flags & 0x100 != 0 {
                    b.u32()?
                } else {
                    defaults.duration
                };
                let size = if flags & 0x200 != 0 {
                    b.u32()?
                } else {
                    defaults.size
                };
                let own = if flags & 0x400 != 0 {
                    b.u32()?
                } else {
                    defaults.flags
                };
                let own = first.filter(|_| n == 0).unwrap_or(own);
                let shift = if flags & 0x800 != 0 {
                    b.u32()? as i32
                } else {
                    0
                };
                reading.track.samples.push(Sample {
                    file,
                    offset: position,
                    size,
                    duration,
                    shift,
                    sync: own & NOT_SYNC == 0,
                });
                position += u64::from(size);
                reading.clock += i64::from(duration);
                // An empty, unstated size would let `count` alone grow memory.
                if size == 0 && b.0.is_empty() && count > 1 << 20 {
                    return Err(bad("a media fragment lists impossible samples"));
                }
            }
        }
        following = position;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// writing
// ---------------------------------------------------------------------------

pub(crate) fn boxed(kind: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let size = 8 + parts.iter().map(|part| part.len()).sum::<usize>();
    let mut out = Vec::with_capacity(size);
    out.extend((size as u32).to_be_bytes());
    out.extend(kind);
    for part in parts {
        out.extend(*part);
    }
    out
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

const MATRIX: [u32; 9] = [0x1_0000, 0, 0, 0, 0x1_0000, 0, 0, 0, 0x4000_0000];

/// Samples of one track stored back to back.
struct Chunk {
    offset: u64,
    samples: u32,
}

/// Write `tracks` to `out` as one MP4 and return its length. `stop` is asked
/// between samples; `true` gives up with [`io::ErrorKind::Interrupted`].
pub(crate) fn write(tracks: &[Track], out: &mut File, stop: &dyn Fn() -> bool) -> io::Result<u64> {
    out.set_len(0)?;
    out.seek(SeekFrom::Start(0))?;
    let ftyp = boxed(b"ftyp", &[b"isom\0\0\x02\0isomiso2mp41"]);
    let mut writer = BufWriter::with_capacity(1 << 20, &mut *out);
    writer.write_all(&ftyp)?;
    let data_at = ftyp.len() as u64;
    // Size filled in at the end; the 64-bit form has no 4 GB limit.
    writer.write_all(&words(&[1]))?;
    writer.write_all(b"mdat")?;
    writer.write_all(&[0; 8])?;
    let mut at = data_at + 16;

    // Alternate tracks about once a second of media, so that playing never
    // has to jump far between sound and picture.
    struct Cursor<'a> {
        track: &'a Track,
        next: usize,
        /// Seconds of the next sample.
        clock: f64,
        chunks: Vec<Chunk>,
        /// Index, handle and length of the file being read.
        open: Option<(u32, File, u64)>,
        position: u64,
    }
    let mut cursors: Vec<Cursor<'_>> = tracks
        .iter()
        .map(|track| Cursor {
            track,
            next: 0,
            clock: track.start as f64 / f64::from(track.timescale),
            chunks: Vec::new(),
            open: None,
            position: 0,
        })
        .collect();
    let mut buffer = Vec::new();
    while let Some(cursor) = cursors
        .iter_mut()
        .filter(|cursor| cursor.next < cursor.track.samples.len())
        .min_by(|a, b| a.clock.total_cmp(&b.clock))
    {
        let until = cursor.clock + 1.0;
        let mut chunk = Chunk {
            offset: at,
            samples: 0,
        };
        while cursor.clock < until {
            let Some(sample) = cursor.track.samples.get(cursor.next) else {
                break;
            };
            if stop() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            if cursor.open.as_ref().map(|(file, ..)| *file) != Some(sample.file) {
                let path = &cursor.track.files[sample.file as usize];
                let file = File::open(path)?;
                let length = file.metadata()?.len();
                cursor.open = Some((sample.file, file, length));
                cursor.position = 0;
            }
            let (_, file, length) = cursor.open.as_mut().expect("opened above");
            if cursor.position != sample.offset || cursor.position == 0 {
                file.seek(SeekFrom::Start(sample.offset))?;
            }
            if u64::from(sample.size) > *length {
                return Err(bad("a media sample lies outside its file"));
            }
            buffer.resize(sample.size as usize, 0);
            file.read_exact(&mut buffer)?;
            cursor.position = sample.offset + u64::from(sample.size);
            writer.write_all(&buffer)?;
            at += u64::from(sample.size);
            chunk.samples += 1;
            cursor.next += 1;
            cursor.clock += f64::from(sample.duration) / f64::from(cursor.track.timescale);
        }
        cursor.chunks.push(chunk);
    }

    let chunks: Vec<Vec<Chunk>> = cursors.into_iter().map(|cursor| cursor.chunks).collect();
    let moov = moov(tracks, &chunks);
    writer.write_all(&moov)?;
    writer.seek(SeekFrom::Start(data_at + 8))?;
    writer.write_all(&(at - data_at).to_be_bytes())?;
    writer.flush()?;
    Ok(at + moov.len() as u64)
}

fn moov(tracks: &[Track], chunks: &[Vec<Chunk>]) -> Vec<u8> {
    let movie = |ticks: u64, track: &Track| ticks * MOVIE_TIMESCALE / u64::from(track.timescale);
    let earliest = tracks
        .iter()
        .map(|track| track.start as f64 / f64::from(track.timescale))
        .fold(f64::INFINITY, f64::min);
    let mut longest = 0;
    let mut traks = Vec::new();
    for (index, (track, chunks)) in tracks.iter().zip(chunks).enumerate() {
        let id = index as u32 + 1;
        let late = track.start as f64 / f64::from(track.timescale) - earliest;
        let late = (late * MOVIE_TIMESCALE as f64).round() as u64;
        let shown = movie(track.shown(), track);
        let total = late + shown;
        longest = longest.max(total);

        let (width, height) = match track.kind {
            TrackKind::Video { width, height } => (width, height),
            TrackKind::Audio => (0, 0),
        };
        let volume = if track.kind == TrackKind::Audio {
            0x0100_0000
        } else {
            0
        };
        let mut tkhd = words(&[0x0100_0003]);
        tkhd.extend([0; 16]);
        tkhd.extend(words(&[id, 0]));
        tkhd.extend(total.to_be_bytes());
        tkhd.extend(words(&[0, 0, 0, volume]));
        tkhd.extend(words(&MATRIX));
        tkhd.extend(words(&[u32::from(width) << 16, u32::from(height) << 16]));
        let mut trak = boxed(b"tkhd", &[&tkhd]);

        if late > 0 || track.skip > 0 {
            let mut edits = Vec::new();
            if late > 0 {
                edits.push((late, -1_i64));
            }
            edits.push((shown, track.skip));
            let mut elst = words(&[0x0100_0000, edits.len() as u32]);
            for (length, from) in edits {
                elst.extend(length.to_be_bytes());
                elst.extend(from.to_be_bytes());
                elst.extend(words(&[0x1_0000]));
            }
            trak.extend(boxed(b"edts", &[&boxed(b"elst", &[&elst])]));
        }

        let mut mdhd = words(&[0x0100_0000]);
        mdhd.extend([0; 16]);
        mdhd.extend(words(&[track.timescale]));
        mdhd.extend(track.ticks().to_be_bytes());
        mdhd.extend(track.language.to_be_bytes());
        mdhd.extend([0; 2]);
        let (handler, name, head): (&[u8; 4], &[u8], Vec<u8>) = match track.kind {
            TrackKind::Video { .. } => (
                b"vide",
                b"VideoHandler\0",
                boxed(b"vmhd", &[&words(&[1, 0, 0])]),
            ),
            TrackKind::Audio => (
                b"soun",
                b"SoundHandler\0",
                boxed(b"smhd", &[&words(&[0, 0])]),
            ),
        };
        let hdlr = boxed(b"hdlr", &[&[0; 8], handler, &[0; 12], name]);
        let url = boxed(b"url ", &[&words(&[1])]);
        let dinf = boxed(b"dinf", &[&boxed(b"dref", &[&words(&[0, 1]), &url])]);
        let minf = boxed(b"minf", &[&head, &dinf, &stbl(track, chunks)]);
        trak.extend(boxed(b"mdia", &[&boxed(b"mdhd", &[&mdhd]), &hdlr, &minf]));
        traks.extend(boxed(b"trak", &[&trak]));
    }

    let mut mvhd = words(&[0x0100_0000]);
    mvhd.extend([0; 16]);
    mvhd.extend(words(&[MOVIE_TIMESCALE as u32]));
    mvhd.extend(longest.to_be_bytes());
    mvhd.extend(words(&[0x1_0000, 0x0100_0000, 0, 0]));
    mvhd.extend(words(&MATRIX));
    mvhd.extend([0; 24]);
    mvhd.extend(words(&[tracks.len() as u32 + 1]));
    boxed(b"moov", &[&boxed(b"mvhd", &[&mvhd]), &traks])
}

/// Run-length pairs, the shape of `stts` and `ctts`.
fn runs(values: impl Iterator<Item = u32>) -> Vec<u32> {
    let mut out: Vec<u32> = vec![0];
    for value in values {
        let last = out.len() - 1;
        if out[0] > 0 && out[last] == value {
            out[last - 1] += 1;
        } else {
            out.extend([1, value]);
            out[0] += 1;
        }
    }
    out
}

fn stbl(track: &Track, chunks: &[Chunk]) -> Vec<u8> {
    let samples = &track.samples;
    let table = |kind: &[u8; 4], version: u32, body: &[u32]| {
        boxed(kind, &[&words(&[version << 24]), &words(body)])
    };
    let mut out = boxed(b"stsd", &[&words(&[0, 1]), &track.entry]);
    out.extend(table(b"stts", 0, &runs(samples.iter().map(|s| s.duration))));
    if samples.iter().any(|s| s.shift != 0) {
        out.extend(table(
            b"ctts",
            1,
            &runs(samples.iter().map(|s| s.shift as u32)),
        ));
    }
    if samples.iter().any(|s| !s.sync) {
        let mut sync = vec![0];
        sync.extend((1..).zip(samples).filter(|(_, s)| s.sync).map(|(n, _)| n));
        sync[0] = sync.len() as u32 - 1;
        out.extend(table(b"stss", 0, &sync));
    }
    let mut stsc = vec![0];
    for (index, chunk) in chunks.iter().enumerate() {
        if index == 0 || chunks[index - 1].samples != chunk.samples {
            stsc.extend([index as u32 + 1, chunk.samples, 1]);
            stsc[0] += 1;
        }
    }
    out.extend(table(b"stsc", 0, &stsc));
    let mut sizes = vec![0, samples.len() as u32];
    sizes.extend(samples.iter().map(|s| s.size));
    out.extend(table(b"stsz", 0, &sizes));
    let offsets: Vec<u8> = chunks.iter().flat_map(|c| c.offset.to_be_bytes()).collect();
    out.extend(boxed(
        b"co64",
        &[&words(&[0, chunks.len() as u32]), &offsets],
    ));
    boxed(b"stbl", &[&out])
}

/// Put `next`, whose clock starts over, behind `tracks`.
pub(crate) fn follow(tracks: &mut [Track], next: Vec<Track>) -> io::Result<()> {
    let secs = |ticks: i64, track: &Track| ticks as f64 / f64::from(track.timescale);
    let end = tracks
        .iter()
        .map(|track| secs(track.start + track.ticks() as i64, track))
        .fold(0.0, f64::max);
    let begin = next
        .iter()
        .map(|track| secs(track.start, track))
        .fold(f64::INFINITY, f64::min);
    for track in tracks {
        let more = next
            .iter()
            .find(|more| {
                std::mem::discriminant(&more.kind) == std::mem::discriminant(&track.kind)
                    && more.timescale == track.timescale
                    && more.entry == track.entry
            })
            .ok_or_else(|| bad("the stream changes its format part way through"))?;
        // Hold the last sample so that sound and picture stay together.
        let from = end + secs(more.start, more) - begin;
        let gap = from - secs(track.start + track.ticks() as i64, track);
        if let Some(last) = track.samples.last_mut() {
            last.duration += (gap * f64::from(track.timescale)).round().max(0.0) as u32;
        }
        let files = track.files.len() as u32;
        track.files.extend(more.files.iter().cloned());
        track
            .samples
            .extend(more.samples.iter().map(|sample| Sample {
                file: sample.file + files,
                ..*sample
            }));
    }
    Ok(())
}

/// Tracks of a file made by [`write`], with sizes and durations only.
#[cfg(test)]
pub(crate) fn read_index(path: &std::path::Path) -> io::Result<Vec<Track>> {
    let data = std::fs::read(path)?;
    let moov = need(&data, &[b"moov"])?;
    let mut tracks: Vec<Track> = read_moov(moov, &[])?.into_iter().map(|r| r.track).collect();
    let mut bytes = Bytes(moov);
    let mut next = tracks.iter_mut();
    while let Some((kind, trak)) = bytes.child()? {
        if &kind != b"trak" {
            continue;
        }
        let stbl = need(trak, &[b"mdia", b"minf", b"stbl"])?;
        let (mut stts, mut stsz) = (
            Bytes(need(stbl, &[b"stts"])?),
            Bytes(need(stbl, &[b"stsz"])?),
        );
        stts.take(4)?;
        stsz.take(12)?;
        let track = next.next().expect("one per trak");
        for _ in 0..stts.u32()? {
            let (count, duration) = (stts.u32()?, stts.u32()?);
            for _ in 0..count {
                track.samples.push(Sample {
                    file: 0,
                    offset: 0,
                    size: stsz.u32()?,
                    duration,
                    shift: 0,
                    sync: true,
                });
            }
        }
    }
    Ok(tracks)
}
