use crate::plugin::instruments::{
    crunch, electric_piano, flute, muted_guitar, stem, vibraphone, vinyl,
};
use crate::plugin::{
    overlay_samples, ChordShape, Levels, Plugin, SampleStepConfig, SectionDef, SectionKind, Shape,
    Space, StemMask, String, Tape, Vec, FILL_HAT, FILL_KICK, FILL_SNARE,
};
use crate::synth::{
    envelope, hat_noise, low_pass, midi_to_hz, pitch_sweep_sine, sine, snare_noise,
};
use crate::{BassNote, ChordNote, DrumPattern, DrumStep, MelodyNote, StemSample};

pub const RAP_BPM_BASE: i32 = 90;
pub const RAP_BPM_VARIATION: i32 = 12; // (seed >> 8) % 12 → 0..11, centre at 6 → 84–95 BPM

/// Natural minor scale.
pub const RAP_SCALE: [u8; 7] = [0, 2, 3, 5, 7, 8, 10];

/// Soul chord of each degree of [`RAP_SCALE`], without the root that the bass plays.
pub const RAP_CHORDS: [ChordShape; 7] = [
    shape("m9", [3, 7, 10, 14]),
    shape("m7b5", [3, 6, 10, 12]),
    shape("maj7", [4, 7, 11, 12]),
    shape("m9", [3, 7, 10, 14]),
    shape("m7", [3, 7, 10, 12]),
    shape("maj9", [4, 7, 11, 14]),
    shape("9", [4, 7, 10, 14]),
];

const fn shape(suffix: &'static str, intervals: [u8; 4]) -> ChordShape {
    ChordShape { suffix, intervals }
}

/// Short, hypnotic loops as degrees of [`RAP_SCALE`], mostly going back and forth.
pub const RAP_CHORD_PROGRESSIONS: [[usize; 4]; 6] = [
    [0, 5, 0, 5], // i – VI
    [0, 3, 0, 3], // i – iv
    [0, 0, 5, 4], // i – i – VI – v
    [0, 6, 5, 4], // i – VII – VI – v
    [0, 3, 5, 4], // i – iv – VI – v
    [5, 4, 0, 0], // VI – v – i – i
];

/// Boom-bap kicks. Even steps only: the bass plays along, and the swing moves the odd ones.
const KICKS: [[u8; 16]; 5] = [
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0],
    [1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0],
];

const HATS: [[u8; 16]; 3] = [
    [1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0],
    [1, 0, 1, 0, 1, 0, 1, 1, 1, 0, 1, 0, 1, 0, 1, 0],
    [1, 0, 1, 1, 1, 0, 1, 0, 1, 0, 1, 1, 1, 0, 1, 0],
];

/// 90s boom-bap: a chopped minor loop, crunchy drums, and a deep bass on the kick, 84–95 BPM
#[derive(Debug, Clone)]
pub struct RapPlugin {}

impl Plugin for RapPlugin {
    fn mode(&self) -> &'static str {
        "rap"
    }

    fn mode_string(&self) -> String {
        String::from("rap")
    }

    fn scale(&self) -> &[u8] {
        &RAP_SCALE
    }

    fn has_sfx(&self) -> bool {
        true
    }

    fn chord_progression_from_seed(&self, seed: u32) -> Vec<usize> {
        let idx = (seed as usize) % RAP_CHORD_PROGRESSIONS.len();
        RAP_CHORD_PROGRESSIONS[idx].to_vec()
    }

    fn tempo_from_seed(&self, seed: u32) -> i32 {
        let variation = ((seed >> 8) % RAP_BPM_VARIATION as u32) as i32 - RAP_BPM_VARIATION / 2;
        RAP_BPM_BASE + variation // 84–95
    }

    fn chords(&self) -> Option<&'static [ChordShape]> {
        Some(&RAP_CHORDS)
    }

    fn sparse_melody(&self) -> bool {
        true
    }

    fn looped(&self) -> bool {
        true
    }

    fn bass_follows_kick(&self) -> bool {
        true
    }

    fn swing(&self) -> f64 {
        0.22
    }

    fn space(&self) -> Space {
        Space {
            echo: 0.06,
            reverb: 0.12,
        }
    }

    fn tape(&self) -> Option<Tape> {
        Some(Tape {
            wow: 0.0008,
            flutter: 0.0003,
            cutoff: 10_000.0,
            drive: 1.6,
            duck: 0.2,
        })
    }

    /// The intro plays the loop through a filter that opens just before the drums come in.
    fn shape(&self, kind: SectionKind, progress: f64) -> Shape {
        match kind {
            SectionKind::Intro => Shape {
                volume: 1.0,
                brightness: 0.09f64.powf(1.0 - ((progress - 0.7) / 0.3).max(0.0)),
            },
            SectionKind::Outro => Shape {
                volume: (1.0 - progress * progress) as f32,
                brightness: 1.0,
            },
            _ => Shape::default(),
        }
    }

    fn levels(&self) -> Levels {
        Levels {
            melody: 1.85,
            bass: 0.85,
            drums: 1.05,
            ..Default::default()
        }
    }

    /// The beat stops or stutters before a new section.
    fn drum_fills(&self) -> &'static [[u8; 8]] {
        &[
            [0, 0, 0, 0, 0, 0, 0, 0],
            [FILL_KICK, 0, FILL_KICK, 0, FILL_SNARE, 0, 0, 0],
            [
                FILL_HAT, 0, FILL_KICK, 0, FILL_SNARE, 0, FILL_SNARE, FILL_SNARE,
            ],
        ]
    }

    /// Not used: the melody is on the voice stem and the loop replaces it here.
    fn sample_melody_note(&self, _note: MelodyNote, _sample_rate: u32) -> Vec<StemSample> {
        Vec::new()
    }

    /// Chord cut out of an old record: a short chop with hard edges, through a sampler.
    fn sample_chord(&self, note: ChordNote, sample_rate: u32) -> Vec<StemSample> {
        let sr = f64::from(sample_rate);
        let total = (sr * note.duration) as usize;
        // Every other chop is choked early
        let length = if note.index % 2 == 1 { 0.28 } else { 0.75 };
        let count = ((sr * length) as usize).min(total);
        let mut mix = alloc::vec![0.0f32; count];
        for (i, &midi) in note.midi.iter().enumerate() {
            let hz = midi_to_hz(midi);
            let amp = 0.15 - 0.012 * i as f32;
            let voice = electric_piano(sr, hz, count, amp);
            overlay_samples(&voice, &mut mix);
        }
        let mut mix = envelope(sr, &mix, 0.001, 0.0, 1.0, 0.025);
        crunch(sr, &mut mix, 22_050.0, 9);
        low_pass(sr, &mut mix, 4500.0);
        stem(mix, note.byte_index)
    }

    /// Hook line played by a sampled soloist, one per song.
    fn sample_voice_note(&self, note: MelodyNote, sample_rate: u32) -> Vec<StemSample> {
        let sr = f64::from(sample_rate);
        let total = (sr * note.duration) as usize;
        let hz = midi_to_hz(note.midi);
        let mut samples = match note.variant % 4 {
            0 => muted_trumpet(sr, hz, total),
            1 => flute(sr, hz, total, note.index),
            2 => vibraphone(sr, hz, total),
            _ => muted_guitar(sr, hz / 2.0, note.duration),
        };
        crunch(sr, &mut samples, 22_050.0, 10);
        stem(samples, note.byte_index)
    }

    /// Filtered bass, more felt than heard.
    fn sample_bass_note(&self, note: BassNote, sample_rate: u32) -> Vec<StemSample> {
        let sr = f64::from(sample_rate);
        let total = (sr * note.duration) as usize;
        let hz = midi_to_hz(note.midi);
        let tau = core::f64::consts::TAU;
        let raw: Vec<f32> = (0..total)
            .map(|i| {
                let t = i as f64 / sr;
                let phase = tau * hz * t;
                let tone = phase.sin()
                    + 0.45 * (2.0 * phase).sin() * (-1.5 * t).exp()
                    + 0.2 * (3.0 * phase).sin() * (-5.0 * t).exp();
                (0.36 * (1.3 * tone).tanh() * (-1.0 * t).exp()) as f32
            })
            .collect();
        stem(envelope(sr, &raw, 0.006, 0.0, 1.0, 0.05), note.byte_index)
    }

    fn sample_sfx_note(&self, note: MelodyNote, sample_rate: u32) -> Vec<StemSample> {
        stem(vinyl(&note, sample_rate, 0.006, 9.0), note.byte_index)
    }

    fn drum_pattern_from_seed(&self, seed: &[u8; 8]) -> DrumPattern {
        let kick = KICKS[seed[0] as usize % KICKS.len()];
        let hat = HATS[seed[2] as usize % HATS.len()];
        let mut steps = [DrumStep::default(); 16];
        for (offset, step) in steps.iter_mut().enumerate() {
            *step = DrumStep {
                kick: kick[offset] == 1,
                snare: offset == 4 || offset == 12,
                hat: hat[offset] == 1,
                open_hat: offset == 6 && seed[5] & 1 != 0,
                offset,
                roll: 1,
            };
        }
        DrumPattern { steps }
    }

    /// The drummer adds a ghost note here and there and lets the hat ring at the end of a phrase.
    fn vary_step(&self, step: &mut DrumStep, bar: u64, draw: u64) {
        let ghost = [7, 9, 15, 3][(draw >> 8) as usize % 4];
        if draw % 5 < 3 && step.offset == ghost {
            step.snare = true;
        }
        if bar % 4 == 3 && step.offset == 14 {
            step.hat = true;
            step.open_hat = true;
        }
    }

    fn sample_step(&self, step: &DrumStep, config: SampleStepConfig, samples: &mut Vec<f32>) {
        let sr = config.sample_rate;
        let mut hits = alloc::vec![0.0f32; samples.len()];
        if step.kick {
            // Boom: a knock, then a tuned body
            let body = pitch_sweep_sine(sr, 170.0, 56.0, 0.22, 0.75, 42.0);
            overlay_samples(&envelope(sr, &body, 0.001, 0.19, 0.0, 0.03), &mut hits);
            let mut knock = snare_noise(sr, config.random, 0.012, 0.25);
            low_pass(sr, &mut knock, 2500.0);
            overlay_samples(&envelope(sr, &knock, 0.0, 0.011, 0.0, 0.002), &mut hits);
        }
        if step.snare {
            // Bap: crack, two drum skin modes, and the room of the record it was taken from
            let accent = config.pattern == 4 || config.pattern == 12;
            let amp = if accent { 0.55 } else { 0.11 };
            let crack = snare_noise(sr, config.random, 0.07, amp);
            overlay_samples(&envelope(sr, &crack, 0.0, 0.06, 0.0, 0.01), &mut hits);
            let room = snare_noise(sr, config.random, 0.20, amp * 0.3);
            overlay_samples(&envelope(sr, &room, 0.004, 0.17, 0.0, 0.03), &mut hits);
            for (hz, level) in [(192.0, 0.6), (331.0, 0.3)] {
                let skin = sine(sr, hz, 0.10, amp * level);
                overlay_samples(&envelope(sr, &skin, 0.0, 0.08, 0.0, 0.02), &mut hits);
            }
        }
        if step.hat {
            let (duration, amp) = match (step.open_hat, config.pattern % 4) {
                (true, _) => (0.22, 0.17),
                (_, 0) => (0.05, 0.22),
                (_, 2) => (0.05, 0.15),
                _ => (0.03, 0.09),
            };
            overlay_samples(&hat_noise(sr, config.random, duration, amp), &mut hits);
        }
        crunch(sr, &mut hits, 26_040.0, 10);
        overlay_samples(&hits, samples);
    }

    /// Verses leave room for a rapper, hooks add a soloist, and the break is for the drums.
    fn section_defs_from_seed(&self, seed: u32) -> Vec<SectionDef> {
        use SectionKind::*;
        let long = |bit: u32| (seed >> bit) & 1 == 0;
        let section = |kind, beats, voice, chords, bass, drums| SectionDef {
            kind,
            beats,
            stems: StemMask {
                voice,
                square: chords,
                triangle: bass,
                noise: drums,
                sfx: true,
            },
            silence_after: 0.0,
        };
        alloc::vec![
            section(
                Intro,
                if long(18) { 16 } else { 8 },
                false,
                true,
                false,
                false
            ),
            section(Verse, 32, false, true, true, true),
            section(Chorus, 16, true, true, true, true),
            section(
                Verse,
                if long(16) { 48 } else { 32 },
                false,
                true,
                true,
                true
            ),
            section(
                Bridge,
                if long(26) { 16 } else { 8 },
                false,
                false,
                long(23),
                true
            ),
            section(
                Chorus,
                if long(20) { 32 } else { 16 },
                true,
                true,
                true,
                true
            ),
            section(Outro, 16, false, true, true, true),
        ]
    }
}

/// Trumpet with a mute: overtones swell with the breath and are strongest around 1.5 kHz.
fn muted_trumpet(sr: f64, hz: f64, count: usize) -> Vec<f32> {
    let tau = core::f64::consts::TAU;
    let partials: Vec<(f64, f64)> = (1..=9)
        .map(|n| {
            let f = hz * f64::from(n);
            (f64::from(n), 0.25 + (-((f - 1500.0) / 900.0).powi(2)).exp())
        })
        .collect();
    let mut phase = 0.0;
    let raw: Vec<f32> = (0..count)
        .map(|i| {
            let t = i as f64 / sr;
            let vibrato = 0.005 * ((t - 0.2) * 4.0).clamp(0.0, 1.0) * (tau * 5.2 * t).sin();
            // Notes are reached from slightly below
            let scoop = -0.02 * (-t / 0.03).exp();
            phase += tau * hz * (1.0 + vibrato + scoop) / sr;
            let breath = 1.0 - 0.7 * (-t / 0.05).exp();
            let tone: f64 = partials
                .iter()
                .map(|(n, level)| level * breath.powf(n * 0.6) / n.sqrt() * (n * phase).sin())
                .sum();
            0.13 * tone as f32
        })
        .collect();
    envelope(sr, &raw, 0.02, 0.08, 0.8, 0.07)
}
