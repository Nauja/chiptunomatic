use crate::plugin::instruments::stem;
use crate::plugin::{
    overlay_samples, BassPattern, BassTone, ChordShape, Levels, Plugin, SampleStepConfig,
    SectionDef, SectionKind, Shape, Space, StemMask, String, Tape, Vec, FILL_KICK, FILL_SNARE,
};
use crate::random::mix64;
use crate::synth::{
    envelope, high_pass, low_pass, midi_to_hz, pitch_sweep_sine, sine, snare_noise,
};
use crate::{BassNote, ChordNote, DrumPattern, DrumStep, MelodyNote, StemSample};

pub const KOTO_BPM_BASE: i32 = 86;
pub const KOTO_BPM_VARIATION: i32 = 18; // (seed >> 8) % 18 → 0..17, centre at 9 → 77–94 BPM

/// Hirajoshi, the usual tuning of the koto and the scale of "Sakura": root, M2, m3, P5, m6.
pub const KOTO_SCALE: [u8; 5] = [0, 2, 3, 7, 8];

/// Strings picked by the second koto on each degree of [`KOTO_SCALE`], all from the scale.
pub const KOTO_CHORDS: [ChordShape; 5] = [
    shape("m", [0, 3, 7, 14]),
    shape("sus4", [0, 5, 6, 12]),
    shape("maj7", [0, 4, 11, 12]),
    shape("sus4", [0, 5, 7, 12]),
    shape("maj7", [0, 4, 7, 11]),
];

const fn shape(suffix: &'static str, intervals: [u8; 4]) -> ChordShape {
    ChordShape { suffix, intervals }
}

/// Slow movements around the tonic, as degrees of [`KOTO_SCALE`]. Only on those having a fifth.
pub const KOTO_CHORD_PROGRESSIONS: [[usize; 4]; 6] = [
    [0, 0, 4, 3], // i – i – VI – v
    [0, 4, 0, 3], // i – VI – i – v
    [0, 3, 4, 3], // i – v – VI – v
    [0, 4, 3, 0], // i – VI – v – i
    [0, 0, 3, 4], // i – i – v – VI
    [4, 3, 0, 0], // VI – v – i – i
];

/// Order of the strings in the eight strokes of a bar of accompaniment, from low to high.
const ARPEGGIOS: [[usize; 8]; 3] = [
    [0, 2, 1, 3, 2, 1, 3, 2],
    [0, 1, 2, 3, 0, 1, 2, 3],
    [0, 3, 2, 1, 0, 2, 3, 1],
];

/// Large taiko: few strokes, with silence around them.
const TAIKO: [[u8; 16]; 4] = [
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0],
];

/// Small, tight taiko.
const SHIME: [[u8; 16]; 4] = [
    [0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0],
    [0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0],
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0],
];

/// Seconds a string keeps ringing after the next one is plucked.
const RING: f64 = 0.7;

/// Koto ensemble: two kotos, a bass koto, a shakuhachi and sparse taiko, 77–94 BPM
#[derive(Debug, Clone)]
pub struct KotoPlugin {}

impl Plugin for KotoPlugin {
    fn mode(&self) -> &'static str {
        "koto"
    }

    fn mode_string(&self) -> String {
        String::from("koto")
    }

    fn scale(&self) -> &[u8] {
        &KOTO_SCALE
    }

    fn has_sfx(&self) -> bool {
        true
    }

    fn chord_progression_from_seed(&self, seed: u32) -> Vec<usize> {
        let idx = (seed as usize) % KOTO_CHORD_PROGRESSIONS.len();
        KOTO_CHORD_PROGRESSIONS[idx].to_vec()
    }

    fn tempo_from_seed(&self, seed: u32) -> i32 {
        let variation = ((seed >> 8) % KOTO_BPM_VARIATION as u32) as i32 - KOTO_BPM_VARIATION / 2;
        KOTO_BPM_BASE + variation // 77–94
    }

    fn chords(&self) -> Option<&'static [ChordShape]> {
        Some(&KOTO_CHORDS)
    }

    /// Always eight strokes, one string each.
    fn comping(&self) -> &'static [&'static [u8]] {
        &[
            &[2, 2, 2, 2, 2, 2, 2, 2],
            &[2, 2, 2, 2, 2, 2, 2, 2],
            &[3, 1, 2, 2, 3, 1, 2, 2],
            &[4, 2, 1, 1, 4, 2, 1, 1],
        ]
    }

    /// Phrases that start with some movement and end on a string left ringing.
    fn rhythms(&self) -> [&'static [&'static [u8]]; 3] {
        [
            &[&[8, 8], &[4, 12], &[6, 2, 8], &[4, 4, 8], &[2, 2, 12]],
            &[
                &[4, 4, 8],
                &[6, 2, 8],
                &[2, 2, 4, 8],
                &[4, 2, 2, 8],
                &[6, 2, 4, 4],
                &[3, 1, 4, 8],
            ],
            &[
                &[2, 2, 2, 2, 8],
                &[1, 1, 2, 4, 8],
                &[4, 1, 1, 2, 4, 4],
                &[2, 2, 2, 2, 4, 4],
                &[3, 1, 2, 2, 8],
            ],
        ]
    }

    fn melody_density(&self) -> f32 {
        0.5
    }

    fn low_bass(&self) -> bool {
        true
    }

    fn bass_patterns(&self) -> &'static [BassPattern] {
        use BassTone::*;
        &[
            &[(8, Root), (8, Fifth)],
            &[(12, Root), (4, Approach)],
            &[(6, Root), (2, Fifth), (8, Octave)],
        ]
    }

    /// A wooden hall.
    fn space(&self) -> Space {
        Space {
            echo: 0.05,
            reverb: 0.42,
        }
    }

    fn tape(&self) -> Option<Tape> {
        Some(Tape {
            wow: 0.0,
            flutter: 0.0,
            cutoff: 14_000.0,
            drive: 1.1,
            duck: 0.0,
        })
    }

    fn shape(&self, kind: SectionKind, progress: f64) -> Shape {
        match kind {
            SectionKind::Outro => Shape {
                volume: (1.0 - progress.powi(3)) as f32,
                brightness: 1.0,
            },
            _ => Shape::default(),
        }
    }

    fn levels(&self) -> Levels {
        Levels {
            voice: 1.35,
            melody: 0.65,
            bass: 0.72,
            drums: 0.85,
            sfx: 1.15,
        }
    }

    /// Strokes getting closer to each other, or a single one and silence.
    fn drum_fills(&self) -> &'static [[u8; 8]] {
        const K: u8 = FILL_KICK;
        const S: u8 = FILL_SNARE;
        &[
            [K, 0, 0, 0, 0, 0, 0, 0],
            [K, 0, 0, 0, K, 0, K, K],
            [K, 0, 0, S, 0, S, S, S],
        ]
    }

    /// Not used: the melody is on the voice stem and the second koto replaces it here.
    fn sample_melody_note(&self, _note: MelodyNote, _sample_rate: u32) -> Vec<StemSample> {
        Vec::new()
    }

    /// One string of the second koto, plucked softly far from the bridge.
    fn sample_chord(&self, note: ChordNote, sample_rate: u32) -> Vec<StemSample> {
        let sr = f64::from(sample_rate);
        let bar = note.index / 8;
        // Mostly the same figure, with another one in the last bar of a phrase
        let figure = if bar % 4 == 3 {
            2
        } else {
            (bar / 16 % 2) as usize
        };
        let string = ARPEGGIOS[figure][(note.index % 8) as usize];
        let mut midi = note.midi[string];
        if string > 0 && midi == note.midi[string - 1] {
            midi += 12.0;
        }
        let samples = pluck(sr, midi_to_hz(midi), note.duration + RING, 1100.0, 0.0, 0.0);
        stem(samples, note.byte_index)
    }

    /// Lead koto, with some of the gestures of its players on long notes.
    fn sample_voice_note(&self, note: MelodyNote, sample_rate: u32) -> Vec<StemSample> {
        let sr = f64::from(sample_rate);
        let hz = midi_to_hz(note.midi);
        let draw = mix64(note.byte_index ^ (note.index << 40));
        let long = note.duration > 0.6;
        // The left hand presses the string behind the bridge: before the stroke, or after it
        let (scoop, vibrato) = match draw % 4 {
            0 if long => (-1.0, 0.18),
            1 | 2 if long => (0.0, 0.22),
            _ => (0.0, 0.0),
        };
        let total = note.duration + RING;
        let mut out = pluck(sr, hz, total, 2600.0, scoop, vibrato);
        // Thumb and finger together on strong notes, an octave apart
        if note.velocity > 0.93 {
            mix_at(
                &mut out,
                0,
                &pluck(sr, hz / 2.0, total, 1800.0, 0.0, 0.0),
                0.45,
            );
        }
        if note.duration > 1.0 {
            match (draw >> 8) % 4 {
                0 => {
                    // The same string again and again, faster and faster
                    let (mut time, mut gap, mut level) = (0.42, 0.30, 0.45);
                    while time < note.duration - 0.05 {
                        let stroke = pluck(sr, hz, total - time, 1900.0, 0.0, 0.0);
                        mix_at(&mut out, (sr * time) as usize, &stroke, level);
                        time += gap;
                        gap = (gap * 0.8f64).max(0.085);
                        level *= 0.93;
                    }
                }
                1 => {
                    // A run down the strings
                    for step in 0..5i32 {
                        let string = note.degree as i32 + 5 - step;
                        let semitones = i32::from(KOTO_SCALE[string.rem_euclid(5) as usize])
                            + 12 * string.div_euclid(5)
                            - i32::from(KOTO_SCALE[note.degree % 5]);
                        let time = note.duration * 0.5 + 0.075 * f64::from(step);
                        let hz = midi_to_hz(note.midi + f64::from(semitones));
                        let stroke = pluck(sr, hz, total - time, 1700.0, 0.0, 0.0);
                        mix_at(&mut out, (sr * time) as usize, &stroke, 0.32);
                    }
                }
                _ => {}
            }
        }
        stem(out, note.byte_index)
    }

    /// Bass koto with 17 thick strings.
    fn sample_bass_note(&self, note: BassNote, sample_rate: u32) -> Vec<StemSample> {
        let sr = f64::from(sample_rate);
        let hz = midi_to_hz(note.midi);
        let mut samples = pluck(sr, hz, note.duration + 0.25, 700.0, 0.0, 0.0);
        let body = sine(sr, hz, note.duration + 0.25, 0.12);
        for (i, (out, s)) in samples.iter_mut().zip(body).enumerate() {
            let t = i as f64 / sr;
            *out += s * ((t / 0.01).min(1.0) * (-1.6 * t).exp()) as f32;
        }
        let samples = envelope(sr, &samples, 0.002, 0.0, 1.0, 0.2);
        stem(samples, note.byte_index)
    }

    /// Shakuhachi following the melody in its own way: a little late, and gliding.
    fn sample_sfx_note(&self, note: MelodyNote, sample_rate: u32) -> Vec<StemSample> {
        if note.velocity <= 0.0 {
            return Vec::new();
        }
        let sr = f64::from(sample_rate);
        stem(
            shakuhachi(sr, midi_to_hz(note.midi), note.duration + 0.08, note.index),
            note.byte_index,
        )
    }

    /// `hat` stands for the wood blocks and `open_hat` for the temple bell.
    fn drum_pattern_from_seed(&self, seed: &[u8; 8]) -> DrumPattern {
        let taiko = TAIKO[seed[0] as usize % TAIKO.len()];
        let shime = SHIME[seed[1] as usize % SHIME.len()];
        let wood = if seed[2] % 2 == 0 { 4 } else { 12 };
        let mut steps = [DrumStep::default(); 16];
        for (offset, step) in steps.iter_mut().enumerate() {
            *step = DrumStep {
                kick: taiko[offset] == 1,
                snare: shime[offset] == 1,
                hat: offset == wood,
                open_hat: false,
                offset,
                roll: 1,
            };
        }
        DrumPattern { steps }
    }

    /// Phrases open with the bell and may end with a light roll.
    fn vary_step(&self, step: &mut DrumStep, bar: u64, draw: u64) {
        if bar % 4 == 0 && step.offset == 0 {
            step.open_hat = true;
        }
        if bar % 4 == 3 && draw % 2 == 0 && step.offset >= 12 {
            step.snare = true;
            step.roll = 2;
        }
    }

    fn sample_step(&self, step: &DrumStep, config: SampleStepConfig, samples: &mut Vec<f32>) {
        let sr = config.sample_rate;
        let offset = config.pattern;
        if step.kick {
            // Large taiko: a deep skin, a second mode, and the thud of the sticks
            let amp = if offset % 8 == 0 { 0.62 } else { 0.42 };
            for (hz, level, duration) in [(66.0, 1.0, 0.45), (104.0, 0.35, 0.22)] {
                let skin = pitch_sweep_sine(sr, hz * 1.3, hz, duration, amp * level, 22.0);
                overlay_samples(
                    &envelope(sr, &skin, 0.002, duration * 0.9, 0.0, duration * 0.08),
                    samples,
                );
            }
            let mut thud = snare_noise(sr, config.random, 0.05, amp * 0.5);
            low_pass(sr, &mut thud, 700.0);
            overlay_samples(&envelope(sr, &thud, 0.0, 0.045, 0.0, 0.005), samples);
        }
        if step.snare {
            // Small taiko, each stroke of a roll louder than the previous one
            let strokes = usize::from(step.roll.max(1));
            let growth = if strokes > 1 {
                0.4 + 0.15 * (offset % 4) as f32
            } else {
                1.0
            };
            let hz = 330.0;
            for i in 0..strokes {
                let amp = 0.17 * growth;
                let skin = pitch_sweep_sine(sr, hz * 1.25, hz, 0.09, amp, 45.0);
                let skin = envelope(sr, &skin, 0.0005, 0.08, 0.0, 0.008);
                let mut stick = snare_noise(sr, config.random, 0.02, amp * 0.5);
                low_pass(sr, &mut stick, 3000.0);
                let start = (sr * config.step_duration * i as f64 / strokes as f64) as usize;
                mix_at(samples, start, &skin, 1.0);
                mix_at(
                    samples,
                    start,
                    &envelope(sr, &stick, 0.0, 0.018, 0.0, 0.002),
                    1.0,
                );
            }
        }
        if step.hat {
            // Wood blocks
            for (hz, level) in [(1020.0, 0.09), (1710.0, 0.04)] {
                let wood = sine(sr, hz, 0.05, level);
                overlay_samples(&envelope(sr, &wood, 0.0005, 0.045, 0.0, 0.004), samples);
            }
        }
        if step.open_hat {
            // Small temple bell, whose partials are not harmonic
            for (hz, level, duration) in [
                (784.0, 0.050, 0.49),
                (2131.0, 0.022, 0.35),
                (4080.0, 0.010, 0.18),
            ] {
                let bell = sine(sr, hz, duration, level);
                overlay_samples(&envelope(sr, &bell, 0.002, duration, 0.0, 0.05), samples);
            }
        }
    }

    /// The koto opens alone. The shakuhachi and the drums only join for the choruses, and the
    /// shakuhachi gets a quiet solo in the middle.
    fn section_defs_from_seed(&self, seed: u32) -> Vec<SectionDef> {
        use SectionKind::*;
        let long = |bit: u32| (seed >> bit) & 1 == 0;
        let section = |kind, beats, lead, strings, drums, shakuhachi| SectionDef {
            kind,
            beats,
            stems: StemMask {
                voice: lead,
                square: strings,
                triangle: strings,
                noise: drums,
                sfx: shakuhachi,
            },
            silence_after: 0.0,
        };
        alloc::vec![
            section(
                Intro,
                if long(18) { 16 } else { 8 },
                true,
                false,
                false,
                false
            ),
            section(Verse, 32, true, true, false, false),
            section(Chorus, 32, true, true, true, true),
            section(Bridge, 16, false, true, false, true),
            section(
                Verse,
                if long(16) { 32 } else { 16 },
                true,
                true,
                true,
                false
            ),
            section(Chorus, 32, true, true, true, true),
            section(Outro, 16, true, true, false, false),
        ]
    }
}

/// Add samples to others from a position, without going past the end.
fn mix_at(out: &mut [f32], start: usize, samples: &[f32], level: f32) {
    for (out, s) in out.iter_mut().skip(start).zip(samples) {
        *out += s * level;
    }
}

/// String of a koto. `tone` is the cutoff of its body, `scoop` how far in semitones the pitch
/// starts from the note, and `vibrato` the depth of the vibrato in semitones.
///
/// Adds up the modes of a string plucked at a ninth of its length, the high ones dying first.
fn pluck(sr: f64, hz: f64, duration: f64, tone: f64, scoop: f64, vibrato: f64) -> Vec<f32> {
    /// Samples between two updates of the pitch.
    const BLOCK: usize = 32;
    let tau = core::f64::consts::TAU;
    let count = (sr * duration) as usize;
    let mut out = alloc::vec![0.0f32; count];

    let bent = scoop != 0.0 || vibrato != 0.0;
    let bends: Vec<f64> = (0..count / BLOCK + 1)
        .map(|block| {
            if !bent {
                return 1.0;
            }
            let t = (block * BLOCK) as f64 / sr;
            let shake = ((t - 0.2) * 3.0).clamp(0.0, 1.0) * (tau * 5.0 * t).sin();
            let bend = scoop * (-t / 0.07).exp() + vibrato * shake;
            (bend * core::f64::consts::LN_2 / 12.0).exp()
        })
        .collect();

    // High strings are shorter and ring less
    let damping = 1.2 * (hz / 220.0).powf(0.4);
    for n in 1..=14 {
        let n = f64::from(n);
        let frequency = hz * n * (1.0 + 0.0002 * n * n).sqrt();
        if frequency > sr * 0.4 {
            break;
        }
        let body = 1.0 / (1.0 + (frequency / tone).powi(2));
        let level = 0.5 * (n * core::f64::consts::PI / 9.0).sin() / n * body;
        let decay = (-damping * (1.0 + 0.35 * n + 0.05 * n * n) / sr).exp();
        // A rotating vector is much faster than computing sines
        let (mut x, mut y) = (level, 0.0);
        let (mut cos, mut sin) = (0.0, 0.0);
        for (block, samples) in out.chunks_mut(BLOCK).enumerate() {
            if bent || block == 0 {
                let step = tau * frequency * bends[block] / sr;
                (cos, sin) = (step.cos() * decay, step.sin() * decay);
            }
            for sample in samples {
                *sample += y as f32;
                (x, y) = (x * cos - y * sin, x * sin + y * cos);
            }
        }
    }

    // The ivory pick touching the string
    let mut pick: Vec<f32> = (0..((sr * 0.008) as usize).min(count) as u64)
        .map(|i| (mix64(i) >> 40) as f32 / (1u32 << 23) as f32 - 1.0)
        .collect();
    low_pass(sr, &mut pick, tone * 1.5);
    mix_at(
        &mut out,
        0,
        &envelope(sr, &pick, 0.001, 0.006, 0.0, 0.001),
        0.07,
    );
    envelope(sr, &out, 0.0008, 0.0, 1.0, RING * 0.8)
}

/// Bamboo flute: much breath, notes reached from below, and a vibrato made with the head.
fn shakuhachi(sr: f64, hz: f64, duration: f64, seed: u64) -> Vec<f32> {
    let tau = core::f64::consts::TAU;
    let count = (sr * duration) as usize;
    let mut breath: Vec<f32> = (0..count as u64)
        .map(|i| (mix64((seed << 32) ^ i) >> 40) as f32 / (1u32 << 23) as f32 - 1.0)
        .collect();
    low_pass(sr, &mut breath, 1800.0);
    high_pass(sr, &mut breath, 400.0);
    let mut phase = 0.0;
    let raw: Vec<f32> = breath
        .iter()
        .enumerate()
        .map(|(i, noise)| {
            let t = i as f64 / sr;
            let depth = ((t - 0.3) * 1.5).clamp(0.0, 1.0);
            let shake = depth * (tau * (4.2 + 0.8 * depth) * t).sin();
            let bend = 1.0 - 0.045 * (-t / 0.05).exp() + 0.007 * shake;
            phase += tau * hz * bend / sr;
            let tone = phase.sin() + 0.22 * (2.0 * phase).sin() + 0.07 * (3.0 * phase).sin();
            let air = 0.22 + 0.7 * (-t / 0.05).exp();
            let level = 1.0 + 0.15 * shake;
            (0.13 * level * (tone + air * f64::from(*noise))) as f32
        })
        .collect();
    envelope(sr, &raw, 0.07, 0.1, 0.85, 0.12)
}
