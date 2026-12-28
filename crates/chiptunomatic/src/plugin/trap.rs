use crate::plugin::instruments::{electric_piano, stem};
use crate::plugin::{
    overlay_samples, Levels, Plugin, SampleStepConfig, SectionDef, SectionKind, Shape, Space,
    StemMask, String, Tape, Vec, FILL_HAT, FILL_KICK, FILL_SNARE,
};
use crate::synth::{envelope, hat_noise, midi_to_hz, pitch_sweep_sine, sine, snare_noise};
use crate::{BassNote, DrumPattern, DrumStep, MelodyNote, StemSample};

pub const TRAP_BPM_BASE: i32 = 142;
pub const TRAP_BPM_VARIATION: i32 = 20; // (seed >> 8) % 20 → 0..19, centre at 10 → 132–151 BPM

/// Harmonic minor: the raised seventh gives the sinister colour of the genre.
pub const TRAP_SCALE: [u8; 7] = [0, 2, 3, 5, 7, 8, 11];

/// Dark loops that hardly move, as degrees of [`TRAP_SCALE`].
pub const TRAP_CHORD_PROGRESSIONS: [[usize; 4]; 6] = [
    [0, 0, 5, 4], // i – i – VI – V
    [0, 0, 3, 4], // i – i – iv – V
    [0, 5, 3, 4], // i – VI – iv – V
    [0, 5, 0, 4], // i – VI – i – V
    [0, 0, 5, 5], // i – i – VI – VI
    [0, 3, 0, 4], // i – iv – i – V
];

/// Half-time kicks, syncopated around the clap on beat 3. The 808 plays along.
const KICKS: [[u8; 16]; 6] = [
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0],
    [1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 1, 0],
    [1, 0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0],
];

/// Half-time trap: sliding 808s, dark bells, clap on 3 and rolling hi-hats, 132–151 BPM
#[derive(Debug, Clone)]
pub struct TrapPlugin {}

impl Plugin for TrapPlugin {
    fn mode(&self) -> &'static str {
        "trap"
    }

    fn mode_string(&self) -> String {
        String::from("trap")
    }

    fn scale(&self) -> &[u8] {
        &TRAP_SCALE
    }

    fn chord_progression_from_seed(&self, seed: u32) -> Vec<usize> {
        let idx = (seed as usize) % TRAP_CHORD_PROGRESSIONS.len();
        TRAP_CHORD_PROGRESSIONS[idx].to_vec()
    }

    fn tempo_from_seed(&self, seed: u32) -> i32 {
        let variation = ((seed >> 8) % TRAP_BPM_VARIATION as u32) as i32 - TRAP_BPM_VARIATION / 2;
        TRAP_BPM_BASE + variation // 132–151
    }

    fn looped(&self) -> bool {
        true
    }

    fn bass_follows_kick(&self) -> bool {
        true
    }

    fn melody_density(&self) -> f32 {
        0.35
    }

    fn space(&self) -> Space {
        Space {
            echo: 0.28,
            reverb: 0.35,
        }
    }

    /// No wear here: this is for the loudness, and for the kick to cut through the 808.
    fn tape(&self) -> Option<Tape> {
        Some(Tape {
            wow: 0.0,
            flutter: 0.0,
            cutoff: 18_000.0,
            drive: 1.4,
            duck: 0.25,
        })
    }

    /// The melody rises from under water before the drop, and again in the break.
    fn shape(&self, kind: SectionKind, progress: f64) -> Shape {
        match kind {
            SectionKind::Intro => Shape {
                volume: 0.9,
                brightness: 0.035f64.powf(1.0 - progress),
            },
            SectionKind::Bridge => Shape {
                volume: 0.9,
                brightness: 0.06f64.powf(1.0 - progress),
            },
            SectionKind::Outro => Shape {
                volume: (1.0 - progress * progress) as f32,
                brightness: 0.05f64.powf(progress),
            },
            _ => Shape::default(),
        }
    }

    fn levels(&self) -> Levels {
        Levels {
            voice: 3.2,
            melody: 1.25,
            bass: 0.75,
            drums: 1.05,
            ..Default::default()
        }
    }

    /// Snare build-ups, and the silence before the drop.
    fn drum_fills(&self) -> &'static [[u8; 8]] {
        &[
            [FILL_SNARE, 0, 0, 0, 0, 0, 0, 0],
            [
                FILL_SNARE, 0, FILL_SNARE, 0, FILL_SNARE, FILL_SNARE, FILL_SNARE, FILL_SNARE,
            ],
            [
                FILL_SNARE | FILL_HAT,
                FILL_HAT,
                FILL_HAT,
                FILL_HAT,
                FILL_KICK,
                0,
                0,
                0,
            ],
        ]
    }

    /// Lead of the loop, an electric piano or a bell depending on the song.
    fn sample_melody_note(&self, note: MelodyNote, sample_rate: u32) -> Vec<StemSample> {
        let sr = f64::from(sample_rate);
        let total = (sr * note.duration) as usize;
        let hz = midi_to_hz(note.midi);
        let low = midi_to_hz(note.harmony_midi);
        let raw = if note.variant % 2 == 1 {
            let mut keys = electric_piano(sr, hz, total, 0.2);
            overlay_samples(&electric_piano(sr, low, total, 0.09), &mut keys);
            keys
        } else {
            bell(sr, hz, low, total)
        };
        stem(envelope(sr, &raw, 0.002, 0.0, 1.0, 0.03), note.byte_index)
    }

    /// Distant choir an octave below the bells.
    fn sample_voice_note(&self, note: MelodyNote, sample_rate: u32) -> Vec<StemSample> {
        let sr = f64::from(sample_rate);
        let total = (sr * note.duration) as usize;
        let hz = midi_to_hz(note.midi - 12.0);
        let tau = core::f64::consts::TAU;
        // Overtones shaped by the resonances of a mouth singing "ah"
        let partials: Vec<(f64, f64)> = (1..=14)
            .map(|n| {
                let f = hz * f64::from(n);
                let resonance = |center: f64, width: f64| (-((f - center) / width).powi(2)).exp();
                let level = 0.12 + resonance(720.0, 180.0) + 0.6 * resonance(1150.0, 200.0);
                (f64::from(n), level / f64::from(n).sqrt())
            })
            .collect();
        let raw: Vec<f32> = (0..total)
            .map(|i| {
                let t = i as f64 / sr;
                // Two singers, never quite together
                [(1.004, 4.7), (0.996, 5.3)]
                    .iter()
                    .map(|(detune, rate)| {
                        let phase = tau * hz * detune * t + 0.12 * (tau * rate * t).sin();
                        partials
                            .iter()
                            .map(|(n, level)| level * (n * phase).sin())
                            .sum::<f64>()
                    })
                    .sum::<f64>() as f32
                    * 0.03
            })
            .collect();
        stem(envelope(sr, &raw, 0.07, 0.0, 1.0, 0.09), note.byte_index)
    }

    /// 808: a sine that slides from the previous note, distorted enough to be heard on a phone.
    fn sample_bass_note(&self, note: BassNote, sample_rate: u32) -> Vec<StemSample> {
        let sr = f64::from(sample_rate);
        let total = (sr * note.duration) as usize;
        let slide = (note.previous_midi - note.midi).clamp(-12.0, 12.0);
        let tau = core::f64::consts::TAU;
        let mut phase = 0.0;
        let raw: Vec<f32> = (0..total)
            .map(|i| {
                let t = i as f64 / sr;
                let glide = slide * (-t / 0.045).exp();
                // The punch of the drum machine: a very short drop
                let punch = 9.0 * (-t / 0.012).exp();
                phase += tau * midi_to_hz(note.midi + glide + punch) / sr;
                let drive = 1.6 + 1.6 * (-6.0 * t).exp();
                (0.42 * (drive * phase.sin()).tanh() * (-0.8 * t).exp()) as f32
            })
            .collect();
        stem(envelope(sr, &raw, 0.003, 0.0, 1.0, 0.03), note.byte_index)
    }

    fn drum_pattern_from_seed(&self, seed: &[u8; 8]) -> DrumPattern {
        let kick = KICKS[seed[0] as usize % KICKS.len()];
        let sixteenths = seed[2] % 3 == 0;
        let mut steps = [DrumStep::default(); 16];
        for (offset, step) in steps.iter_mut().enumerate() {
            *step = DrumStep {
                kick: kick[offset] == 1,
                snare: offset == 8,
                hat: sixteenths || offset % 2 == 0,
                open_hat: offset == if seed[5] & 1 != 0 { 6 } else { 14 },
                offset,
                roll: 1,
            };
        }
        DrumPattern { steps }
    }

    /// Hi-hat rolls: a different figure in each bar, longer at the end of phrases.
    fn vary_step(&self, step: &mut DrumStep, bar: u64, draw: u64) {
        let strokes = [2, 3, 4, 2][(draw >> 4) as usize % 4];
        let start = [2, 4, 10, 12][(draw >> 8) as usize % 4];
        let length = if bar % 4 == 3 { 4 } else { 2 };
        let rolling = (start..start + length).contains(&step.offset);
        if rolling && (bar % 4 == 3 || draw % 4 != 0) {
            step.hat = true;
            step.open_hat = false;
            step.roll = strokes;
        }
    }

    fn sample_step(&self, step: &DrumStep, config: SampleStepConfig, samples: &mut Vec<f32>) {
        let sr = config.sample_rate;
        if step.kick {
            // Short and hard, the 808 takes over right after
            let body = pitch_sweep_sine(sr, 260.0, 52.0, 0.13, 0.85, 55.0);
            overlay_samples(&envelope(sr, &body, 0.0005, 0.11, 0.0, 0.015), samples);
        }
        if step.snare {
            // Several hands never clap at once: three bursts, then the tail
            let main = config.pattern == 8;
            let amp = if main { 0.5 } else { 0.2 };
            for (delay, duration, level) in
                [(0.0, 0.010, 0.7), (0.011, 0.010, 0.8), (0.023, 0.16, 1.0)]
            {
                let burst = snare_noise(sr, config.random, duration, amp * level);
                let burst = envelope(sr, &burst, 0.0, duration * 0.9, 0.0, duration * 0.1);
                let start = (sr * delay) as usize;
                for (out, s) in samples.iter_mut().skip(start).zip(burst) {
                    *out += s;
                }
            }
            let body = sine(sr, 210.0, 0.08, amp * 0.5);
            overlay_samples(&envelope(sr, &body, 0.0, 0.07, 0.0, 0.01), samples);
        }
        if step.hat {
            if step.open_hat {
                overlay_samples(&hat_noise(sr, config.random, 0.24, 0.16), samples);
            } else {
                let strokes = usize::from(step.roll.max(1));
                let spacing = config.step_duration / strokes as f64;
                let accent = if config.pattern % 4 == 0 { 0.2 } else { 0.14 };
                for i in 0..strokes {
                    // Rolls get louder stroke after stroke
                    let amp = accent * (0.6 + 0.4 * (i + 1) as f32 / strokes as f32);
                    let stroke = hat_noise(sr, config.random, spacing.min(0.045), amp);
                    let start = (sr * spacing * i as f64) as usize;
                    for (out, s) in samples.iter_mut().skip(start).zip(stroke) {
                        *out += s;
                    }
                }
            }
        }
    }

    /// Intro, drop, stripped verse, break, second drop.
    fn section_defs_from_seed(&self, seed: u32) -> Vec<SectionDef> {
        use SectionKind::*;
        let long = |bit: u32| (seed >> bit) & 1 == 0;
        let section = |kind, beats, voice, melody, bass, drums| SectionDef {
            kind,
            beats,
            stems: StemMask {
                voice,
                square: melody,
                triangle: bass,
                noise: drums,
                sfx: false,
            },
            silence_after: 0.0,
        };
        alloc::vec![
            section(Intro, 16, long(23), true, false, false),
            section(Chorus, 32, true, true, true, true),
            section(
                Verse,
                if long(16) { 48 } else { 32 },
                false,
                true,
                true,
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
            // Only the rhythm section, then only the melody
            section(
                Verse,
                if long(19) { 16 } else { 8 },
                false,
                false,
                true,
                true
            ),
            section(
                Bridge,
                if long(26) { 16 } else { 8 },
                true,
                true,
                false,
                false
            ),
            section(Chorus, 32, true, true, true, true),
            section(Outro, 16, true, true, false, false),
        ]
    }
}

/// Glassy bell with a short pluck in front, and a quiet second voice at `low` Hz.
fn bell(sr: f64, hz: f64, low: f64, total: usize) -> Vec<f32> {
    let tau = core::f64::consts::TAU;
    (0..total)
        .map(|i| {
            let t = i as f64 / sr;
            let phase = tau * hz * t;
            // The overtones of the bell are not harmonic and fade before the note
            let strike = 1.7 * (-9.0 * t).exp() + 0.25 * (-2.0 * t).exp();
            let bell = (phase + strike * (phase * 3.51).sin()).sin() * (-2.4 * t).exp();
            let air = 0.25 * (2.0 * phase + 0.5 * phase.sin()).sin() * (-5.0 * t).exp();
            let under = 0.3 * (tau * low * t).sin() * (-3.0 * t).exp();
            (0.24 * (bell + air + under)) as f32
        })
        .collect()
}
