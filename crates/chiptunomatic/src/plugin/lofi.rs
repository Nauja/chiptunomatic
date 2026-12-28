use crate::plugin::instruments::{electric_piano, flute, muted_guitar, stem, vibraphone, vinyl};
use crate::plugin::{
    overlay_samples, BassPattern, BassTone, ChordShape, Levels, Plugin, SampleStepConfig,
    SectionDef, SectionKind, Shape, Space, StemMask, String, Tape, Vec, FILL_HAT, FILL_KICK,
    FILL_SNARE,
};
use crate::random::mix64;
use crate::synth::{
    envelope, hat_noise, low_pass, midi_to_hz, pitch_sweep_sine, sine, snare_noise,
};
use crate::{BassNote, ChordNote, DrumPattern, DrumStep, MelodyNote, StemSample};

pub const LOFI_BPM_BASE: i32 = 79;
pub const LOFI_BPM_VARIATION: i32 = 18; // (seed >> 8) % 18 → 0..17, centre at 9 → 70–87 BPM

/// Major scale: seven notes are needed to build jazz chords.
pub const LOFI_SCALE: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];

/// Jazz chord of each degree of [`LOFI_SCALE`], without the root that the bass plays.
pub const LOFI_CHORDS: [ChordShape; 7] = [
    shape("maj9", [4, 7, 11, 14]),
    shape("m9", [3, 7, 10, 14]),
    shape("m7", [3, 7, 10, 12]),
    shape("maj9", [4, 7, 11, 14]),
    shape("13", [4, 10, 14, 21]),
    shape("m9", [3, 7, 10, 14]),
    shape("m7b5", [3, 6, 10, 12]),
];

const fn shape(suffix: &'static str, intervals: [u8; 4]) -> ChordShape {
    ChordShape { suffix, intervals }
}

/// Warm turnarounds, as degrees of [`LOFI_SCALE`].
pub const LOFI_CHORD_PROGRESSIONS: [[usize; 4]; 6] = [
    [1, 4, 0, 5], // ii – V – I – vi
    [0, 5, 1, 4], // I – vi – ii – V
    [3, 2, 1, 0], // IV – iii – ii – I
    [3, 4, 2, 5], // IV – V – iii – vi
    [0, 2, 3, 4], // I – iii – IV – V
    [1, 4, 2, 5], // ii – V – iii – vi
];

/// Lazy kicks leaving the third beat empty. Odd steps are delayed by the swing.
const KICKS: [[u8; 16]; 4] = [
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0],
    [1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0],
];

/// Backbeat on 2 and 4; anything else is a ghost note.
const SNARES: [[u8; 16]; 3] = [
    [0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0],
    [0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 1, 0, 0, 0],
    [0, 0, 0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 1],
];

const HATS: [[u8; 16]; 3] = [
    [1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0],
    [1, 0, 1, 0, 1, 0, 1, 1, 1, 0, 1, 0, 1, 0, 1, 0],
    [0, 0, 1, 0, 1, 0, 1, 0, 0, 0, 1, 1, 1, 0, 1, 0],
];

/// Warm jazz chords on an electric piano, dusty swung drums and a worn tape, 70–87 BPM
#[derive(Debug, Clone)]
pub struct LofiPlugin {}

impl Plugin for LofiPlugin {
    fn mode(&self) -> &'static str {
        "lofi"
    }

    fn mode_string(&self) -> String {
        String::from("lofi")
    }

    fn scale(&self) -> &[u8] {
        &LOFI_SCALE
    }

    fn has_sfx(&self) -> bool {
        true
    }

    fn chord_progression_from_seed(&self, seed: u32) -> Vec<usize> {
        let idx = (seed as usize) % LOFI_CHORD_PROGRESSIONS.len();
        LOFI_CHORD_PROGRESSIONS[idx].to_vec()
    }

    fn tempo_from_seed(&self, seed: u32) -> i32 {
        let variation = ((seed >> 8) % LOFI_BPM_VARIATION as u32) as i32 - LOFI_BPM_VARIATION / 2;
        LOFI_BPM_BASE + variation // 70–87
    }

    fn chords(&self) -> Option<&'static [ChordShape]> {
        Some(&LOFI_CHORDS)
    }

    fn bass_patterns(&self) -> &'static [BassPattern] {
        use BassTone::*;
        &[
            &[(10, Root), (6, Fifth)],
            &[(6, Root), (4, Rest), (6, Root)],
            &[(10, Root), (4, Root), (2, Approach)],
        ]
    }

    fn sparse_melody(&self) -> bool {
        true
    }

    /// The intro opens up as if a door was, and the outro fades away.
    fn shape(&self, kind: SectionKind, progress: f64) -> Shape {
        match kind {
            SectionKind::Intro => Shape {
                volume: 0.8 + 0.2 * progress as f32,
                brightness: 0.12f64.powf(1.0 - progress),
            },
            SectionKind::Outro => Shape {
                volume: (1.0 - progress * progress) as f32,
                brightness: 1.0 - 0.6 * progress,
            },
            _ => Shape::default(),
        }
    }

    fn swing(&self) -> f64 {
        0.3
    }

    fn space(&self) -> Space {
        Space {
            echo: 0.08,
            reverb: 0.3,
        }
    }

    fn tape(&self) -> Option<Tape> {
        Some(Tape {
            wow: 0.0035,
            flutter: 0.0006,
            cutoff: 5500.0,
            drive: 1.3,
            duck: 0.3,
        })
    }

    fn levels(&self) -> Levels {
        Levels {
            voice: 0.95,
            melody: 1.9,
            bass: 0.8,
            drums: 1.15,
            sfx: 1.0,
        }
    }

    /// Dropouts rather than fills: the drums hold their breath before the next section.
    fn drum_fills(&self) -> &'static [[u8; 8]] {
        &[
            [0, 0, 0, 0, 0, 0, 0, 0],
            [FILL_KICK, 0, 0, 0, 0, 0, 0, 0],
            [FILL_HAT, 0, FILL_HAT, 0, FILL_SNARE, 0, 0, 0],
        ]
    }

    /// Not used: the melody is on the voice stem and the chords replace it here.
    fn sample_melody_note(&self, _note: MelodyNote, _sample_rate: u32) -> Vec<StemSample> {
        Vec::new()
    }

    /// Electric piano chord, rolled from the lowest note up and slightly behind the beat.
    fn sample_chord(&self, note: ChordNote, sample_rate: u32) -> Vec<StemSample> {
        let sr = f64::from(sample_rate);
        let total = (sr * note.duration) as usize;
        let mut mix = alloc::vec![0.0f32; total];
        for (i, &midi) in note.midi.iter().enumerate() {
            // Never twice the same roll
            let draw = (mix64(note.index * 4 + i as u64) >> 48) as f64 / 65536.0;
            let start = (sr * (0.008 + i as f64 * 0.011 + draw * 0.010)) as usize;
            let amp = 0.16 - 0.015 * i as f32;
            let key = electric_piano(sr, midi_to_hz(midi), total.saturating_sub(start), amp);
            for (out, s) in mix.iter_mut().skip(start).zip(key) {
                *out += s;
            }
        }
        // Lift the keys before the next chord
        let mix = envelope(sr, &mix, 0.0, 0.0, 1.0, 0.09);
        stem(mix, note.byte_index)
    }

    /// Quiet lead, so that the chords stay in front. Each song has its own instrument.
    fn sample_voice_note(&self, note: MelodyNote, sample_rate: u32) -> Vec<StemSample> {
        let sr = f64::from(sample_rate);
        let total = (sr * note.duration) as usize;
        let samples = match note.variant % 3 {
            0 => vibraphone(sr, midi_to_hz(note.midi), total),
            1 => muted_guitar(sr, midi_to_hz(note.midi - 12.0), note.duration),
            _ => flute(sr, midi_to_hz(note.midi), total, note.index),
        };
        stem(samples, note.byte_index)
    }

    /// Round upright-like bass, kept low whatever the key.
    fn sample_bass_note(&self, note: BassNote, sample_rate: u32) -> Vec<StemSample> {
        let sr = f64::from(sample_rate);
        let total = (sr * note.duration) as usize;
        let midi = if note.midi >= 46.0 {
            note.midi - 12.0
        } else {
            note.midi
        };
        // Slide into the note from the side of the previous one, by two semitones at most
        let slide = (note.previous_midi - note.midi).clamp(-2.0, 2.0);
        let tau = core::f64::consts::TAU;
        let mut phase = 0.0;
        let raw: Vec<f32> = (0..total)
            .map(|i| {
                let t = i as f64 / sr;
                phase += tau * midi_to_hz(midi + slide * (-t / 0.035).exp()) / sr;
                // The second harmonic keeps the bass audible on small speakers
                let tone = phase.sin()
                    + 0.35 * (2.0 * phase).sin() * (-2.0 * t).exp()
                    + 0.12 * (3.0 * phase).sin() * (-6.0 * t).exp();
                (0.34 * tone * (-0.9 * t).exp()) as f32
            })
            .collect();
        stem(envelope(sr, &raw, 0.012, 0.0, 1.0, 0.07), note.byte_index)
    }

    /// Tape hiss and vinyl crackle, continuous from one note to the next.
    fn sample_sfx_note(&self, note: MelodyNote, sample_rate: u32) -> Vec<StemSample> {
        stem(vinyl(&note, sample_rate, 0.009, 7.0), note.byte_index)
    }

    fn drum_pattern_from_seed(&self, seed: &[u8; 8]) -> DrumPattern {
        let kick = KICKS[seed[0] as usize % KICKS.len()];
        let snare = SNARES[seed[1] as usize % SNARES.len()];
        let hat = HATS[seed[2] as usize % HATS.len()];
        let mut steps = [DrumStep::default(); 16];
        for (offset, step) in steps.iter_mut().enumerate() {
            *step = DrumStep {
                kick: kick[offset] == 1,
                snare: snare[offset] == 1,
                hat: hat[offset] == 1,
                open_hat: offset == 14 && seed[5] & 1 != 0,
                offset,
                roll: 1,
            };
        }
        DrumPattern { steps }
    }

    fn sample_step(&self, step: &DrumStep, config: SampleStepConfig, samples: &mut Vec<f32>) {
        let sr = config.sample_rate;
        if step.kick {
            // Soft and round, all body and no click
            let raw = pitch_sweep_sine(sr, 105.0, 50.0, 0.24, 0.55, 28.0);
            overlay_samples(&envelope(sr, &raw, 0.003, 0.20, 0.0, 0.04), samples);
        }
        if step.snare {
            let accent = config.pattern == 4 || config.pattern == 12;
            let amp = if accent { 0.42 } else { 0.09 };
            let mut hit = snare_noise(sr, config.random, 0.16, amp);
            low_pass(sr, &mut hit, 3200.0);
            let hit = envelope(sr, &hit, 0.001, 0.13, 0.0, 0.03);
            let body = sine(sr, 185.0, 0.09, amp * 0.5);
            let body = envelope(sr, &body, 0.001, 0.07, 0.0, 0.02);
            // The snare drags behind the beat
            let late = (sr * 0.014) as usize;
            for (i, s) in hit.iter().enumerate() {
                if let Some(out) = samples.get_mut(i + late) {
                    *out += s + body.get(i).copied().unwrap_or(0.0);
                }
            }
        }
        if step.hat {
            // Loud here because the tape dulls them
            let (duration, amp) = match (step.open_hat, config.pattern % 4) {
                (true, _) => (0.16, 0.20),
                (_, 0) => (0.045, 0.20),
                (_, 2) => (0.055, 0.28),
                _ => (0.03, 0.12),
            };
            overlay_samples(&hat_noise(sr, config.random, duration, amp), samples);
        }
    }

    /// A loop whose layers come and go, without the build-ups and stops of a pop song.
    fn section_defs_from_seed(&self, seed: u32) -> Vec<SectionDef> {
        let pick = |bit: u32, short: u64, long: u64| {
            if (seed >> bit) & 1 == 0 {
                long
            } else {
                short
            }
        };
        let section = |kind, beats, voice, bass, drums| SectionDef {
            kind,
            beats,
            stems: StemMask {
                voice,
                square: true,
                triangle: bass,
                noise: drums,
                sfx: true,
            },
            silence_after: 0.0,
        };
        use SectionKind::*;
        let lead_in_break = (seed >> 23) & 1 == 0;
        alloc::vec![
            section(Intro, pick(18, 8, 16), false, false, false),
            section(Verse, 16, false, true, true),
            section(Chorus, pick(20, 16, 32), true, true, true),
            section(Verse, pick(16, 16, 32), false, true, true),
            section(Bridge, pick(26, 8, 16), lead_in_break, true, false),
            section(Chorus, 32, true, true, true),
            section(Verse, pick(19, 8, 16), false, true, true),
            section(Outro, 16, false, true, true),
        ]
    }
}
