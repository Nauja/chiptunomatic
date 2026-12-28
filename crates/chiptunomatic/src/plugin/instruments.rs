//! Instruments shared by several modes.

use crate::plugin::Vec;
use crate::random::mix64;
use crate::synth::{envelope, karplus_strong, low_pass};
use crate::{MelodyNote, StemSample};

/// Struck metal bar: a pure tone, and an overtone two octaves up that dies quickly.
pub(crate) fn vibraphone(sr: f64, hz: f64, count: usize) -> Vec<f32> {
    let tau = core::f64::consts::TAU;
    let raw: Vec<f32> = (0..count)
        .map(|i| {
            let t = i as f64 / sr;
            let tremolo = 1.0 - 0.12 * (0.5 - 0.5 * (tau * 4.2 * t).cos());
            let bar = (tau * hz * t).sin() * (-1.8 * t).exp();
            let strike = 0.18 * (tau * hz * 4.0 * t).sin() * (-14.0 * t).exp();
            (0.22 * tremolo * (bar + strike)) as f32
        })
        .collect();
    envelope(sr, &raw, 0.006, 0.0, 1.0, 0.08)
}

/// Jazz guitar with the tone knob down, damped by the palm.
pub(crate) fn muted_guitar(sr: f64, hz: f64, duration: f64) -> Vec<f32> {
    let mut string = karplus_strong(sr, hz, duration, 1.3);
    low_pass(sr, &mut string, 1400.0);
    low_pass(sr, &mut string, 2200.0);
    for (i, s) in string.iter_mut().enumerate() {
        *s *= (-2.5 * i as f64 / sr).exp() as f32;
    }
    envelope(sr, &string, 0.002, 0.0, 1.0, 0.06)
}

/// Breathy flute whose vibrato comes in once the note is settled.
pub(crate) fn flute(sr: f64, hz: f64, count: usize, seed: u64) -> Vec<f32> {
    let tau = core::f64::consts::TAU;
    let mut breath: Vec<f32> = (0..count as u64)
        .map(|i| (mix64((seed << 32) ^ i) >> 40) as f32 / (1u32 << 23) as f32 - 1.0)
        .collect();
    low_pass(sr, &mut breath, 2500.0);
    let mut phase = 0.0;
    let raw: Vec<f32> = breath
        .iter()
        .enumerate()
        .map(|(i, noise)| {
            let t = i as f64 / sr;
            let vibrato = 0.006 * ((t - 0.25) * 3.0).clamp(0.0, 1.0) * (tau * 4.8 * t).sin();
            phase += tau * hz * (1.0 + vibrato) / sr;
            let tone = phase.sin() + 0.12 * (2.0 * phase).sin() + 0.04 * (3.0 * phase).sin();
            0.145 * (tone as f32 + 0.10 * noise)
        })
        .collect();
    envelope(sr, &raw, 0.055, 0.1, 0.85, 0.10)
}

/// Key of an electric piano: a warm tone getting purer as it fades, and the ping of the tine.
pub(crate) fn electric_piano(sr: f64, hz: f64, count: usize, amp: f32) -> Vec<f32> {
    let tau = core::f64::consts::TAU;
    (0..count)
        .map(|i| {
            let t = i as f64 / sr;
            let phase = tau * hz * t;
            let brightness = 0.15 + 0.9 * (-3.5 * t).exp();
            let tone = (phase + brightness * phase.sin()).sin();
            // A second, slightly sharp string of sound makes it shimmer
            let chorus = (phase * 1.0018 + 0.2 * phase.sin()).sin();
            let tine = (phase * 7.0).sin() * (-22.0 * t).exp();
            let tremolo = 1.0 - 0.1 * (0.5 - 0.5 * (tau * 3.6 * t).cos());
            let attack = (t / 0.004).min(1.0);
            let level = attack * (-1.1 * t).exp() * tremolo;
            amp * ((0.7 * tone + 0.3 * chorus + 0.07 * tine) * level) as f32
        })
        .collect()
}

pub(crate) fn stem(samples: Vec<f32>, byte_index: u64) -> Vec<StemSample> {
    samples
        .into_iter()
        .map(|value| StemSample { value, byte_index })
        .collect()
}

/// Background noise of a record under one note: hiss, and `crackles` random ticks per second.
pub(crate) fn vinyl(note: &MelodyNote, sample_rate: u32, hiss: f32, crackles: f64) -> Vec<f32> {
    let sr = f64::from(sample_rate);
    // Overlaps the start of the next note, so that the hiss never stops
    let overlap = (sr * 0.04) as usize;
    let total = (sr * note.duration) as usize;

    let mut state = mix64(note.byte_index ^ (note.index << 40));
    let mut draw = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as f32 / 2147483648.0
    };
    let chance = (crackles / sr) as f32;
    let decay = (-1.0 / (sr * 0.0006)).exp() as f32;
    let mut crackle = 0.0f32;
    (0..total + overlap)
        .map(|i| {
            let fade_in = i as f32 / overlap as f32;
            let fade_out = (total + overlap - i) as f32 / overlap as f32;
            if draw() < chance {
                // Mostly tiny ticks, sometimes a pop
                crackle = 0.02 + 0.2 * draw().powi(6);
            }
            crackle *= decay;
            let noise = draw() * 2.0 - 1.0;
            noise * (hiss + crackle) * fade_in.min(fade_out).min(1.0)
        })
        .collect()
}

/// Sound of an early sampler: fewer samples per second, on fewer levels.
pub(crate) fn crunch(sample_rate: f64, samples: &mut [f32], rate: f64, bits: i32) {
    let levels = 2f32.powi(bits - 1);
    let (mut phase, mut held) = (1.0, 0.0);
    for s in samples {
        phase += rate / sample_rate;
        if phase >= 1.0 {
            phase -= 1.0;
            held = (*s * levels).round() / levels;
        }
        *s = held;
    }
}
