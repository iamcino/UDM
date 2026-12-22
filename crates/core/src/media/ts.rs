//! Read MPEG transport stream and raw AAC pieces into [`Track`]s.
//!
//! HLS video is usually cut into `.ts` pieces. This takes H.264 and AAC out
//! of them, so the result can be an MP4 like any other. Samples go to one
//! plain file next to the pieces; nothing is re-encoded.

use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use super::mp4::{boxed, Sample, Track, TrackKind};

const PACKET: usize = 188;
/// Transport streams count time in 1/90000 s.
const CLOCK: u32 = 90_000;
const WRAP: i64 = 1 << 33;
/// A PES packet larger than this is not one picture.
const MAX_PES: usize = 64 * 1024 * 1024;
const RATES: [u32; 13] = [
    96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000,
    7_350,
];

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Codec {
    H264,
    Aac,
}

/// Look at the start of a piece. `Some(true)` when [`Demuxer`] reads all of
/// its streams and one is a picture, `Some(false)` for sound alone.
pub(crate) fn has_picture(piece: &[u8]) -> Option<bool> {
    if adts_start(piece).is_some() {
        return Some(false);
    }
    let mut programs = Programs::default();
    for packet in packets(piece) {
        let Some((pid, true, _, payload)) = parse_packet(packet) else {
            continue;
        };
        if programs.read(pid, payload) {
            let known = !programs.streams.is_empty() && !programs.unknown;
            return known.then(|| programs.streams.iter().any(|(_, c)| *c == Codec::H264));
        }
    }
    None
}

/// Raw AAC, with or without the ID3 tag HLS puts in front. Returns where the
/// frames begin and the timestamp from the tag.
fn adts_start(piece: &[u8]) -> Option<(usize, Option<i64>)> {
    let mut at = 0;
    let mut time = None;
    while piece.get(at..at + 3) == Some(b"ID3") {
        let size = piece
            .get(at + 6..at + 10)?
            .iter()
            .fold(0, |size, byte| size << 7 | usize::from(byte & 0x7f));
        let tag = piece.get(at..at + 10 + size)?;
        const OWNER: &[u8] = b"com.apple.streaming.transportStreamTimestamp\0";
        if let Some(found) = tag.windows(OWNER.len()).position(|w| w == OWNER) {
            let value = tag.get(found + OWNER.len()..found + OWNER.len() + 8)?;
            let value = u64::from_be_bytes(value.try_into().ok()?);
            time = Some((value & (WRAP as u64 - 1)) as i64);
        }
        at += 10 + size;
    }
    let head = piece.get(at..at + 2)?;
    (head[0] == 0xff && head[1] & 0xf6 == 0xf0).then_some((at, time))
}

fn packets(piece: &[u8]) -> impl Iterator<Item = &[u8]> {
    // Skip whatever stands before the first run of sync bytes.
    let start = (0..PACKET.min(piece.len()))
        .find(|at| {
            piece[*at..]
                .iter()
                .step_by(PACKET)
                .take(4)
                .all(|byte| *byte == 0x47)
        })
        .unwrap_or(piece.len());
    piece[start..].chunks_exact(PACKET)
}

/// `(pid, payload starts here, random access, payload)`.
fn parse_packet(packet: &[u8]) -> Option<(u16, bool, bool, &[u8])> {
    if packet[0] != 0x47 || packet[1] & 0x80 != 0 {
        return None;
    }
    let pid = u16::from_be_bytes([packet[1] & 0x1f, packet[2]]);
    let start = packet[1] & 0x40 != 0;
    let mut at = 4;
    let mut random = false;
    if packet[3] & 0x20 != 0 {
        let length = usize::from(packet[4]);
        random = length > 0 && packet[5] & 0x40 != 0;
        at += 1 + length;
    }
    if packet[3] & 0x10 == 0 {
        return None;
    }
    Some((pid, start, random, packet.get(at..)?))
}

#[derive(Debug, Default)]
struct Programs {
    pmt: Option<u16>,
    streams: Vec<(u16, Codec)>,
    /// A sound or picture format this module does not read.
    unknown: bool,
}

impl Programs {
    /// Feed the start of a table. `true` once the streams are known.
    fn read(&mut self, pid: u16, payload: &[u8]) -> bool {
        let Some(section) = payload
            .first()
            .and_then(|skip| payload.get(1 + usize::from(*skip)..))
        else {
            return false;
        };
        let Some(length) = section
            .get(1..3)
            .map(|l| usize::from(l[0] & 0x0f) << 8 | usize::from(l[1]))
        else {
            return false;
        };
        // The checksum takes the last four bytes.
        let Some(body) = section.get(..(3 + length).saturating_sub(4)) else {
            return false;
        };
        if pid == 0 && body.first() == Some(&0) {
            self.pmt = body
                .get(8..)
                .unwrap_or_default()
                .chunks_exact(4)
                .find(|entry| entry[..2] != [0, 0])
                .map(|entry| u16::from_be_bytes([entry[2] & 0x1f, entry[3]]));
        } else if Some(pid) == self.pmt && body.first() == Some(&2) && body.len() >= 12 {
            self.streams.clear();
            self.unknown = false;
            let mut at = 12 + (usize::from(body[10] & 0x0f) << 8 | usize::from(body[11]));
            while let Some(entry) = body.get(at..at + 5) {
                let pid = u16::from_be_bytes([entry[1] & 0x1f, entry[2]]);
                let codec = match entry[0] {
                    0x1b => Some(Codec::H264),
                    0x0f => Some(Codec::Aac),
                    // ID3 and other data carried beside the programme.
                    0x05 | 0x0c | 0x0d | 0x15 | 0x86 => None,
                    _ => {
                        self.unknown = true;
                        None
                    }
                };
                if let Some(codec) = codec {
                    // One of each: further ones are other cameras or languages.
                    if !self.streams.iter().any(|(_, known)| *known == codec) {
                        self.streams.push((pid, codec));
                    }
                }
                at += 5 + (usize::from(entry[3] & 0x0f) << 8 | usize::from(entry[4]));
            }
            return true;
        }
        false
    }
}

struct Pes {
    pid: u16,
    codec: Codec,
    random: bool,
    data: Vec<u8>,
}

#[derive(Default)]
struct Video {
    sps: Vec<u8>,
    pps: Vec<u8>,
    size: (u16, u16),
    samples: Vec<Sample>,
    /// Decode time of each sample.
    times: Vec<i64>,
}

#[derive(Default)]
struct Audio {
    /// AudioSpecificConfig and channel count.
    config: Option<([u8; 2], u8)>,
    rate: u32,
    start: i64,
    /// Samples of sound so far, gaps included.
    ticks: i64,
    samples: Vec<Sample>,
    /// A frame can straddle two packets.
    tail: Vec<u8>,
}

pub(crate) struct Demuxer {
    path: PathBuf,
    out: BufWriter<File>,
    at: u64,
    programs: Programs,
    open: Vec<Pes>,
    video: Video,
    audio: Audio,
    /// Last timestamp seen, to undo the 33-bit wrap.
    last: Option<i64>,
    /// Added to every timestamp.
    offset: i64,
    /// The next timestamp starts a new clock.
    restart: bool,
}

impl Demuxer {
    /// Samples are written to `path`.
    pub(crate) fn new(path: &Path) -> io::Result<Self> {
        Ok(Demuxer {
            path: path.to_path_buf(),
            out: BufWriter::with_capacity(1 << 20, File::create(path)?),
            at: 0,
            programs: Programs::default(),
            open: Vec::new(),
            video: Video::default(),
            audio: Audio::default(),
            last: None,
            offset: 0,
            restart: false,
        })
    }

    /// Read one piece. `discontinuity` is the playlist's word that its clock
    /// has nothing to do with the piece before.
    pub(crate) fn piece(&mut self, path: &Path, discontinuity: bool) -> io::Result<()> {
        let mut piece = Vec::new();
        File::open(path)?.read_to_end(&mut piece)?;
        if discontinuity {
            self.flush()?;
            self.audio.tail.clear();
            self.restart = true;
        }
        if let Some((at, time)) = adts_start(&piece) {
            let time = time.map(|time| self.unwrap(time));
            return self.sound(time, &piece[at..]);
        }
        let mut any = false;
        for packet in packets(&piece) {
            any = true;
            let Some((pid, start, random, payload)) = parse_packet(packet) else {
                continue;
            };
            if start && (pid == 0 || Some(pid) == self.programs.pmt) {
                self.programs.read(pid, payload);
                continue;
            }
            let Some((_, codec)) = self.programs.streams.iter().find(|(p, _)| *p == pid) else {
                continue;
            };
            let codec = *codec;
            if start {
                self.close(pid)?;
                self.open.push(Pes {
                    pid,
                    codec,
                    random,
                    data: payload.to_vec(),
                });
            } else if let Some(pes) = self.open.iter_mut().find(|pes| pes.pid == pid) {
                if pes.data.len() > MAX_PES {
                    return Err(bad("a picture in the video is impossibly large"));
                }
                pes.data.extend(payload);
            }
        }
        if any {
            // Pieces begin with a new picture, so this one is complete.
            self.flush()
        } else {
            Err(bad("a video piece is not a transport stream"))
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        while let Some(pid) = self.open.first().map(|pes| pes.pid) {
            self.close(pid)?;
        }
        Ok(())
    }

    /// Put a 33-bit timestamp on the one continuous clock.
    fn unwrap(&mut self, time: i64) -> i64 {
        if self.restart {
            self.restart = false;
            let end = self.end();
            self.last = Some(time);
            self.offset = end - time;
            return end;
        }
        let mut time = time;
        if let Some(last) = self.last {
            time += (last - time + WRAP / 2).div_euclid(WRAP) * WRAP;
        }
        self.last = Some(time);
        time + self.offset
    }

    /// Where the next piece goes when its own clock cannot be used.
    fn end(&self) -> i64 {
        let video = self.video.times.last().map_or(0, |last| {
            let before = self.video.times.iter().rev().nth(1).copied();
            last + before.map_or(0, |before| (last - before).clamp(0, i64::from(CLOCK)))
        });
        let audio = if self.audio.samples.is_empty() {
            0
        } else {
            self.audio.start + self.audio_ticks()
        };
        video.max(audio)
    }

    /// Length of the sound so far on the 90 kHz clock.
    fn audio_ticks(&self) -> i64 {
        self.audio.ticks * i64::from(CLOCK) / i64::from(self.audio.rate.max(1))
    }

    fn close(&mut self, pid: u16) -> io::Result<()> {
        let Some(index) = self.open.iter().position(|pes| pes.pid == pid) else {
            return Ok(());
        };
        let pes = self.open.remove(index);
        let data = &pes.data;
        if data.len() < 9 || data[..3] != [0, 0, 1] {
            return Ok(());
        }
        let stamp = |at: usize| {
            data.get(at..at + 5).map(|b| {
                i64::from(b[0] >> 1 & 7) << 30
                    | i64::from(b[1]) << 22
                    | i64::from(b[2] >> 1) << 15
                    | i64::from(b[3]) << 7
                    | i64::from(b[4] >> 1)
            })
        };
        let shown = (data[7] & 0x80 != 0).then(|| stamp(9)).flatten();
        let decoded = (data[7] & 0x40 != 0).then(|| stamp(14)).flatten().or(shown);
        let body = data
            .get(9 + usize::from(data[8])..)
            .ok_or_else(|| bad("a media packet is cut short"))?;
        match pes.codec {
            Codec::Aac => {
                let time = shown.map(|time| self.unwrap(time));
                self.sound(time, body)
            }
            Codec::H264 => {
                let times = shown.zip(decoded).map(|(shown, decoded)| {
                    let ahead = (shown - decoded).rem_euclid(WRAP);
                    let decoded = self.unwrap(decoded);
                    (decoded, ahead as i32)
                });
                self.picture(times, pes.random, body)
            }
        }
    }

    fn picture(&mut self, times: Option<(i64, i32)>, random: bool, body: &[u8]) -> io::Result<()> {
        let mut sync = random;
        let mut written = 0_u32;
        for unit in units(body) {
            match unit.first().map(|byte| byte & 0x1f) {
                None | Some(9 | 12) => continue,
                Some(7) if self.video.sps.is_empty() => {
                    self.video.size = picture_size(unit).unwrap_or_default();
                    self.video.sps = unit.to_vec();
                    continue;
                }
                Some(8) if self.video.pps.is_empty() => {
                    self.video.pps = unit.to_vec();
                    continue;
                }
                Some(7) if unit == self.video.sps => continue,
                Some(8) if unit == self.video.pps => continue,
                Some(5) => sync = true,
                Some(_) => {}
            }
            self.out.write_all(&(unit.len() as u32).to_be_bytes())?;
            self.out.write_all(unit)?;
            written += unit.len() as u32 + 4;
        }
        if written == 0 {
            return Ok(());
        }
        let offset = self.at;
        self.at += u64::from(written);
        match times {
            Some((time, shift)) => {
                self.video.times.push(time);
                self.video.samples.push(Sample {
                    file: 0,
                    offset,
                    size: written,
                    duration: 0,
                    shift,
                    sync,
                });
            }
            // No timestamp: the rest of the picture before. It only joins on
            // if nothing was written in between.
            None => {
                if let Some(last) = self.video.samples.last_mut() {
                    if last.offset + u64::from(last.size) == offset {
                        last.size += written;
                    }
                }
            }
        }
        Ok(())
    }

    fn sound(&mut self, time: Option<i64>, body: &[u8]) -> io::Result<()> {
        let mut data = std::mem::take(&mut self.audio.tail);
        let mut time = time.filter(|_| data.is_empty());
        data.extend(body);
        let mut rest = &data[..];
        while rest.len() >= 7 {
            if rest[0] != 0xff || rest[1] & 0xf6 != 0xf0 {
                // Lost place: look for the next frame.
                rest = &rest[1..];
                continue;
            }
            let length = usize::from(rest[3] & 3) << 11
                | usize::from(rest[4]) << 3
                | usize::from(rest[5] >> 5);
            let head = if rest[1] & 1 == 0 { 9 } else { 7 };
            if length <= head {
                rest = &rest[1..];
                continue;
            }
            if rest.len() < length {
                break;
            }
            let (frame, after) = rest.split_at(length);
            rest = after;
            let profile = (frame[2] >> 6) + 1;
            let index = frame[2] >> 2 & 0x0f;
            let channels = (frame[2] & 1) << 2 | frame[3] >> 6;
            if self.audio.config.is_none() {
                self.audio.rate = *RATES
                    .get(usize::from(index))
                    .ok_or_else(|| bad("the sound has an unknown sample rate"))?;
                let config = [profile << 3 | index >> 1, index << 7 | channels << 3];
                self.audio.config = Some((config, channels.max(1)));
                self.audio.start = time.unwrap_or_default();
            }
            if let Some(time) = time.take() {
                let gap = time - self.audio.start - self.audio_ticks();
                // Rounding moves timestamps a little. More than two frames is
                // missing sound: hold the last frame so the rest stays in time.
                let gap = gap * i64::from(self.audio.rate) / i64::from(CLOCK);
                if gap > 2048 {
                    if let Some(last) = self.audio.samples.last_mut() {
                        last.duration += gap as u32;
                        self.audio.ticks += gap;
                    }
                }
            }
            let payload = &frame[head..];
            self.out.write_all(payload)?;
            self.audio.samples.push(Sample {
                file: 0,
                offset: self.at,
                size: payload.len() as u32,
                duration: 1024,
                shift: 0,
                sync: true,
            });
            self.at += payload.len() as u64;
            self.audio.ticks += 1024;
        }
        self.audio.tail = rest.to_vec();
        Ok(())
    }

    pub(crate) fn finish(mut self) -> io::Result<Vec<Track>> {
        self.flush()?;
        self.out.flush()?;
        let mut tracks = Vec::new();
        let mut video = self.video;
        if !video.samples.is_empty() && video.sps.len() > 3 {
            let mut usual = CLOCK / 25;
            for (sample, pair) in video.samples.iter_mut().zip(video.times.windows(2)) {
                sample.duration = (pair[1] - pair[0]).clamp(0, i64::from(u32::MAX)) as u32;
                if sample.duration > 0 {
                    usual = sample.duration;
                }
            }
            if let Some(last) = video.samples.last_mut() {
                last.duration = usual;
            }
            let (width, height) = video.size;
            tracks.push(Track {
                kind: TrackKind::Video { width, height },
                timescale: CLOCK,
                language: UNDETERMINED,
                entry: avc1(&video),
                start: video.times[0],
                skip: 0,
                files: vec![self.path.clone()],
                samples: video.samples,
            });
        }
        if let Some((config, channels)) = self.audio.config {
            let rate = self.audio.rate;
            tracks.push(Track {
                kind: TrackKind::Audio,
                timescale: rate,
                language: UNDETERMINED,
                entry: mp4a(config, channels, rate),
                start: self.audio.start * i64::from(rate) / i64::from(CLOCK),
                skip: 0,
                files: vec![self.path],
                samples: self.audio.samples,
            });
        }
        if tracks.is_empty() {
            return Err(bad("no sound or picture in the video pieces"));
        }
        Ok(tracks)
    }
}

/// `und`, packed as three five-bit letters.
const UNDETERMINED: u16 = 0x55c4;

/// NAL units between Annex B start codes.
fn units(body: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut at = 0;
    while at + 3 <= body.len() {
        if body[at + 2] > 1 {
            at += 3;
        } else if body[at..at + 3] == [0, 0, 1] {
            starts.push(at);
            at += 3;
        } else {
            at += 1;
        }
    }
    starts
        .iter()
        .enumerate()
        .map(|(n, start)| {
            let end = starts.get(n + 1).copied().unwrap_or(body.len());
            let unit = &body[start + 3..end];
            let kept = unit
                .iter()
                .rposition(|byte| *byte != 0)
                .map_or(0, |p| p + 1);
            &unit[..kept]
        })
        .collect()
}

fn avc1(video: &Video) -> Vec<u8> {
    let (sps, pps) = (&video.sps, &video.pps);
    let mut config = vec![1, sps[1], sps[2], sps[3], 0xff, 0xe1];
    config.extend((sps.len() as u16).to_be_bytes());
    config.extend(sps);
    config.push(1);
    config.extend((pps.len() as u16).to_be_bytes());
    config.extend(pps);
    let mut entry = vec![0; 6];
    entry.extend([0, 1]);
    entry.extend([0; 16]);
    entry.extend(video.size.0.to_be_bytes());
    entry.extend(video.size.1.to_be_bytes());
    entry.extend([0, 0x48, 0, 0, 0, 0x48, 0, 0, 0, 0, 0, 0, 0, 1]);
    entry.extend([0; 32]);
    entry.extend([0, 0x18, 0xff, 0xff]);
    boxed(b"avc1", &[&entry, &boxed(b"avcC", &[&config])])
}

fn mp4a(config: [u8; 2], channels: u8, rate: u32) -> Vec<u8> {
    let mut entry = vec![0; 6];
    entry.extend([0, 1]);
    entry.extend([0; 8]);
    entry.extend([0, channels, 0, 16, 0, 0, 0, 0]);
    // 16.16 fixed point: rates above 65535 Hz do not fit and stay in `esds`.
    entry.extend((rate.min(0xffff) << 16).to_be_bytes());
    let mut esds = vec![0, 0, 0, 0];
    esds.extend([3, 25, 0, 0, 0]);
    esds.extend([4, 17, 0x40, 0x15, 0, 0, 0]);
    esds.extend([0; 8]);
    esds.extend([5, 2, config[0], config[1]]);
    esds.extend([6, 1, 2]);
    boxed(b"mp4a", &[&entry, &boxed(b"esds", &[&esds])])
}

/// Width and height from an H.264 sequence parameter set.
fn picture_size(sps: &[u8]) -> Option<(u16, u16)> {
    // Drop the bytes that only keep start codes out of the data.
    let mut plain = Vec::with_capacity(sps.len());
    for byte in &sps[1..] {
        if *byte == 3 && plain.ends_with(&[0, 0]) {
            continue;
        }
        plain.push(*byte);
    }
    let mut bits = Bits {
        data: &plain,
        at: 24,
    };
    let profile = *plain.first()?;
    bits.golomb()?;
    let mut chroma = 1;
    if matches!(
        profile,
        100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135
    ) {
        chroma = bits.golomb()?;
        if chroma == 3 {
            bits.read(1)?;
        }
        bits.golomb()?;
        bits.golomb()?;
        bits.read(1)?;
        if bits.read(1)? == 1 {
            for list in 0..if chroma == 3 { 12 } else { 8 } {
                if bits.read(1)? == 1 {
                    let (mut last, mut next) = (8_i64, 8_i64);
                    for _ in 0..if list < 6 { 16 } else { 64 } {
                        if next != 0 {
                            next = (last + bits.signed()? + 256).rem_euclid(256);
                        }
                        if next != 0 {
                            last = next;
                        }
                    }
                }
            }
        }
    }
    bits.golomb()?;
    match bits.golomb()? {
        0 => {
            bits.golomb()?;
        }
        1 => {
            bits.read(1)?;
            bits.golomb()?;
            bits.golomb()?;
            for _ in 0..bits.golomb()?.min(255) {
                bits.golomb()?;
            }
        }
        _ => {}
    }
    bits.golomb()?;
    bits.read(1)?;
    let width = (bits.golomb()? + 1) * 16;
    let rows = bits.golomb()? + 1;
    let frames_only = bits.read(1)?;
    let height = rows * 16 * (2 - frames_only);
    if frames_only == 0 {
        bits.read(1)?;
    }
    bits.read(1)?;
    let mut crop = [0; 4];
    if bits.read(1)? == 1 {
        for side in &mut crop {
            *side = bits.golomb()?;
        }
    }
    let (across, down) = match chroma {
        0 | 3 => (1, 1),
        2 => (2, 1),
        _ => (2, 2),
    };
    let width = width.checked_sub((crop[0] + crop[1]) * across)?;
    let height = height.checked_sub((crop[2] + crop[3]) * down * (2 - frames_only))?;
    Some((width.try_into().ok()?, height.try_into().ok()?))
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn read(&mut self, count: usize) -> Option<u64> {
        let mut value = 0;
        for _ in 0..count {
            let byte = self.data.get(self.at / 8)?;
            value = value << 1 | u64::from(byte >> (7 - self.at % 8) & 1);
            self.at += 1;
        }
        Some(value)
    }

    fn golomb(&mut self) -> Option<u64> {
        let mut zeros = 0;
        while self.read(1)? == 0 {
            zeros += 1;
            if zeros > 32 {
                return None;
            }
        }
        Some((1 << zeros) - 1 + self.read(zeros)?)
    }

    fn signed(&mut self) -> Option<i64> {
        let value = self.golomb()? as i64;
        Some(if value % 2 == 0 {
            -value / 2
        } else {
            value / 2 + 1
        })
    }
}
