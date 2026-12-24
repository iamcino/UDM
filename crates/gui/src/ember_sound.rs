//! What charcoal sounds like: dry ticks when it cracks, a low warm breath
//! when it burns well, and a hiss when it is put out.
//!
//! Computed, so there is no audio file to ship. Mono, 48 kHz, as loud as the
//! kit makes its own materials.

use std::f32::consts::{PI, TAU};

use cino_ui::sound::{loudness, Cue, RATE};

struct Dice(u32);

impl Dice {
    /// 0 to 1.
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32
    }

    /// -1 to 1.
    fn noise(&mut self) -> f32 {
        self.roll() * 2.0 - 1.0
    }
}

/// Lets a band of the noise through.
#[derive(Default)]
struct Band {
    low: f32,
    mid: f32,
}

impl Band {
    fn pass(&mut self, x: f32, at: f32, q: f32) -> f32 {
        let g = (PI * (at / RATE).min(0.45)).tan();
        let k = 1.0 / q;
        let high = (x - (k + g) * self.mid - self.low) / (1.0 + g * (k + g));
        let v = g * high + self.mid;
        let l = g * v + self.low;
        self.mid = g * high + v;
        self.low = g * v + l;
        v * k
    }
}

struct Fire {
    out: Vec<f32>,
    dice: Dice,
}

impl Fire {
    fn add(&mut self, from: f32, long: f32, mut f: impl FnMut(f32, &mut Dice) -> f32) {
        let start = (from * RATE) as usize;
        let count = (long * RATE) as usize;
        if self.out.len() < start + count {
            self.out.resize(start + count, 0.0);
        }
        for k in 0..count {
            self.out[start + k] += f(k as f32 / RATE, &mut self.dice);
        }
    }

    /// The crust splits: a click of a few thousandths of a second, and the
    /// hollow lump behind it.
    fn tick(&mut self, from: f32, pitch: f32, strength: f32) {
        let (mut sharp, mut hollow) = (Band::default(), Band::default());
        let near = 0.9 + 0.2 * self.dice.roll();
        self.add(from, 0.05, |t, dice| {
            let burst = dice.noise() * (-t / 0.0016).exp();
            let click = sharp.pass(burst, 2900.0 * pitch * near, 1.6);
            let body = hollow.pass(burst, 760.0 * pitch * near, 7.0) * 2.2;
            (click + body) * strength
        });
    }

    /// Small cracks here and there, fewer and fewer.
    fn crackle(&mut self, from: f32, long: f32, count: usize, strength: f32) {
        for _ in 0..count {
            let at = self.dice.roll().powf(1.6);
            let pitch = 0.8 + 1.5 * self.dice.roll();
            let how = strength * (0.25 + 0.75 * self.dice.roll()) * (1.0 - 0.6 * at);
            self.tick(from + at * long, pitch, how);
        }
    }

    /// The fire draws air: low, soft, without an edge.
    fn breath(&mut self, from: f32, long: f32, strength: f32) {
        let mut band = Band::default();
        self.add(from, long, |t, dice| {
            let u = t / long;
            let swell = (PI * u.powf(0.7)).sin().powi(2);
            band.pass(dice.noise(), 210.0 + 120.0 * swell, 0.9) * swell * strength
        });
    }

    /// A warm note, as from an iron stove: a soft start and few overtones.
    fn glow(&mut self, from: f32, step: f32, long: f32, strength: f32) {
        let pitch = 262.0 * step;
        self.add(from, long, |t, _| {
            let shape = (1.0 - (-t / 0.012).exp()) * (-t / (long * 0.26)).exp();
            let shape = shape * (1.0 - (t / long).powi(3));
            let tone = (TAU * pitch * t).sin()
                + 0.34 * (TAU * pitch * 2.0 * t).sin() * (-t / 0.09).exp()
                + 0.12 * (TAU * pitch * 3.01 * t).sin() * (-t / 0.04).exp();
            tone * shape * strength
        });
    }

    /// Water on the coal.
    fn quench(&mut self, from: f32, long: f32, strength: f32) {
        let (mut high, mut low) = (Band::default(), Band::default());
        self.add(from, long, |t, dice| {
            let u = t / long;
            let shape = (u / 0.05).min(1.0) * (1.0 - u).powi(2);
            let raw = dice.noise();
            let steam = high.pass(raw, 5200.0 * 0.28f32.powf(u), 0.8);
            let boil = low.pass(raw, 900.0 - 500.0 * u, 1.2);
            (steam + 0.7 * boil) * shape * strength
        });
    }
}

/// How loud each cue is, in dB below full scale, the same as in the kit.
fn level(cue: Cue) -> f32 {
    match cue {
        Cue::Step => -39.0,
        Cue::Release => -38.0,
        Cue::Press | Cue::Select | Cue::Lift => -35.0,
        Cue::On | Cue::Off | Cue::Drop | Cue::Open | Cue::Close => -32.5,
        Cue::Vietnamese | Cue::Mixed | Cue::English | Cue::Delete => -30.0,
        Cue::Update | Cue::Success => -27.0,
        Cue::Warning | Cue::Error | Cue::Notify => -25.0,
    }
}

pub fn render(cue: Cue, variant: u32) -> Vec<f32> {
    let mut fire = Fire {
        out: Vec::new(),
        dice: Dice(0x9E37_79B9 ^ (variant * 7919 + cue as u32 * 131 + 77)),
    };
    // What a sound means is in how it moves: up is good, down is not.
    match cue {
        Cue::Press | Cue::Select => fire.tick(0.0, 1.0, 1.0),
        Cue::Release | Cue::Step => fire.tick(0.0, 1.5, 0.5),
        Cue::On | Cue::Lift | Cue::Open => {
            fire.tick(0.0, 0.9, 0.8);
            fire.tick(0.055, 1.5, 0.5);
            fire.breath(0.0, 0.22, 0.25);
        }
        Cue::Off | Cue::Drop | Cue::Close => {
            fire.tick(0.0, 1.2, 0.6);
            fire.tick(0.06, 0.6, 0.8);
        }
        Cue::Delete => {
            fire.crackle(0.0, 0.10, 5, 0.6);
            fire.quench(0.03, 0.24, 0.35);
        }
        Cue::Success | Cue::Vietnamese | Cue::Mixed | Cue::English | Cue::Update => {
            fire.breath(0.0, 0.70, 0.45);
            fire.crackle(0.0, 0.42, 7, 0.55);
            fire.glow(0.02, 1.0, 0.42, 0.22);
            fire.glow(0.13, 1.26, 0.46, 0.24);
            fire.glow(0.25, 1.5, 0.52, 0.30);
        }
        Cue::Notify => {
            fire.tick(0.0, 1.0, 0.7);
            fire.crackle(0.05, 0.25, 3, 0.35);
            fire.glow(0.02, 1.0, 0.40, 0.28);
            fire.glow(0.16, 1.5, 0.55, 0.34);
        }
        Cue::Warning => {
            fire.tick(0.0, 1.1, 1.0);
            fire.glow(0.01, 1.19, 0.30, 0.30);
            fire.tick(0.13, 0.9, 0.9);
            fire.glow(0.14, 1.0, 0.42, 0.34);
        }
        Cue::Error => {
            fire.tick(0.0, 0.7, 0.9);
            fire.glow(0.0, 0.84, 0.26, 0.40);
            fire.quench(0.07, 0.52, 0.55);
            fire.glow(0.12, 0.63, 0.42, 0.46);
        }
    }
    let mut out = fire.out;
    // Nothing below what a small speaker can give.
    let (mut before, mut kept) = (0.0, 0.0);
    for v in &mut out {
        let y = *v - before + 0.988 * kept;
        (before, kept) = (*v, y);
        *v = y;
    }
    let gain = 10f32.powf((level(cue) - loudness(&out)) / 20.0);
    let most = out.iter().fold(0.0, |m: f32, v| m.max(v.abs())) * gain;
    let gain = gain * (0.25 / most.max(0.25));
    let count = out.len();
    for (i, v) in out.iter_mut().enumerate() {
        let ends = (i as f32 / 24.0)
            .min((count - 1 - i) as f32 / 480.0)
            .min(1.0);
        *v *= gain * ends;
    }
    out
}

/// The sound as a WAV file in memory.
pub fn wav(cue: Cue, variant: u32) -> Vec<u8> {
    let sound = render(cue, variant);
    let bytes = sound.len() as u32 * 2;
    let rate = RATE as u32;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1, 0, 1, 0]);
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    for v in sound {
        out.extend(((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_short_and_soft() {
        for i in 0..19 {
            let cue = Cue::from_index(i).unwrap();
            let sound = render(cue, 0);
            assert!(
                sound.iter().all(|v| v.is_finite() && v.abs() <= 0.2501),
                "{cue:?}"
            );
            assert!(sound.len() < RATE as usize, "{cue:?}");
            assert!(sound[0].abs() < 1e-3 && sound[sound.len() - 1].abs() < 1e-3);
            let loud = loudness(&sound);
            assert!((-46.0..=-24.5).contains(&loud), "{cue:?} {loud}");
        }
    }

    #[test]
    fn a_wav_has_its_length_and_presses_differ() {
        let file = wav(Cue::Success, 0);
        let said = u32::from_le_bytes([file[40], file[41], file[42], file[43]]);
        assert_eq!(said as usize, file.len() - 44);
        assert_ne!(render(Cue::Press, 0), render(Cue::Press, 1));
    }
}
