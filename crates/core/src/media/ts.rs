//! Read MPEG transport stream and raw AAC pieces into [`Track`]s.
//!
//! HLS video is usually cut into `.ts` pieces. This takes H.264, H.265 (HEVC),
//! AAC, MP3, AC-3, and E-AC-3 out of them, so the result can be an MP4 like
//! any other. Samples go to one plain file next to the pieces; nothing is
//! re-encoded.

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

/// AC-3 syncframe sizes in 16-bit words, indexed by `[fscod][frmsizecod]`
/// (ETSI TS 102 366 Table 5.18).
const AC3_FRAME_WORDS: [[u16; 38]; 3] = [
    // 48 kHz
    [
        64, 64, 80, 80, 96, 96, 112, 112, 128, 128, 160, 160, 192, 192, 224, 224, 256, 256, 320,
        320, 384, 384, 448, 448, 512, 512, 640, 640, 768, 768, 896, 896, 1024, 1024, 1152, 1152,
        1280, 1280,
    ],
    // 44.1 kHz
    [
        69, 70, 87, 88, 104, 105, 121, 122, 139, 140, 174, 175, 208, 209, 243, 244, 278, 279, 348,
        349, 417, 418, 487, 488, 557, 558, 696, 697, 835, 836, 975, 976, 1114, 1115, 1253, 1254,
        1393, 1394,
    ],
    // 32 kHz
    [
        96, 96, 120, 120, 144, 144, 168, 168, 192, 192, 240, 240, 288, 288, 336, 336, 384, 384,
        480, 480, 576, 576, 672, 672, 768, 768, 960, 960, 1152, 1152, 1344, 1344, 1536, 1536, 1728,
        1728, 1920, 1920,
    ],
];

const AC3_RATES: [u32; 3] = [48_000, 44_100, 32_000];
const EAC3_HALF_RATES: [u32; 3] = [24_000, 22_050, 16_000];
const AC3_CHANNELS: [u8; 8] = [2, 1, 2, 3, 3, 4, 4, 5];

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Codec {
    H264,
    H265,
    Aac,
    Mp3,
    Ac3,
    Eac3,
}

impl Codec {
    fn is_video(self) -> bool {
        matches!(self, Codec::H264 | Codec::H265)
    }

    /// How widely players read this sound, best first.
    fn sound_rank(self) -> u8 {
        match self {
            Codec::Aac => 0,
            Codec::Mp3 => 1,
            _ => 2,
        }
    }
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
            return known.then(|| programs.streams.iter().any(|(_, c)| c.is_video()));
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

/// Classify a DVB private-data elementary stream (`stream_type == 0x06`) from
/// its ES descriptors. Returns `Some(Some(codec))` for AC-3 / E-AC-3,
/// `Some(None)` for ignorable subtitle/teletext streams, or `None` if unknown.
fn classify_private_stream(descriptors: &[u8]) -> Option<Option<Codec>> {
    let mut at = 0;
    let mut ignorable = false;
    while let Some(head) = descriptors.get(at..at + 2) {
        let tag = head[0];
        let len = usize::from(head[1]);
        let Some(body) = descriptors.get(at + 2..at + 2 + len) else {
            break;
        };
        at += 2 + len;
        match tag {
            // DVB AC-3 descriptor.
            0x6a => return Some(Some(Codec::Ac3)),
            // DVB enhanced AC-3 descriptor.
            0x7a => return Some(Some(Codec::Eac3)),
            // ISO registration descriptor (`AC-3`, `EAC3`, `EC-3`).
            0x05 => match body.get(..4) {
                Some(b"AC-3") => return Some(Some(Codec::Ac3)),
                Some(b"EAC3" | b"EC-3") => return Some(Some(Codec::Eac3)),
                _ => {}
            },
            // DVB teletext / subtitling.
            0x56 | 0x59 => ignorable = true,
            _ => {}
        }
    }
    ignorable.then_some(None)
}

/// The language named by an ISO 639 descriptor.
fn language(descriptors: &[u8]) -> Option<[u8; 3]> {
    let mut at = 0;
    while let Some(head) = descriptors.get(at..at + 2) {
        let end = at + 2 + usize::from(head[1]);
        if head[0] == 0x0a {
            return descriptors.get(at + 2..end)?.get(..3)?.try_into().ok();
        }
        at = end;
    }
    None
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
            let mut sound_language = None;
            let mut at = 12 + (usize::from(body[10] & 0x0f) << 8 | usize::from(body[11]));
            while let Some(entry) = body.get(at..at + 5) {
                let pid = u16::from_be_bytes([entry[1] & 0x1f, entry[2]]);
                let info_len = usize::from(entry[3] & 0x0f) << 8 | usize::from(entry[4]);
                let descriptors = body.get(at + 5..at + 5 + info_len).unwrap_or_default();
                let codec = match entry[0] {
                    0x1b => Some(Codec::H264),
                    0x24 => Some(Codec::H265),
                    0x0f => Some(Codec::Aac),
                    0x03 | 0x04 => Some(Codec::Mp3),
                    0x81 => Some(Codec::Ac3),
                    0x87 => Some(Codec::Eac3),
                    0x06 => match classify_private_stream(descriptors) {
                        Some(found) => found,
                        None => {
                            self.unknown = true;
                            None
                        }
                    },
                    // ID3 and other data carried beside the programme.
                    0x05 | 0x0c | 0x0d | 0x15 | 0x86 => None,
                    _ => {
                        self.unknown = true;
                        None
                    }
                };
                if let Some(codec) = codec {
                    // One picture and one sound stream: further ones are other
                    // cameras or languages. The same language may come twice,
                    // often AC-3 before AAC: keep the one more players read.
                    let spoken = language(descriptors);
                    let taken = self
                        .streams
                        .iter_mut()
                        .find(|(_, known)| known.is_video() == codec.is_video());
                    match taken {
                        None => {
                            self.streams.push((pid, codec));
                            if !codec.is_video() {
                                sound_language = spoken;
                            }
                        }
                        Some(kept)
                            if !codec.is_video()
                                && spoken == sound_language
                                && codec.sound_rank() < kept.1.sound_rank() =>
                        {
                            *kept = (pid, codec);
                        }
                        Some(_) => {}
                    }
                }
                at += 5 + info_len;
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

#[derive(Debug, Clone, Copy)]
struct HevcSps {
    width: u16,
    height: u16,
    profile_space: u8,
    tier_flag: u8,
    profile_idc: u8,
    profile_compat: u32,
    constraint_flags: [u8; 6],
    level_idc: u8,
    chroma_format: u8,
    bit_depth_luma_minus8: u8,
    bit_depth_chroma_minus8: u8,
}

#[derive(Default)]
struct Video {
    codec: Option<Codec>,
    vps: Vec<u8>,
    sps: Vec<u8>,
    pps: Vec<u8>,
    hevc: Option<HevcSps>,
    size: (u16, u16),
    samples: Vec<Sample>,
    /// Decode time of each sample.
    times: Vec<i64>,
}

enum AudioConfig {
    Aac { config: [u8; 2], channels: u8 },
    Mp3 { mpeg1: bool, channels: u8 },
    Ac3 { dac3: [u8; 3], channels: u8 },
    Eac3 { dec3: [u8; 5], channels: u8 },
}

#[derive(Default)]
struct Audio {
    config: Option<AudioConfig>,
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
            return self.sound_aac(time, &piece[at..]);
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
                self.sound_aac(time, body)
            }
            Codec::Mp3 => {
                let time = shown.map(|time| self.unwrap(time));
                self.sound_mp3(time, body)
            }
            Codec::Ac3 => {
                let time = shown.map(|time| self.unwrap(time));
                self.sound_ac3(time, body)
            }
            Codec::Eac3 => {
                let time = shown.map(|time| self.unwrap(time));
                self.sound_eac3(time, body)
            }
            Codec::H264 | Codec::H265 => {
                let times = shown.zip(decoded).map(|(shown, decoded)| {
                    let ahead = (shown - decoded).rem_euclid(WRAP);
                    let decoded = self.unwrap(decoded);
                    (decoded, ahead as i32)
                });
                self.picture(pes.codec, times, pes.random, body)
            }
        }
    }

    fn picture(
        &mut self,
        codec: Codec,
        times: Option<(i64, i32)>,
        random: bool,
        body: &[u8],
    ) -> io::Result<()> {
        if self.video.codec.is_none() {
            self.video.codec = Some(codec);
        }
        let mut sync = random;
        let mut written = 0_u32;
        for unit in units(body) {
            match codec {
                Codec::H264 => match unit.first().map(|byte| byte & 0x1f) {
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
                },
                Codec::H265 => {
                    if unit.len() < 2 {
                        continue;
                    }
                    match (unit[0] >> 1) & 0x3f {
                        // AUD (35) and filler data (38).
                        35 | 38 => continue,
                        32 if self.video.vps.is_empty() => {
                            self.video.vps = unit.to_vec();
                            continue;
                        }
                        33 if self.video.sps.is_empty() => {
                            if let Some(info) = hevc_sps_info(unit) {
                                self.video.size = (info.width, info.height);
                                self.video.hevc = Some(info);
                            }
                            self.video.sps = unit.to_vec();
                            continue;
                        }
                        34 if self.video.pps.is_empty() => {
                            self.video.pps = unit.to_vec();
                            continue;
                        }
                        32 if unit == self.video.vps => continue,
                        33 if unit == self.video.sps => continue,
                        34 if unit == self.video.pps => continue,
                        // IRAP pictures (BLA, IDR, CRA).
                        16..=21 => sync = true,
                        _ => {}
                    }
                }
                _ => continue,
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

    fn push_audio_frame(
        &mut self,
        time: &mut Option<i64>,
        payload: &[u8],
        frame_samples: u32,
    ) -> io::Result<()> {
        if let Some(time) = time.take() {
            let gap = time - self.audio.start - self.audio_ticks();
            // Rounding moves timestamps a little. More than two frames is
            // missing sound: hold the last frame so the rest stays in time.
            let gap = gap * i64::from(self.audio.rate) / i64::from(CLOCK);
            if gap > i64::from(frame_samples) * 2 {
                if let Some(last) = self.audio.samples.last_mut() {
                    last.duration = last
                        .duration
                        .saturating_add(gap.min(i64::from(u32::MAX)) as u32);
                    self.audio.ticks += gap;
                }
            }
        }
        self.out.write_all(payload)?;
        self.audio.samples.push(Sample {
            file: 0,
            offset: self.at,
            size: payload.len() as u32,
            duration: frame_samples,
            shift: 0,
            sync: true,
        });
        self.at += payload.len() as u64;
        self.audio.ticks += i64::from(frame_samples);
        Ok(())
    }

    fn sound_aac(&mut self, time: Option<i64>, body: &[u8]) -> io::Result<()> {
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
                self.audio.config = Some(AudioConfig::Aac {
                    config,
                    channels: channels.max(1),
                });
                self.audio.start = time.unwrap_or_default();
            }
            self.push_audio_frame(&mut time, &frame[head..], 1024)?;
        }
        self.audio.tail = rest.to_vec();
        Ok(())
    }

    fn sound_mp3(&mut self, time: Option<i64>, body: &[u8]) -> io::Result<()> {
        let mut data = std::mem::take(&mut self.audio.tail);
        let mut time = time.filter(|_| data.is_empty());
        data.extend(body);
        let mut rest = &data[..];
        while rest.len() >= 4 {
            let Some(frame) = parse_mpeg_audio_header(rest) else {
                rest = &rest[1..];
                continue;
            };
            if rest.len() < frame.length {
                break;
            }
            let (bytes, after) = rest.split_at(frame.length);
            rest = after;
            if self.audio.config.is_none() {
                self.audio.rate = frame.rate;
                self.audio.config = Some(AudioConfig::Mp3 {
                    mpeg1: frame.mpeg1,
                    channels: frame.channels,
                });
                self.audio.start = time.unwrap_or_default();
            }
            self.push_audio_frame(&mut time, bytes, frame.samples)?;
        }
        self.audio.tail = rest.to_vec();
        Ok(())
    }

    fn sound_ac3(&mut self, time: Option<i64>, body: &[u8]) -> io::Result<()> {
        let mut data = std::mem::take(&mut self.audio.tail);
        let mut time = time.filter(|_| data.is_empty());
        data.extend(body);
        let mut rest = &data[..];
        while rest.len() >= 8 {
            if rest[0] != 0x0b || rest[1] != 0x77 {
                rest = &rest[1..];
                continue;
            }
            let Some(frame) = parse_ac3_header(rest) else {
                rest = &rest[1..];
                continue;
            };
            if rest.len() < frame.length {
                break;
            }
            let (bytes, after) = rest.split_at(frame.length);
            rest = after;
            if self.audio.config.is_none() {
                self.audio.rate = frame.rate;
                self.audio.config = Some(AudioConfig::Ac3 {
                    dac3: frame.dac3,
                    channels: frame.channels,
                });
                self.audio.start = time.unwrap_or_default();
            }
            self.push_audio_frame(&mut time, bytes, 1536)?;
        }
        self.audio.tail = rest.to_vec();
        Ok(())
    }

    fn sound_eac3(&mut self, time: Option<i64>, body: &[u8]) -> io::Result<()> {
        let mut data = std::mem::take(&mut self.audio.tail);
        let mut time = time.filter(|_| data.is_empty());
        data.extend(body);
        let mut rest = &data[..];
        while rest.len() >= 6 {
            if rest[0] != 0x0b || rest[1] != 0x77 {
                rest = &rest[1..];
                continue;
            }
            let Some(frame) = parse_eac3_header(rest) else {
                rest = &rest[1..];
                continue;
            };
            if rest.len() < frame.length {
                break;
            }
            let (bytes, after) = rest.split_at(frame.length);
            rest = after;
            // Extra channels (7.1) or another programme for the same moment,
            // not later sound. The main frame plays as 5.1 without them.
            if frame.extra {
                continue;
            }
            if self.audio.config.is_none() {
                self.audio.rate = frame.rate;
                self.audio.config = Some(AudioConfig::Eac3 {
                    dec3: frame.dec3,
                    channels: frame.channels,
                });
                self.audio.start = time.unwrap_or_default();
            }
            self.push_audio_frame(&mut time, bytes, frame.samples)?;
        }
        self.audio.tail = rest.to_vec();
        Ok(())
    }

    /// The tracks read. With `picture`, a picture that was there but could not
    /// be read is an error rather than a file with sound only.
    pub(crate) fn finish(mut self, picture: bool) -> io::Result<Vec<Track>> {
        self.flush()?;
        self.out.flush()?;
        let mut tracks = Vec::new();
        let mut video = self.video;
        let video_entry = if !video.samples.is_empty() {
            match video.codec {
                Some(Codec::H264) if video.sps.len() > 3 && !video.pps.is_empty() => {
                    Some(avc1(&video)?)
                }
                Some(Codec::H265)
                    if video.hevc.is_some() && !video.sps.is_empty() && !video.pps.is_empty() =>
                {
                    Some(hvc1(&video)?)
                }
                _ => None,
            }
        } else {
            None
        };
        if picture && video_entry.is_none() && !video.samples.is_empty() {
            return Err(bad("the picture is in a form that cannot be read"));
        }
        if let Some(entry) = video_entry {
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
                entry,
                start: video.times[0],
                skip: 0,
                files: vec![self.path.clone()],
                samples: video.samples,
            });
        }
        if let Some(config) = self.audio.config {
            let rate = self.audio.rate;
            let entry = match config {
                AudioConfig::Aac { config, channels } => mp4a(config, channels, rate),
                AudioConfig::Mp3 { mpeg1, channels } => mp4a_mp3(mpeg1, channels, rate),
                AudioConfig::Ac3 { dac3, channels } => ac3_entry(dac3, channels, rate),
                AudioConfig::Eac3 { dec3, channels } => eac3_entry(dec3, channels, rate),
            };
            tracks.push(Track {
                kind: TrackKind::Audio,
                timescale: rate,
                language: UNDETERMINED,
                entry,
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

fn visual_entry_body(size: (u16, u16)) -> Vec<u8> {
    let mut entry = vec![0; 6];
    entry.extend([0, 1]);
    entry.extend([0; 16]);
    entry.extend(size.0.to_be_bytes());
    entry.extend(size.1.to_be_bytes());
    entry.extend([0, 0x48, 0, 0, 0, 0x48, 0, 0, 0, 0, 0, 0, 0, 1]);
    entry.extend([0; 32]);
    entry.extend([0, 0x18, 0xff, 0xff]);
    entry
}

fn avc1(video: &Video) -> io::Result<Vec<u8>> {
    let (sps, pps) = (&video.sps, &video.pps);
    let sps_len = u16::try_from(sps.len()).map_err(|_| bad("H.264 SPS is too large"))?;
    let pps_len = u16::try_from(pps.len()).map_err(|_| bad("H.264 PPS is too large"))?;
    let mut config = vec![1, sps[1], sps[2], sps[3], 0xff, 0xe1];
    config.extend(sps_len.to_be_bytes());
    config.extend(sps);
    config.push(1);
    config.extend(pps_len.to_be_bytes());
    config.extend(pps);
    let entry = visual_entry_body(video.size);
    Ok(boxed(b"avc1", &[&entry, &boxed(b"avcC", &[&config])]))
}

/// ISO/IEC 14496-15 `hvc1` + `hvcC` sample entry for HEVC.
fn hvc1(video: &Video) -> io::Result<Vec<u8>> {
    let info = video
        .hevc
        .ok_or_else(|| bad("missing H.265 sequence parameter set"))?;
    let mut arrays: Vec<(u8, &[u8])> = Vec::with_capacity(3);
    if !video.vps.is_empty() {
        arrays.push((32, &video.vps));
    }
    arrays.push((33, &video.sps));
    arrays.push((34, &video.pps));

    let mut config = Vec::with_capacity(32 + video.vps.len() + video.sps.len() + video.pps.len());
    config.push(1); // configurationVersion
    config.push(
        (info.profile_space & 0x03) << 6 | (info.tier_flag & 0x01) << 5 | (info.profile_idc & 0x1f),
    );
    config.extend(info.profile_compat.to_be_bytes());
    config.extend(info.constraint_flags);
    config.push(info.level_idc);
    config.extend([0xf0, 0x00]); // min_spatial_segmentation_idc = 0
    config.push(0xfc); // parallelismType = 0
    config.push(0xfc | (info.chroma_format & 0x03));
    config.push(0xf8 | (info.bit_depth_luma_minus8 & 0x07));
    config.push(0xf8 | (info.bit_depth_chroma_minus8 & 0x07));
    config.extend([0x00, 0x00]); // avgFrameRate = 0
    config.push(0x0f); // constantFrameRate=0, numTemporalLayers=1, temporalIdNested=1, lengthSizeMinusOne=3
    config.push(arrays.len() as u8);
    for (nal_type, nal) in arrays {
        let len = u16::try_from(nal.len()).map_err(|_| bad("H.265 parameter set is too large"))?;
        config.push(0x80 | (nal_type & 0x3f));
        config.extend([0, 1]);
        config.extend(len.to_be_bytes());
        config.extend(nal);
    }
    let entry = visual_entry_body(video.size);
    Ok(boxed(b"hvc1", &[&entry, &boxed(b"hvcC", &[&config])]))
}

fn audio_entry_body(channels: u8, rate: u32) -> Vec<u8> {
    let mut entry = vec![0; 6];
    entry.extend([0, 1]);
    entry.extend([0; 8]);
    entry.extend([0, channels, 0, 16, 0, 0, 0, 0]);
    // 16.16 fixed point: rates above 65535 Hz do not fit and stay in `esds`.
    entry.extend((rate.min(0xffff) << 16).to_be_bytes());
    entry
}

fn mp4a(config: [u8; 2], channels: u8, rate: u32) -> Vec<u8> {
    let entry = audio_entry_body(channels, rate);
    let mut esds = vec![0, 0, 0, 0];
    esds.extend([3, 25, 0, 0, 0]);
    esds.extend([4, 17, 0x40, 0x15, 0, 0, 0]);
    esds.extend([0; 8]);
    esds.extend([5, 2, config[0], config[1]]);
    esds.extend([6, 1, 2]);
    boxed(b"mp4a", &[&entry, &boxed(b"esds", &[&esds])])
}

fn mp4a_mp3(mpeg1: bool, channels: u8, rate: u32) -> Vec<u8> {
    let entry = audio_entry_body(channels, rate);
    let object_type = if mpeg1 { 0x6b } else { 0x69 };
    let mut esds = vec![0, 0, 0, 0];
    esds.extend([3, 21, 0, 0, 0]);
    esds.extend([4, 13, object_type, 0x15, 0, 0, 0]);
    esds.extend([0; 8]);
    esds.extend([6, 1, 2]);
    boxed(b"mp4a", &[&entry, &boxed(b"esds", &[&esds])])
}

fn ac3_entry(dac3: [u8; 3], channels: u8, rate: u32) -> Vec<u8> {
    let entry = audio_entry_body(channels, rate);
    boxed(b"ac-3", &[&entry, &boxed(b"dac3", &[&dac3])])
}

fn eac3_entry(dec3: [u8; 5], channels: u8, rate: u32) -> Vec<u8> {
    let entry = audio_entry_body(channels, rate);
    boxed(b"ec-3", &[&entry, &boxed(b"dec3", &[&dec3])])
}

struct MpegAudioFrame {
    length: usize,
    rate: u32,
    samples: u32,
    channels: u8,
    mpeg1: bool,
}

fn parse_mpeg_audio_header(b: &[u8]) -> Option<MpegAudioFrame> {
    if b.len() < 4 || b[0] != 0xff || b[1] & 0xe0 != 0xe0 {
        return None;
    }
    let version = (b[1] >> 3) & 0x03;
    let layer = (b[1] >> 1) & 0x03;
    let bitrate_idx = usize::from((b[2] >> 4) & 0x0f);
    let sr_idx = usize::from((b[2] >> 2) & 0x03);
    let padding = usize::from((b[2] >> 1) & 0x01);
    if version == 1 || layer == 0 || bitrate_idx == 0 || bitrate_idx == 15 || sr_idx == 3 {
        return None;
    }
    let mpeg1 = version == 3;
    let rate = match version {
        3 => [44_100, 48_000, 32_000][sr_idx],
        2 => [22_050, 24_000, 16_000][sr_idx],
        0 => [11_025, 12_000, 8_000][sr_idx],
        _ => return None,
    };
    let kbps: u32 = match (mpeg1, layer) {
        (true, 3) => [
            0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448,
        ][bitrate_idx],
        (true, 2) => [
            0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384,
        ][bitrate_idx],
        (true, 1) => [
            0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
        ][bitrate_idx],
        (false, 3) => [
            0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256,
        ][bitrate_idx],
        (false, 2 | 1) => {
            [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160][bitrate_idx]
        }
        _ => return None,
    };
    let bitrate = kbps * 1000;
    let (samples, length) = match layer {
        3 => (384, (12 * bitrate as usize / rate as usize + padding) * 4),
        2 => (1152, 144 * bitrate as usize / rate as usize + padding),
        1 if mpeg1 => (1152, 144 * bitrate as usize / rate as usize + padding),
        1 => (576, 72 * bitrate as usize / rate as usize + padding),
        _ => return None,
    };
    if length < 4 {
        return None;
    }
    let channels = if (b[3] >> 6) == 3 { 1 } else { 2 };
    Some(MpegAudioFrame {
        length,
        rate,
        samples,
        channels,
        mpeg1,
    })
}

struct Ac3Frame {
    length: usize,
    rate: u32,
    channels: u8,
    dac3: [u8; 3],
}

fn parse_ac3_header(b: &[u8]) -> Option<Ac3Frame> {
    if b.len() < 8 || b[0] != 0x0b || b[1] != 0x77 {
        return None;
    }
    let fscod = usize::from(b[4] >> 6);
    let frmsizecod = usize::from(b[4] & 0x3f);
    let bsid = b[5] >> 3;
    if fscod >= 3 || frmsizecod >= 38 || bsid > 10 {
        return None;
    }
    let length = usize::from(AC3_FRAME_WORDS[fscod][frmsizecod]) * 2;
    let bsmod = b[5] & 0x07;
    let acmod = b[6] >> 5;
    let mut bits = Bits {
        data: &b[6..],
        at: 3,
    };
    if acmod & 1 != 0 && acmod != 1 {
        bits.read(2)?;
    }
    if acmod & 4 != 0 {
        bits.read(2)?;
    }
    if acmod == 2 {
        bits.read(2)?;
    }
    let lfeon = bits.read(1)? as u8;
    let channels = AC3_CHANNELS[usize::from(acmod)] + lfeon;
    let bit_rate_code = (frmsizecod >> 1) as u32;
    let packed = (fscod as u32) << 22
        | u32::from(bsid) << 17
        | u32::from(bsmod) << 14
        | u32::from(acmod) << 11
        | u32::from(lfeon) << 10
        | bit_rate_code << 5;
    Some(Ac3Frame {
        length,
        rate: AC3_RATES[fscod],
        channels,
        dac3: [(packed >> 16) as u8, (packed >> 8) as u8, packed as u8],
    })
}

struct Eac3Frame {
    /// A dependent substream, or an independent one other than the first.
    extra: bool,
    length: usize,
    rate: u32,
    samples: u32,
    channels: u8,
    dec3: [u8; 5],
}

fn parse_eac3_header(b: &[u8]) -> Option<Eac3Frame> {
    if b.len() < 6 || b[0] != 0x0b || b[1] != 0x77 {
        return None;
    }
    let bsid = b[5] >> 3;
    if bsid <= 10 || bsid > 16 {
        return None;
    }
    let frmsiz = usize::from(b[2] & 0x07) << 8 | usize::from(b[3]);
    let length = (frmsiz + 1) * 2;
    let fscod = b[4] >> 6;
    let (rate, blocks) = if fscod == 3 {
        let fscod2 = usize::from((b[4] >> 4) & 0x03);
        if fscod2 >= 3 {
            return None;
        }
        (EAC3_HALF_RATES[fscod2], 6_u32)
    } else {
        let numblkscod = usize::from((b[4] >> 4) & 0x03);
        (AC3_RATES[usize::from(fscod)], [1, 2, 3, 6][numblkscod])
    };
    let samples = blocks * 256;
    let acmod = (b[4] >> 1) & 0x07;
    let lfeon = b[4] & 0x01;
    let channels = AC3_CHANNELS[usize::from(acmod)] + lfeon;
    // data_rate is in kbps (13 bits); 8 bits/byte * rate / samples / 1000.
    let data_rate =
        ((length as u64 * u64::from(rate)) / (u64::from(samples) * 125)).min(0x1fff) as u16;
    let hdr = data_rate << 3; // num_ind_sub = 0 (1 independent substream)
    let sub: u32 = u32::from(fscod.min(2)) << 22
        | u32::from(bsid) << 17
        | u32::from(acmod) << 9
        | u32::from(lfeon) << 8;
    let (stream_type, substream) = (b[2] >> 6, b[2] >> 3 & 0x07);
    if stream_type == 3 {
        return None;
    }
    Some(Eac3Frame {
        extra: stream_type == 1 || substream != 0,
        length,
        rate,
        samples,
        channels,
        dec3: [
            (hdr >> 8) as u8,
            hdr as u8,
            (sub >> 16) as u8,
            (sub >> 8) as u8,
            sub as u8,
        ],
    })
}

/// Remove emulation-prevention `0x03` bytes from NAL RBSP payload.
fn strip_epb(payload: &[u8]) -> Vec<u8> {
    let mut plain = Vec::with_capacity(payload.len());
    for byte in payload {
        if *byte == 3 && plain.ends_with(&[0, 0]) {
            continue;
        }
        plain.push(*byte);
    }
    plain
}

/// Width and height from an H.264 sequence parameter set.
fn picture_size(sps: &[u8]) -> Option<(u16, u16)> {
    let plain = strip_epb(sps.get(1..)?);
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

/// Profile, tier, level, chroma, bit depth, and cropped dimensions from an
/// H.265 / HEVC sequence parameter set (ITU-T H.265 §7.3.2.2.1).
fn hevc_sps_info(sps: &[u8]) -> Option<HevcSps> {
    let plain = strip_epb(sps.get(2..)?);
    let mut bits = Bits {
        data: &plain,
        at: 0,
    };
    let _vps_id = bits.read(4)?;
    let max_sub_layers_minus1 = bits.read(3)? as usize;
    let _temporal_id_nesting = bits.read(1)?;

    // profile_tier_level(1, max_sub_layers_minus1)
    let profile_space = bits.read(2)? as u8;
    let tier_flag = bits.read(1)? as u8;
    let profile_idc = bits.read(5)? as u8;
    let profile_compat = bits.read(32)? as u32;
    let mut constraint_flags = [0u8; 6];
    for byte in &mut constraint_flags {
        *byte = bits.read(8)? as u8;
    }
    let level_idc = bits.read(8)? as u8;

    if max_sub_layers_minus1 > 0 {
        let mut sub_profile = [false; 8];
        let mut sub_level = [false; 8];
        for i in 0..max_sub_layers_minus1.min(7) {
            sub_profile[i] = bits.read(1)? == 1;
            sub_level[i] = bits.read(1)? == 1;
        }
        for _ in max_sub_layers_minus1..8 {
            bits.read(2)?;
        }
        for i in 0..max_sub_layers_minus1.min(7) {
            if sub_profile[i] {
                bits.skip(88)?;
            }
            if sub_level[i] {
                bits.skip(8)?;
            }
        }
    }

    let _sps_id = bits.golomb()?;
    let chroma_format = bits.golomb()? as u8;
    let separate_colour_plane = if chroma_format == 3 {
        bits.read(1)? == 1
    } else {
        false
    };
    let pic_width = bits.golomb()?;
    let pic_height = bits.golomb()?;
    let mut crop = [0u64; 4];
    if bits.read(1)? == 1 {
        for side in &mut crop {
            *side = bits.golomb()?;
        }
    }
    let bit_depth_luma_minus8 = bits.golomb()? as u8;
    let bit_depth_chroma_minus8 = bits.golomb()? as u8;

    let (sub_w, sub_h) = if separate_colour_plane {
        (1, 1)
    } else {
        match chroma_format {
            1 => (2, 2),
            2 => (2, 1),
            _ => (1, 1),
        }
    };
    let width = pic_width.checked_sub((crop[0] + crop[1]) * sub_w)?;
    let height = pic_height.checked_sub((crop[2] + crop[3]) * sub_h)?;
    Some(HevcSps {
        width: width.try_into().ok()?,
        height: height.try_into().ok()?,
        profile_space,
        tier_flag,
        profile_idc,
        profile_compat,
        constraint_flags,
        level_idc,
        chroma_format,
        bit_depth_luma_minus8,
        bit_depth_chroma_minus8,
    })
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

    fn skip(&mut self, count: usize) -> Option<()> {
        if self.at + count > self.data.len() * 8 {
            return None;
        }
        self.at += count;
        Some(())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::mp4;

    fn ts_packet(pid: u16, start: bool, payload: &[u8]) -> [u8; PACKET] {
        let mut pkt = [0xffu8; PACKET];
        pkt[0] = 0x47;
        pkt[1] = if start { 0x40 } else { 0 } | ((pid >> 8) as u8 & 0x1f);
        pkt[2] = pid as u8;
        let max_payload = PACKET - 4;
        if payload.len() >= max_payload {
            pkt[3] = 0x10;
            pkt[4..].copy_from_slice(&payload[..max_payload]);
        } else {
            let pad = max_payload - payload.len();
            if pad == 1 {
                pkt[3] = 0x30;
                pkt[4] = 0;
                pkt[5..5 + payload.len()].copy_from_slice(payload);
            } else {
                pkt[3] = 0x30;
                pkt[4] = (pad - 1) as u8;
                pkt[5] = 0;
                pkt[4 + pad..].copy_from_slice(payload);
            }
        }
        pkt
    }

    fn pat_packet(pmt_pid: u16) -> [u8; PACKET] {
        // pointer=0, table_id=0, section_length=13 (9 header/entry + 4 CRC)
        let mut sec = vec![0x00, 0x00, 0xb0, 0x0d, 0x00, 0x01, 0xc1, 0x00, 0x00];
        sec.extend([
            0x00,
            0x01,
            0xe0 | ((pmt_pid >> 8) as u8 & 0x1f),
            pmt_pid as u8,
        ]);
        sec.extend([0, 0, 0, 0]); // dummy CRC
        ts_packet(0, true, &sec)
    }

    fn pmt_packet(pmt_pid: u16, streams: &[(u8, u16, &[u8])]) -> [u8; PACKET] {
        let mut entries = Vec::new();
        for &(stream_type, pid, desc) in streams {
            entries.push(stream_type);
            entries.push(0xe0 | ((pid >> 8) as u8 & 0x1f));
            entries.push(pid as u8);
            entries.push(0xf0 | ((desc.len() >> 8) as u8 & 0x0f));
            entries.push(desc.len() as u8);
            entries.extend(desc);
        }
        let section_len = 9 + entries.len() + 4;
        let mut sec = vec![
            0x00,
            0x02,
            0xb0 | ((section_len >> 8) as u8 & 0x0f),
            section_len as u8,
            0x00,
            0x01,
            0xc1,
            0x00,
            0x00,
            0xe1,
            0x00,
            0xf0,
            0x00,
        ];
        sec.extend(entries);
        sec.extend([0, 0, 0, 0]);
        ts_packet(pmt_pid, true, &sec)
    }

    fn pes_packets(pid: u16, stream_id: u8, pts: i64, body: &[u8]) -> Vec<u8> {
        let mut pes = vec![0, 0, 1, stream_id, 0, 0, 0x80, 0x80, 5];
        let p = pts as u64;
        pes.push(0x21 | (((p >> 30) as u8 & 0x07) << 1));
        pes.push((p >> 22) as u8);
        pes.push(0x01 | (((p >> 15) as u8 & 0x7f) << 1));
        pes.push((p >> 7) as u8);
        pes.push(0x01 | (((p as u8) & 0x7f) << 1));
        pes.extend(body);

        let mut out = Vec::new();
        let mut first = true;
        for chunk in pes.chunks(PACKET - 4) {
            out.extend(ts_packet(pid, first, chunk));
            first = false;
        }
        out
    }

    struct BitWriter {
        buf: Vec<u8>,
        cur: u8,
        bits: u8,
    }

    impl BitWriter {
        fn new() -> Self {
            Self {
                buf: Vec::new(),
                cur: 0,
                bits: 0,
            }
        }

        fn write(&mut self, value: u64, count: u8) {
            for i in (0..count).rev() {
                self.cur = (self.cur << 1) | (((value >> i) & 1) as u8);
                self.bits += 1;
                if self.bits == 8 {
                    self.buf.push(self.cur);
                    self.cur = 0;
                    self.bits = 0;
                }
            }
        }

        fn golomb(&mut self, value: u64) {
            let code = value + 1;
            let len = 64 - code.leading_zeros() as u8;
            self.write(0, len - 1);
            self.write(code, len);
        }

        fn finish(mut self) -> Vec<u8> {
            if self.bits > 0 {
                self.buf.push(self.cur << (8 - self.bits));
            }
            self.buf
        }
    }

    fn sample_hevc_sps(width: u64, height: u64) -> Vec<u8> {
        let mut w = BitWriter::new();
        w.write(0, 4); // vps_id
        w.write(0, 3); // max_sub_layers_minus1
        w.write(1, 1); // temporal_id_nesting
        w.write(0, 2); // profile_space
        w.write(0, 1); // tier_flag
        w.write(1, 5); // Main profile
        w.write(0x6000_0000, 32); // profile_compatibility_flags
        w.write(0xb000_0000_0000, 48); // constraint_indicator_flags
        w.write(120, 8); // level 4.0
        w.golomb(0); // sps_id
        w.golomb(1); // chroma 4:2:0
        w.golomb(width);
        w.golomb(height);
        w.write(0, 1); // no conformance window crop
        w.golomb(0); // bit_depth_luma_minus8
        w.golomb(0); // bit_depth_chroma_minus8
        let mut nal = vec![33 << 1, 1]; // NAL type 33 (SPS)
        nal.extend(w.finish());
        nal
    }

    fn mp3_frame_48k_128k() -> Vec<u8> {
        // MPEG-1 Layer III, 128 kbps, 48 kHz, stereo, no padding => 144*128000/48000 = 384 bytes
        let mut frame = vec![0x55u8; 384];
        frame[0] = 0xff;
        frame[1] = 0xfb; // sync + MPEG-1 (11) + Layer III (01) + no CRC (1)
        frame[2] = 0x94; // bitrate_idx=9 (128k), sr_idx=1 (48k), pad=0
        frame[3] = 0x00; // stereo
        frame
    }

    fn ac3_frame_48k_384k() -> Vec<u8> {
        // fscod=0 (48kHz), frmsizecod=28 (768 words = 1536 bytes), bsid=8, bsmod=0, acmod=7 (5ch), lfeon=1 (5.1)
        let mut frame = vec![0x22u8; 1536];
        frame[0] = 0x0b;
        frame[1] = 0x77;
        frame[4] = 28; // fscod=0, frmsizecod=28
        frame[5] = 8 << 3; // bsid=8, bsmod=0
                           // acmod=7 (111), cmixlev (2b)=00, surmixlev (2b)=00, lfeon (1b)=1 => 1110_0001 = 0xe1
        frame[6] = 0xe1;
        frame[7] = 0x00;
        frame
    }

    fn eac3_frame_48k() -> Vec<u8> {
        // frmsiz=191 => (191+1)*2 = 384 bytes; fscod=0 (48kHz), numblkscod=3 (6 blocks = 1536 samples),
        // acmod=7 (5ch), lfeon=1 (5.1), bsid=16
        let mut frame = vec![0x33u8; 384];
        frame[0] = 0x0b;
        frame[1] = 0x77;
        frame[2] = 0x00; // strmtyp=0, substreamid=0, frmsiz hi=0
        frame[3] = 191; // frmsiz lo=191
        frame[4] = (0 << 6) | (3 << 4) | (7 << 1) | 1;
        frame[5] = 16 << 3; // bsid=16
        frame
    }

    #[test]
    fn hevc_and_ac3_ts_muxes_to_valid_mp4() {
        let vps = vec![32 << 1, 1, 0x0c, 0x01, 0xff, 0xff];
        let sps = sample_hevc_sps(1920, 1080);
        let pps = vec![34 << 1, 1, 0xc1, 0x72, 0xb4];
        let idr = vec![19 << 1, 1, 0xaa, 0xbb, 0xcc];

        let mut video_body = Vec::new();
        for nal in [&vps, &sps, &pps, &idr] {
            video_body.extend([0, 0, 0, 1]);
            video_body.extend(nal);
        }

        let mut ts = Vec::new();
        ts.extend(pat_packet(0x1000));
        // H.265 (0x24) on PID 0x100 + DVB private AC-3 (0x06, tag 0x6a) on PID 0x101
        ts.extend(pmt_packet(
            0x1000,
            &[(0x24, 0x100, &[]), (0x06, 0x101, &[0x6a, 0x00])],
        ));
        ts.extend(pes_packets(0x100, 0xe0, 90_000, &video_body));
        ts.extend(pes_packets(0x101, 0xbd, 90_000, &ac3_frame_48k_384k()));

        assert_eq!(has_picture(&ts), Some(true));

        let dir = tempfile::tempdir().unwrap();
        let piece_path = dir.path().join("seg.ts");
        std::fs::write(&piece_path, &ts).unwrap();

        let mut demuxer = Demuxer::new(&dir.path().join("out.es")).unwrap();
        demuxer.piece(&piece_path, false).unwrap();
        let tracks = demuxer.finish(true).unwrap();
        assert_eq!(tracks.len(), 2);
        assert_eq!(
            tracks[0].kind,
            TrackKind::Video {
                width: 1920,
                height: 1080
            }
        );
        assert!(tracks[0].entry.windows(4).any(|w| w == b"hvc1"));
        assert!(tracks[0].entry.windows(4).any(|w| w == b"hvcC"));
        assert_eq!(tracks[1].kind, TrackKind::Audio);
        assert_eq!(tracks[1].timescale, 48_000);
        assert!(tracks[1].entry.windows(4).any(|w| w == b"ac-3"));
        assert!(tracks[1].entry.windows(4).any(|w| w == b"dac3"));

        let mut mp4_file = File::create(dir.path().join("out.mp4")).unwrap();
        let written = mp4::write(&tracks, &mut mp4_file, &|| false).unwrap();
        assert!(written > 0);
    }

    #[test]
    fn mp3_and_eac3_ts_demux_cleanly() {
        for (stream_type, desc, body, expected_box) in [
            (0x03u8, &[][..], mp3_frame_48k_128k(), b"mp4a"),
            (0x87u8, &[][..], eac3_frame_48k(), b"ec-3"),
            (0x06u8, &[0x7a, 0x00][..], eac3_frame_48k(), b"ec-3"),
        ] {
            let mut ts = Vec::new();
            ts.extend(pat_packet(0x1000));
            ts.extend(pmt_packet(0x1000, &[(stream_type, 0x101, desc)]));
            ts.extend(pes_packets(0x101, 0xc0, 0, &body));

            assert_eq!(has_picture(&ts), Some(false));

            let dir = tempfile::tempdir().unwrap();
            let piece_path = dir.path().join("seg.ts");
            std::fs::write(&piece_path, &ts).unwrap();

            let mut demuxer = Demuxer::new(&dir.path().join("out.es")).unwrap();
            demuxer.piece(&piece_path, false).unwrap();
            let tracks = demuxer.finish(true).unwrap();
            assert_eq!(tracks.len(), 1);
            assert_eq!(tracks[0].kind, TrackKind::Audio);
            assert_eq!(tracks[0].timescale, 48_000);
            assert!(tracks[0].entry.windows(4).any(|w| w == expected_box));

            let mut mp4_file = File::create(dir.path().join("out.mp4")).unwrap();
            let written = mp4::write(&tracks, &mut mp4_file, &|| false).unwrap();
            assert!(written > 0);
        }
    }

    #[test]
    fn eac3_extra_substreams_do_not_stretch_the_sound() {
        let main = eac3_frame_48k();
        let mut dependent = main.clone();
        dependent[2] = 0x40; // strmtyp=1
        let mut second_programme = main.clone();
        second_programme[2] = 1 << 3; // substreamid=1

        let dir = tempfile::tempdir().unwrap();
        let mut demuxer = Demuxer::new(&dir.path().join("out.es")).unwrap();
        for _ in 0..10 {
            let body = [&main[..], &dependent, &second_programme].concat();
            demuxer.sound_eac3(None, &body).unwrap();
        }
        let tracks = demuxer.finish(true).unwrap();
        assert_eq!(tracks[0].samples.len(), 10);
        let length: u32 = tracks[0].samples.iter().map(|s| s.duration).sum();
        assert_eq!(length, 10 * 1536);
    }

    #[test]
    fn aac_wins_over_ac3_in_the_same_language() {
        const VIE: &[u8] = &[0x0a, 4, b'v', b'i', b'e', 0];
        const ENG: &[u8] = &[0x0a, 4, b'e', b'n', b'g', 0];
        let pick = |streams: &[(u8, u16, &[u8])]| {
            let mut programs = Programs::default();
            for packet in [pat_packet(0x1000), pmt_packet(0x1000, streams)] {
                let (pid, _, _, payload) = parse_packet(&packet).unwrap();
                programs.read(pid, payload);
            }
            programs.streams
        };
        let picture = (0x100, Codec::H264);
        // AC-3 first, AAC of the same language after it.
        for tag in [&[][..], VIE] {
            assert_eq!(
                pick(&[(0x1b, 0x100, &[]), (0x81, 0x101, tag), (0x0f, 0x102, tag)]),
                [picture, (0x102, Codec::Aac)]
            );
        }
        // Another language does not replace the first one.
        assert_eq!(
            pick(&[(0x1b, 0x100, &[]), (0x81, 0x101, VIE), (0x0f, 0x102, ENG)]),
            [picture, (0x101, Codec::Ac3)]
        );
        // Two AAC streams: still the first.
        assert_eq!(
            pick(&[(0x0f, 0x101, VIE), (0x0f, 0x102, VIE)]),
            [(0x101, Codec::Aac)]
        );
    }

    #[test]
    fn a_picture_that_cannot_be_read_is_an_error() {
        // A picture slice, but no parameter sets that describe it.
        let mut body = vec![0, 0, 0, 1];
        body.extend([19 << 1, 1, 0xaa, 0xbb, 0xcc]);
        let mut ts = Vec::new();
        ts.extend(pat_packet(0x1000));
        ts.extend(pmt_packet(
            0x1000,
            &[(0x24, 0x100, &[]), (0x87, 0x101, &[])],
        ));
        ts.extend(pes_packets(0x100, 0xe0, 90_000, &body));
        ts.extend(pes_packets(0x101, 0xbd, 90_000, &eac3_frame_48k()));
        let dir = tempfile::tempdir().unwrap();
        let piece = dir.path().join("seg.ts");
        std::fs::write(&piece, &ts).unwrap();
        let read = |picture| {
            let mut demuxer = Demuxer::new(&dir.path().join("out.es")).unwrap();
            demuxer.piece(&piece, false).unwrap();
            demuxer.finish(picture)
        };
        assert!(read(true).is_err());
        // Someone who only wants the sound still gets it.
        assert_eq!(read(false).unwrap().len(), 1);
    }
}
