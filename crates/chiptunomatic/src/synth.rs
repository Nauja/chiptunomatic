//! Waveforms, envelope, and MIDI → Hz

use alloc::boxed::Box;
use alloc::vec::Vec;

use crate::random::Random;

pub fn midi_to_hz(midi_note: f64) -> f64 {
    440.0 * 2_f64.powf((midi_note - 69.0) / 12.0)
}

/// Correction rounding off a step of a pulse wave (PolyBLEP).
///
/// `phase` is the distance to the step in periods and `dt` the period of one sample. Without
/// it, the harmonics above half the sample rate fold back as inharmonic noise.
fn poly_blep(phase: f64, dt: f64) -> f64 {
    if phase < dt {
        let t = phase / dt;
        2.0 * t - t * t - 1.0
    } else if phase > 1.0 - dt {
        let t = (phase - 1.0) / dt;
        t * t + 2.0 * t + 1.0
    } else {
        0.0
    }
}

/// Band-limited pulse wave whose frequency is a function of time.
///
/// `duty` is the fraction of the period spent high. The offset that asymmetric pulses have is
/// removed, so the wave is centred on zero.
pub fn pulse(
    sample_rate: f64,
    duration: f64,
    amp: f32,
    duty: f64,
    freq: impl Fn(f64) -> f64,
) -> Vec<f32> {
    let n = (sample_rate * duration).floor() as usize;
    let mut phase = 0.0;
    (0..n)
        .map(|i| {
            let dt = (freq(i as f64 / sample_rate) / sample_rate).clamp(1e-9, 0.5);
            let level = if phase < duty { 1.0 } else { -1.0 };
            let falling = phase - duty + if phase < duty { 1.0 } else { 0.0 };
            let value = level + poly_blep(phase, dt) - poly_blep(falling, dt);
            phase += dt;
            if phase >= 1.0 {
                phase -= 1.0;
            }
            amp * (value - (2.0 * duty - 1.0)) as f32
        })
        .collect()
}

/// Square wave; `duty` is the fraction of the period spent high, 0.5 = symmetric.
pub fn square(sample_rate: f64, freq: f64, duration: f64, amp: f32, duty: f64) -> Vec<f32> {
    pulse(sample_rate, duration, amp, duty, |_| freq)
}

pub fn triangle(sample_rate: f64, freq: f64, duration: f64, amp: f32) -> Vec<f32> {
    let n = (sample_rate * duration).floor() as usize;
    let two_pi = 2.0 * core::f64::consts::PI;
    let coef = amp as f64 * (2.0 / core::f64::consts::PI);
    (0..n)
        .map(|i| {
            let t = i as f64 / sample_rate;
            let s = (two_pi * freq * t).sin();
            (coef * s.asin()) as f32
        })
        .collect()
}

pub fn noise_burst(
    sample_rate: f64,
    random: &mut Box<dyn Random>,
    duration: f64,
    amp: f32,
) -> Vec<f32> {
    let n = (sample_rate * duration).floor() as usize;
    (0..n)
        .map(|_| amp * (random.next_float() * 2.0 - 1.0))
        .collect()
}

/// Remove the content below `cutoff` Hz (two one-pole filters in series).
pub fn high_pass(sample_rate: f64, samples: &mut [f32], cutoff: f64) {
    let a = (-2.0 * core::f64::consts::PI * cutoff / sample_rate).exp() as f32;
    for _ in 0..2 {
        let (mut x1, mut y1) = (0.0, 0.0);
        for s in samples.iter_mut() {
            let y = (1.0 + a) * 0.5 * (*s - x1) + a * y1;
            (x1, y1) = (*s, y);
            *s = y;
        }
    }
}

/// Remove the content above `cutoff` Hz (one-pole filter).
pub fn low_pass(sample_rate: f64, samples: &mut [f32], cutoff: f64) {
    let a = (-2.0 * core::f64::consts::PI * cutoff / sample_rate).exp() as f32;
    let mut y = 0.0;
    for s in samples.iter_mut() {
        y = *s * (1.0 - a) + y * a;
        *s = y;
    }
}

/// Noise for hi-hats: only the top of the spectrum, dying out over `duration`.
pub fn hat_noise(
    sample_rate: f64,
    random: &mut Box<dyn Random>,
    duration: f64,
    amp: f32,
) -> Vec<f32> {
    let mut out = noise_burst(sample_rate, random, duration, amp * 1.6);
    high_pass(sample_rate, &mut out, 6500.0);
    let n = out.len().max(1) as f32;
    for (i, s) in out.iter_mut().enumerate() {
        let t = i as f32 / n;
        *s *= (-3.0 * t).exp() * (1.0 - t);
    }
    out
}

/// Noise for snares: no low rumble and less hiss than white noise.
pub fn snare_noise(
    sample_rate: f64,
    random: &mut Box<dyn Random>,
    duration: f64,
    amp: f32,
) -> Vec<f32> {
    let mut out = noise_burst(sample_rate, random, duration, amp * 1.5);
    high_pass(sample_rate, &mut out, 500.0);
    low_pass(sample_rate, &mut out, 9000.0);
    out
}

/// Pure sine wave.
pub fn sine(sample_rate: f64, freq: f64, duration: f64, amp: f32) -> Vec<f32> {
    let n = (sample_rate * duration).floor() as usize;
    let two_pi_f = 2.0 * core::f64::consts::PI * freq;
    (0..n)
        .map(|i| amp * (two_pi_f * (i as f64 / sample_rate)).sin() as f32)
        .collect()
}

/// FM synthesis — simulates electric-piano / rhodes character.
///
/// `mod_ratio`: modulator frequency = `freq * mod_ratio`
/// `mod_index` (β): higher values add harmonic richness (1–3 is a typical electric-piano range)
pub fn fm_sine(
    sample_rate: f64,
    freq: f64,
    duration: f64,
    amp: f32,
    mod_ratio: f64,
    mod_index: f64,
) -> Vec<f32> {
    let n = (sample_rate * duration).floor() as usize;
    let two_pi = 2.0 * core::f64::consts::PI;
    (0..n)
        .map(|i| {
            let t = i as f64 / sample_rate;
            let modulator = mod_index * (two_pi * freq * mod_ratio * t).sin();
            amp * (two_pi * freq * t + modulator).sin() as f32
        })
        .collect()
}

/// Karplus-Strong plucked-string synthesis.
///
/// A delay line one period long is filled with deterministic pseudo-random noise, then every
/// sample is the average of the two leaving the line. The averaging acts as a low-pass filter:
/// the fundamental decays slowly while higher harmonics damp out quickly, mimicking a vibrating
/// string losing energy to friction. Higher notes complete more passes per second and decay
/// faster, as real strings do.
///
/// The loop must last exactly one period to be in tune. The average delays by half a sample, and
/// an all-pass filter provides the fraction of a sample that the delay line cannot.
pub fn karplus_strong(sample_rate: f64, freq: f64, duration: f64, amp: f32) -> Vec<f32> {
    let n = (sample_rate * duration).floor() as usize;
    let period = (sample_rate / freq).max(3.0);
    let len = (period - 0.6).floor() as usize;
    let fraction = period - 0.5 - len as f64;
    let coef = ((1.0 - fraction) / (1.0 + fraction)) as f32;

    // Seeded from the period so identical pitches sound identical,
    // but different pitches produce independent noise bursts.
    let mut lcg: u32 = (len as u32).wrapping_mul(2654435761);
    let mut line: Vec<f32> = (0..len)
        .map(|_| {
            lcg = lcg.wrapping_mul(1664525).wrapping_add(1013904223);
            (lcg >> 16) as f32 / 32768.0 - 1.0
        })
        .collect();
    // Any offset would never decay
    let mean = line.iter().sum::<f32>() / len as f32;
    line.iter_mut().for_each(|s| *s -= mean);

    let (mut previous, mut ap_in, mut ap_out) = (0.0, 0.0, 0.0);
    (0..n)
        .map(|i| {
            let current = line[i % len];
            let average = 0.499 * (current + previous);
            previous = current;
            ap_out = coef * (average - ap_out) + ap_in;
            ap_in = average;
            line[i % len] = ap_out;
            ap_out * amp
        })
        .collect()
}

/// Sine with gentle vibrato — LFO modulates the instantaneous frequency.
///
/// `vib_rate`: LFO oscillation speed in Hz (typical human vibrato: 5–6 Hz).
/// `vib_depth`: fractional pitch deviation (0.015 = ±1.5 %).
/// Uses a phase accumulator so frequency transitions are click-free.
pub fn vibrato_sine(
    sample_rate: f64,
    freq: f64,
    duration: f64,
    amp: f32,
    vib_rate: f64,
    vib_depth: f64,
) -> Vec<f32> {
    let n = (sample_rate * duration).floor() as usize;
    let two_pi = 2.0 * core::f64::consts::PI;
    let sr_recip = 1.0 / sample_rate;
    (0..n)
        .scan(0.0f64, move |phase, i| {
            let t = i as f64 * sr_recip;
            let inst_freq = freq * (1.0 + vib_depth * (two_pi * vib_rate * t).sin());
            *phase += two_pi * inst_freq * sr_recip;
            Some(amp * (*phase).sin() as f32)
        })
        .collect()
}

/// Sine with an exponential pitch sweep — for a punchy lofi kick.
///
/// Frequency decays from `freq_start` toward `freq_end`; `decay_rate` controls how fast
/// (higher = faster sweep; 30.0 reaches ~95 % of the way in 0.1 s).
pub fn pitch_sweep_sine(
    sample_rate: f64,
    freq_start: f64,
    freq_end: f64,
    duration: f64,
    amp: f32,
    decay_rate: f64,
) -> Vec<f32> {
    let n = (sample_rate * duration).floor() as usize;
    let two_pi = 2.0 * core::f64::consts::PI;
    let sr_recip = 1.0 / sample_rate;
    (0..n)
        .scan(0.0f64, move |phase, i| {
            let t = i as f64 * sr_recip;
            let freq = freq_end + (freq_start - freq_end) * (-decay_rate * t).exp();
            *phase += two_pi * freq * sr_recip;
            Some(amp * (*phase).sin() as f32)
        })
        .collect()
}

/// Attack-decay-sustain-release envelope with linear segments.
///
/// The release always fades to silence at the end of the note, whatever stage a short note has
/// reached, so that notes never end with a click.
pub fn envelope(
    sample_rate: f64,
    samples: &[f32],
    attack: f64,
    decay: f64,
    sustain: f32,
    release: f64,
) -> Vec<f32> {
    let n = samples.len();
    let a = ((attack * sample_rate) as usize).min(n);
    let d = (decay * sample_rate) as usize;
    let r = ((release * sample_rate) as usize).min(n / 2);

    samples
        .iter()
        .enumerate()
        .map(|(i, &s)| {
            let level = if i < a {
                i as f32 / a as f32
            } else if i < a + d {
                1.0 + (sustain - 1.0) * (i - a) as f32 / d as f32
            } else {
                sustain
            };
            let fade = if i + r >= n {
                (n - 1 - i) as f32 / r.max(1) as f32
            } else {
                1.0
            };
            s * level * fade
        })
        .collect()
}
