use crate::plugin::instruments::stem;
use crate::plugin::{
    overlay_samples, BassPattern, BassTone, ChordShape, Levels, Plugin, SampleStepConfig,
    SectionDef, SectionKind, Shape, Space, StemMask, String, Tape, Vec, FILL_KICK, FILL_SNARE,
};
use crate::random::mix64;
use crate::synth::{
    envelope, hat_noise, high_pass, karplus_strong, low_pass, midi_to_hz, pitch_sweep_sine, sine,
    snare_noise,
};
use crate::{BassNote, ChordNote, DrumPattern, DrumStep, MelodyNote, StemSample};

pub const SAMBA_BPM_BASE: i32 = 104;
pub const SAMBA_BPM_VARIATION: i32 = 16; // (seed >> 8) % 16 → 0..15, centre at 8 → 96–111 BPM

/// Major scale.
pub const SAMBA_SCALE: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];

/// Chord of each degree of [`SAMBA_SCALE`], without the root that the bass plays.
pub const SAMBA_CHORDS: [ChordShape; 7] = [
    shape("6/9", [4, 7, 9, 14]),
    shape("m7", [3, 7, 10, 12]),
    shape("m7", [3, 7, 10, 12]),
    shape("maj7", [4, 7, 11, 12]),
    shape("9", [4, 7, 10, 14]),
    shape("m7", [3, 7, 10, 12]),
    shape("m7b5", [3, 6, 10, 12]),
];

const fn shape(suffix: &'static str, intervals: [u8; 4]) -> ChordShape {
    ChordShape { suffix, intervals }
}

/// Turnarounds always falling back on the tonic, as degrees of [`SAMBA_SCALE`].
pub const SAMBA_CHORD_PROGRESSIONS: [[usize; 4]; 6] = [
    [0, 5, 1, 4], // I – vi – ii – V
    [0, 0, 1, 4], // I – I – ii – V
    [0, 2, 1, 4], // I – iii – ii – V
    [0, 3, 1, 4], // I – IV – ii – V
    [1, 4, 0, 5], // ii – V – I – vi
    [3, 4, 2, 5], // IV – V – iii – vi
];

/// Tamborim figures, all in the same direction as the rhythm of the cavaquinho: the first half
/// leans on the beat and the second one avoids it.
const TAMBORIM: [[u8; 16]; 3] = [
    [1, 0, 1, 0, 1, 1, 0, 1, 0, 1, 0, 1, 1, 0, 1, 0], // teleco-teco
    [1, 0, 1, 0, 1, 0, 0, 1, 0, 1, 0, 1, 0, 0, 1, 0],
    [1, 0, 1, 0, 0, 1, 0, 1, 0, 1, 0, 0, 1, 0, 1, 0],
];

/// Agogô figures: 1 for the high bell, 2 for the low one.
const AGOGO: [[u8; 16]; 2] = [
    [1, 0, 1, 0, 2, 2, 0, 1, 0, 1, 0, 2, 2, 0, 1, 0],
    [1, 0, 0, 0, 2, 0, 0, 1, 0, 1, 0, 2, 0, 0, 1, 0],
];

/// Extra strokes of the third surdo, cutting between the beats.
const CUTS: [&[usize]; 4] = [&[], &[14], &[7], &[10, 11]];

/// Roda de samba: cavaquinho, syncopated melody, walking bass and a full batucada, 96–111 BPM
#[derive(Debug, Clone)]
pub struct SambaPlugin {}

impl Plugin for SambaPlugin {
    fn mode(&self) -> &'static str {
        "samba"
    }

    fn mode_string(&self) -> String {
        String::from("samba")
    }

    fn scale(&self) -> &[u8] {
        &SAMBA_SCALE
    }

    fn has_sfx(&self) -> bool {
        true
    }

    fn chord_progression_from_seed(&self, seed: u32) -> Vec<usize> {
        let idx = (seed as usize) % SAMBA_CHORD_PROGRESSIONS.len();
        SAMBA_CHORD_PROGRESSIONS[idx].to_vec()
    }

    fn tempo_from_seed(&self, seed: u32) -> i32 {
        let variation = ((seed >> 8) % SAMBA_BPM_VARIATION as u32) as i32 - SAMBA_BPM_VARIATION / 2;
        SAMBA_BPM_BASE + variation // 96–111
    }

    fn chords(&self) -> Option<&'static [ChordShape]> {
        Some(&SAMBA_CHORDS)
    }

    /// Strumming of the cavaquinho, following the tamborim.
    fn comping(&self) -> &'static [&'static [u8]] {
        &[
            &[2, 2, 1, 2, 2, 2, 1, 2, 2],
            &[2, 3, 2, 2, 3, 2, 2],
            &[3, 2, 2, 2, 2, 1, 2, 2],
            &[2, 2, 3, 2, 2, 3, 2],
        ]
    }

    /// Syncopated phrases, many with the short-long-short figure of Brazilian music.
    fn rhythms(&self) -> [&'static [&'static [u8]]; 3] {
        [
            &[&[3, 5, 8], &[6, 10], &[3, 3, 10], &[7, 5, 4], &[4, 3, 9]],
            &[
                &[3, 3, 2, 8],
                &[1, 2, 1, 4, 8],
                &[4, 3, 2, 3, 4],
                &[3, 4, 2, 7],
                &[2, 3, 2, 5, 4],
                &[1, 2, 4, 2, 7],
            ],
            &[
                &[1, 2, 1, 2, 2, 1, 2, 5],
                &[1, 2, 1, 4, 1, 2, 1, 4],
                &[3, 3, 2, 3, 3, 2],
                &[2, 1, 2, 2, 2, 3, 4],
                &[2, 2, 1, 2, 2, 3, 4],
                &[1, 2, 2, 2, 2, 3, 4],
            ],
        ]
    }

    fn melody_density(&self) -> f32 {
        0.6
    }

    fn low_bass(&self) -> bool {
        true
    }

    /// Root on the beat and fifth with the deep surdo, pushed by a sixteenth.
    fn bass_patterns(&self) -> &'static [BassPattern] {
        use BassTone::*;
        &[
            &[
                (3, Root),
                (1, Fifth),
                (4, Fifth),
                (3, Root),
                (1, Fifth),
                (4, Approach),
            ],
            &[(4, Root), (3, Fifth), (1, Root), (4, Root), (4, Fifth)],
            &[
                (3, Root),
                (3, Fifth),
                (2, Octave),
                (3, Root),
                (3, Fifth),
                (2, Approach),
            ],
            &[
                (4, Root),
                (4, Fifth),
                (2, Octave),
                (2, Fifth),
                (4, Approach),
            ],
        ]
    }

    fn space(&self) -> Space {
        Space {
            echo: 0.02,
            reverb: 0.16,
        }
    }

    /// Only glues the players together.
    fn tape(&self) -> Option<Tape> {
        Some(Tape {
            wow: 0.0,
            flutter: 0.0,
            cutoff: 16_000.0,
            drive: 1.25,
            duck: 0.1,
        })
    }

    fn shape(&self, kind: SectionKind, progress: f64) -> Shape {
        match kind {
            SectionKind::Outro => Shape {
                volume: (1.0 - progress * progress) as f32,
                brightness: 1.0,
            },
            _ => Shape::default(),
        }
    }

    fn levels(&self) -> Levels {
        Levels {
            voice: 2.05,
            melody: 1.5,
            bass: 0.65,
            drums: 0.9,
            sfx: 0.8,
        }
    }

    /// The caixa stops and the repinique calls the next section, or everybody stops at once.
    fn drum_fills(&self) -> &'static [[u8; 8]] {
        const BOTH: u8 = FILL_KICK | FILL_SNARE;
        const S: u8 = FILL_SNARE;
        &[
            [BOTH, 0, S, S, 0, S, S, 0],
            [S, S, S, S, BOTH, 0, BOTH, 0],
            [BOTH, 0, 0, BOTH, 0, 0, BOTH, 0],
            [BOTH, 0, 0, 0, 0, 0, S, S],
        ]
    }

    /// Not used: the melody is on the voice stem and the cavaquinho replaces it here.
    fn sample_melody_note(&self, _note: MelodyNote, _sample_rate: u32) -> Vec<StemSample> {
        Vec::new()
    }

    /// Strum of the cavaquinho, up or down, with a nylon guitar an octave below.
    fn sample_chord(&self, note: ChordNote, sample_rate: u32) -> Vec<StemSample> {
        let sr = f64::from(sample_rate);
        let total = (sr * note.duration) as usize;
        // The left hand lets go of the strings soon after the stroke
        let ring = if note.velocity > 0.85 { 0.30 } else { 0.17 };
        let count = ((sr * ring) as usize).min(total);
        let mut cavaquinho = alloc::vec![0.0f32; count];
        let mut guitar = alloc::vec![0.0f32; count];
        for (i, &midi) in note.midi.iter().enumerate() {
            let order = if note.index % 2 == 0 { i } else { 3 - i };
            let start = (sr * 0.006 * order as f64) as usize;
            let string = karplus_strong(sr, midi_to_hz(midi + 12.0), ring, 0.30);
            for (out, s) in cavaquinho.iter_mut().skip(start).zip(string) {
                *out += s;
            }
            let string = karplus_strong(sr, midi_to_hz(midi), ring, 0.30);
            for (out, s) in guitar.iter_mut().skip(start).zip(string) {
                *out += s;
            }
        }
        // Small body without low end, against a round one
        high_pass(sr, &mut cavaquinho, 350.0);
        low_pass(sr, &mut guitar, 1800.0);
        overlay_samples(&guitar, &mut cavaquinho);
        stem(
            envelope(sr, &cavaquinho, 0.0005, 0.0, 1.0, 0.035),
            note.byte_index,
        )
    }

    /// Lead cavaquinho, with a quieter second voice below. Played softly, away from the bridge,
    /// so that it stands out from the strumming.
    fn sample_voice_note(&self, note: MelodyNote, sample_rate: u32) -> Vec<StemSample> {
        let sr = f64::from(sample_rate);
        let mut high = karplus_strong(sr, midi_to_hz(note.midi), note.duration, 0.6);
        let low = karplus_strong(sr, midi_to_hz(note.harmony_midi), note.duration, 0.2);
        overlay_samples(&low, &mut high);
        high_pass(sr, &mut high, 200.0);
        low_pass(sr, &mut high, 1800.0);
        low_pass(sr, &mut high, 3500.0);
        stem(envelope(sr, &high, 0.002, 0.0, 1.0, 0.04), note.byte_index)
    }

    /// Plucked bass, round but with enough overtones for small speakers.
    fn sample_bass_note(&self, note: BassNote, sample_rate: u32) -> Vec<StemSample> {
        let sr = f64::from(sample_rate);
        let total = (sr * note.duration) as usize;
        let hz = midi_to_hz(note.midi);
        let tau = core::f64::consts::TAU;
        let raw: Vec<f32> = (0..total)
            .map(|i| {
                let t = i as f64 / sr;
                let phase = tau * hz * t;
                let tone: f64 = [(1.0, 1.0), (2.0, 0.55), (3.0, 0.3), (4.0, 0.16), (5.0, 0.1)]
                    .iter()
                    .map(|(n, level)| level * (n * phase).sin() * (-1.6 * n * t).exp())
                    .sum();
                0.34 * tone as f32
            })
            .collect();
        stem(envelope(sr, &raw, 0.004, 0.0, 1.0, 0.045), note.byte_index)
    }

    /// Cuíca, the friction drum that laughs: now and then a glide up, and one back down.
    fn sample_sfx_note(&self, note: MelodyNote, sample_rate: u32) -> Vec<StemSample> {
        let sr = f64::from(sample_rate);
        let total = (sr * note.duration) as usize;
        let mut out = alloc::vec![0.0f32; total];
        let draw = mix64(note.byte_index ^ (note.index << 40));
        if draw % 4 == 0 && note.duration > 0.2 {
            let base = 330.0 + (draw >> 8 & 127) as f64;
            overlay_samples(&cuica(sr, base, base * 1.6, 0.13), &mut out);
            if note.duration > 0.4 {
                let start = (sr * 0.2) as usize;
                let answer = cuica(sr, base * 1.5, base * 0.9, 0.17);
                for (out, s) in out.iter_mut().skip(start).zip(answer) {
                    *out += s;
                }
            }
        }
        stem(out, note.byte_index)
    }

    /// The surdos and the caixa hardly change from a song to another, the other players do.
    /// `open_hat` stands for the agogô, and `roll` is 1 only in fills, played by the repinique.
    fn drum_pattern_from_seed(&self, seed: &[u8; 8]) -> DrumPattern {
        let cuts = CUTS[seed[0] as usize % CUTS.len()];
        let tamborim = TAMBORIM[seed[2] as usize % TAMBORIM.len()];
        let mut steps = [DrumStep::default(); 16];
        for (offset, step) in steps.iter_mut().enumerate() {
            *step = DrumStep {
                kick: offset % 4 == 0 || cuts.contains(&offset),
                snare: true,
                hat: tamborim[offset] == 1,
                open_hat: false,
                offset,
                roll: 0,
            };
        }
        DrumPattern { steps }
    }

    /// The agogô joins every other phrase, and the third surdo improvises at the end of them.
    fn vary_step(&self, step: &mut DrumStep, bar: u64, draw: u64) {
        let figure = &AGOGO[(draw >> 4) as usize % 2];
        step.open_hat = bar % 8 >= 4 && figure[step.offset] != 0;
        if bar % 4 == 3 && draw % 2 == 0 && matches!(step.offset, 6 | 7 | 10) {
            step.kick = true;
        }
    }

    fn sample_step(&self, step: &DrumStep, config: SampleStepConfig, samples: &mut Vec<f32>) {
        let sr = config.sample_rate;
        let offset = config.pattern;
        let fill = step.roll == 1;
        if step.kick {
            // The deepest surdo answers on the second beat, which makes the music sway
            let (hz, duration, amp) = match offset {
                4 | 12 => (57.0, 0.44, 0.62),
                0 | 8 => (76.0, 0.20, 0.36),
                _ => (98.0, 0.15, 0.36),
            };
            let skin = pitch_sweep_sine(sr, hz * 1.45, hz, duration, amp, 32.0);
            overlay_samples(
                &envelope(sr, &skin, 0.002, duration * 0.85, 0.0, duration * 0.1),
                samples,
            );
            let mut mallet = snare_noise(sr, config.random, 0.02, amp * 0.3);
            low_pass(sr, &mut mallet, 900.0);
            overlay_samples(&envelope(sr, &mallet, 0.0, 0.018, 0.0, 0.002), samples);
        }
        if step.snare && fill {
            // Repinique: a small tight drum, rising towards the next section
            let hz = 270.0 + 9.0 * (offset % 8) as f64;
            let skin = pitch_sweep_sine(sr, hz * 1.3, hz, 0.12, 0.34, 40.0);
            overlay_samples(&envelope(sr, &skin, 0.0005, 0.10, 0.0, 0.015), samples);
            let stick = snare_noise(sr, config.random, 0.03, 0.22);
            overlay_samples(&envelope(sr, &stick, 0.0, 0.025, 0.0, 0.004), samples);
        } else if step.snare {
            // Caixa and shaker on all the sixteenths, leaning on the first and last of each beat
            let amp = match offset % 4 {
                0 => 0.15,
                3 => 0.20,
                _ => 0.06,
            };
            let snare = snare_noise(sr, config.random, 0.055, amp);
            overlay_samples(&envelope(sr, &snare, 0.0, 0.045, 0.0, 0.01), samples);
            let mut shaker = hat_noise(sr, config.random, 0.07, 0.05 + amp * 0.35);
            low_pass(sr, &mut shaker, 9000.0);
            // Grains take some time to hit the shell
            overlay_samples(&envelope(sr, &shaker, 0.012, 0.045, 0.0, 0.01), samples);
        }
        if step.hat && !fill {
            // Tamborim: a stick on a tiny, very tight skin
            let amp = if offset % 2 == 0 { 0.20 } else { 0.25 };
            let skin = pitch_sweep_sine(sr, 1050.0, 780.0, 0.05, amp, 90.0);
            overlay_samples(&envelope(sr, &skin, 0.0, 0.045, 0.0, 0.004), samples);
            let stick = hat_noise(sr, config.random, 0.012, amp * 0.8);
            overlay_samples(&stick, samples);
        }
        if step.open_hat {
            // Agogô: two iron bells about a fourth apart
            let hz = if AGOGO[0][offset] == 2 { 880.0 } else { 1175.0 };
            for (ratio, level, duration) in
                [(1.0, 0.07, 0.20), (2.74, 0.035, 0.10), (5.1, 0.015, 0.05)]
            {
                let bell = sine(sr, hz * ratio, duration, level);
                overlay_samples(
                    &envelope(sr, &bell, 0.0005, duration * 0.9, 0.0, duration * 0.05),
                    samples,
                );
            }
        }
    }

    /// The strings start, everybody joins, and the percussion gets its own break.
    fn section_defs_from_seed(&self, seed: u32) -> Vec<SectionDef> {
        use SectionKind::*;
        let long = |bit: u32| (seed >> bit) & 1 == 0;
        let section = |kind, beats, voice, strings, drums, cuica| SectionDef {
            kind,
            beats,
            stems: StemMask {
                voice,
                square: strings,
                triangle: strings && drums,
                noise: drums,
                sfx: cuica,
            },
            silence_after: 0.0,
        };
        alloc::vec![
            section(Intro, 16, long(18), true, false, false),
            section(Verse, 32, true, true, true, false),
            section(Chorus, 32, true, true, true, true),
            section(
                Bridge,
                if long(26) { 16 } else { 8 },
                false,
                false,
                true,
                true
            ),
            section(
                Verse,
                if long(16) { 32 } else { 16 },
                true,
                true,
                true,
                false
            ),
            section(Chorus, 32, true, true, true, true),
            section(Outro, 16, true, true, true, false),
        ]
    }
}

/// One stroke of the cuíca, from a pitch to another.
fn cuica(sr: f64, from: f64, to: f64, duration: f64) -> Vec<f32> {
    let tau = core::f64::consts::TAU;
    let mut phase = 0.0;
    let raw: Vec<f32> = (0..(sr * duration) as usize)
        .map(|i| {
            let progress = i as f64 / sr / duration;
            phase += tau * (from + (to - from) * progress.sqrt()) / sr;
            let tone = phase.sin() + 0.35 * (2.0 * phase).sin() + 0.2 * (3.0 * phase).sin();
            0.13 * tone as f32
        })
        .collect();
    envelope(sr, &raw, 0.015, 0.0, 1.0, 0.05)
}
