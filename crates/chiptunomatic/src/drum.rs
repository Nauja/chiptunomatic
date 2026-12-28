use alloc::collections::VecDeque;

use alloc::boxed::Box;
use alloc::vec::Vec;

use crate::{
    constants::{HAT_PATTERNS, KICK_PATTERNS, SNARE_PATTERNS},
    plugin::{Plugin, SampleStepConfig, SectionKind, FILL_HAT, FILL_KICK, FILL_SNARE},
    random::{mix64, Random},
    SongMetadata,
};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrumStep {
    pub kick: bool,
    pub snare: bool,
    pub hat: bool,
    pub open_hat: bool,
    pub offset: usize,
    /// Hi-hat strokes within the step, 0 and 1 meaning a single one.
    pub roll: u8,
}

/// 16-step drum pattern
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrumPattern {
    pub steps: [DrumStep; 16],
}

impl DrumPattern {
    /// Return a random drum pattern from a 8 bytes seed
    pub fn from_seed(seed: &[u8; 8]) -> DrumPattern {
        let mut kick = KICK_PATTERNS[(seed[0] % 3) as usize];
        let snare = SNARE_PATTERNS[(seed[1] % 3) as usize];
        let hat = HAT_PATTERNS[(seed[2] % 3) as usize];

        if seed[3] & 0x03 == 0 {
            let slots = [6usize, 11, 14];
            kick[slots[(seed[4] % 3) as usize]] = 1;
        }

        let mut steps = [DrumStep::default(); 16];
        for offset in 0..16 {
            steps[offset] = DrumStep {
                kick: kick[offset] == 1,
                snare: snare[offset] == 1,
                hat: hat[offset] == 1,
                open_hat: false,
                offset,
                roll: 1,
            };
        }

        if seed[5] & 0x01 != 0 {
            steps[8].open_hat = true;
        }

        DrumPattern { steps }
    }

    /// Iterate the steps infinitely
    pub fn steps(self) -> Steps {
        Steps::new(self)
    }

    // Get the n-th step
    pub fn step(&self, n: u64) -> DrumStep {
        self.steps[(n % 16) as usize].clone()
    }
}

/// Yield the steps of a drum pattern infinitely
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Steps {
    pattern: DrumPattern,
    step: u64,
}

impl Steps {
    pub fn new(pattern: DrumPattern) -> Self {
        Self { pattern, step: 0 }
    }
}

impl Iterator for Steps {
    type Item = DrumStep;

    fn next(&mut self) -> Option<Self::Item> {
        let i = self.step;
        self.step = (self.step + 1) % 16;
        Some(self.pattern.step(i))
    }
}

/// Longest a drum hit can ring, in seconds.
const MAX_HIT_SECONDS: f64 = 0.5;

/// Play the drum pattern of a song sample by sample, with fills at the end of sections
#[derive(Default, Debug, Clone)]
pub struct SampleDrum {
    pattern: DrumPattern,
    /// Next step to play, counted from the start of the song
    step: u64,
    /// Samples elapsed since the start of the song
    position: u64,
    /// Hits still ringing
    ringing: VecDeque<f32>,
}

impl SampleDrum {
    pub fn set_drum_pattern(&mut self, pattern: DrumPattern) {
        self.pattern = pattern;
    }

    pub fn with_drum_pattern(mut self, pattern: DrumPattern) -> Self {
        self.pattern = pattern;
        self
    }

    /// Go back to the start of the song
    pub fn reset(&mut self) {
        self.step = 0;
        self.position = 0;
        self.ringing.clear();
    }

    /// Next sample while the song is paused: let the last hits ring out
    pub fn ring_out(&mut self) -> f32 {
        self.ringing.pop_front().unwrap_or_default()
    }

    pub fn next(
        &mut self,
        metadata: &SongMetadata,
        plugin: &Box<dyn Plugin>,
        sample_rate: u32,
        random: &mut Box<dyn Random>,
    ) -> f32 {
        // Steps are placed from the start of the song so that rounding never adds up
        let step_samples = metadata.timing.sixteenth * f64::from(sample_rate);
        loop {
            let swing = if self.step % 2 == 1 {
                plugin.swing()
            } else {
                0.0
            };
            if step_samples <= 0.0
                || self.position < ((self.step as f64 + swing) * step_samples).round() as u64
            {
                break;
            }
            self.hit(metadata, plugin, sample_rate, random);
            self.step += 1;
        }
        self.position += 1;
        self.ring_out()
    }

    /// Drums of the current step, `None` when they are silent in this section
    fn current_step(&self, metadata: &SongMetadata, plugin: &Box<dyn Plugin>) -> Option<DrumStep> {
        let offset = (self.step % 16) as usize;
        let mut step = self.pattern.steps[offset];
        let Some((section, beat)) = metadata.section_at(self.step / 4) else {
            return Some(step);
        };
        if !section.stems.noise {
            return None;
        }

        let fills = plugin.drum_fills();
        if beat + 2 >= section.beats && !fills.is_empty() {
            // Second half of the last bar
            let seed = metadata.rng_seed ^ (self.step / 16);
            let fill = fills[(mix64(seed) % fills.len() as u64) as usize][offset % 8];
            step.kick = fill & FILL_KICK != 0;
            step.snare = fill & FILL_SNARE != 0;
            step.hat = fill & FILL_HAT != 0;
            step.open_hat = false;
            step.roll = 1;
        } else if beat == 0 && offset == 0 && section.kind == SectionKind::Chorus {
            step.kick = true;
            step.hat = true;
            step.open_hat = true;
        } else {
            let bar = beat / 4;
            // The same for a whole bar, so that plugins can plan a figure over several steps
            let draw = mix64(metadata.rng_seed ^ (self.step / 16) << 20);
            plugin.vary_step(&mut step, bar, draw);
        }
        Some(step)
    }

    fn hit(
        &mut self,
        metadata: &SongMetadata,
        plugin: &Box<dyn Plugin>,
        sample_rate: u32,
        random: &mut Box<dyn Random>,
    ) {
        let Some(step) = self.current_step(metadata, plugin) else {
            return;
        };
        if !(step.kick || step.snare || step.hat) {
            return;
        }

        let sample_rate = f64::from(sample_rate);
        let mut samples = Vec::new();
        samples.resize((sample_rate * MAX_HIT_SECONDS) as usize, 0.0);
        plugin.sample_step(
            &step,
            SampleStepConfig {
                sample_rate,
                step_duration: metadata.timing.sixteenth,
                pattern: step.offset,
                color: metadata.seed.get(step.offset % 8).copied().unwrap_or(0),
                random,
            },
            &mut samples,
        );
        let len = samples.iter().rposition(|&s| s != 0.0).map_or(0, |i| i + 1);
        if self.ringing.len() < len {
            self.ringing.resize(len, 0.0);
        }

        // No two hits of a player are exactly as loud
        let variation = (mix64(metadata.rng_seed ^ (self.step << 32)) >> 48) as f32 / 65536.0;
        let velocity = 0.88 + 0.12 * variation;
        for (out, sample) in self.ringing.iter_mut().zip(&samples[..len]) {
            *out += sample * velocity;
        }
    }
}
