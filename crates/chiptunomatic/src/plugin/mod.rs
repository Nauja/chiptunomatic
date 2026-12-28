use core::fmt::Debug;

use alloc::boxed::Box;
pub use alloc::string::String;
pub use alloc::vec::Vec;
use dyn_clone::DynClone;

use crate::random::Random;
use crate::synth::{envelope, midi_to_hz, vibrato_sine};
use crate::{
    constants::PENTATONIC_MINOR, BassNote, ChordNote, DrumPattern, DrumStep, MelodyNote, StemSample,
};

pub mod chiptune;
mod instruments;
pub mod koto;
pub mod lofi;
pub mod medieval;
pub mod metal;
pub mod persian;
pub mod rap;
pub mod rock;
pub mod samba;
pub mod toy;
pub mod trap;

#[derive(Debug)]
pub struct SampleStepConfig<'a> {
    pub sample_rate: f64,
    pub step_duration: f64,
    pub pattern: usize,
    pub color: u8,
    pub random: &'a mut Box<dyn Random>,
}

/// Controls which stems are audible in a song section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StemMask {
    pub voice: bool,
    pub square: bool,
    pub triangle: bool,
    pub noise: bool,
    pub sfx: bool,
}

impl StemMask {
    pub const ALL: Self = Self {
        voice: true,
        square: true,
        triangle: true,
        noise: true,
        sfx: true,
    };
}

impl Default for StemMask {
    fn default() -> Self {
        Self::ALL
    }
}

/// Role of a section. Sections of the same kind share their melodic theme.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionKind {
    Intro,
    #[default]
    Verse,
    PreChorus,
    Chorus,
    Bridge,
    Outro,
}

/// One entry in a plugin's song-structure table.
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct SectionDef {
    pub kind: SectionKind,
    /// Length of this section in beats (rounded up to whole 4-beat bars).
    pub beats: u64,
    /// Which stems are audible during this section.
    pub stems: StemMask,
    /// Seconds of silence inserted after this section ends.
    pub silence_after: f64,
}

/// What a bass note plays relative to the current chord.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BassTone {
    Root,
    Fifth,
    Octave,
    /// Scale tone next to the root of the following chord, leading into it.
    Approach,
    Rest,
}

/// One bar of bass: `(length in sixteenths, tone)`, lengths adding up to 16.
pub type BassPattern = &'static [(u8, BassTone)];

/// Amount of echo and reverb, from 0 (dry) to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Space {
    pub echo: f32,
    pub reverb: f32,
}

/// Chord built on a scale degree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChordShape {
    /// What follows the root in the name of the chord, e.g. `m9`.
    pub suffix: &'static str,
    /// Notes to play, in semitones above the root. The bass already plays the root.
    pub intervals: [u8; 4],
}

/// Wear of an old tape machine, applied to the whole mix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tape {
    /// Slow pitch drift, as a fraction of the pitch.
    pub wow: f64,
    /// Fast pitch drift, as a fraction of the pitch.
    pub flutter: f64,
    /// Frequency in Hz above which the sound is dulled.
    pub cutoff: f64,
    /// Saturation, 1 being gentle.
    pub drive: f32,
    /// How much the kick pushes the other stems down, from 0 to 1.
    pub duck: f32,
}

/// How the mix evolves within a section.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    /// Volume, 1 leaving it unchanged.
    pub volume: f32,
    /// Factor applied to [`Tape::cutoff`].
    pub brightness: f64,
}

impl Default for Shape {
    fn default() -> Self {
        Self {
            volume: 1.0,
            brightness: 1.0,
        }
    }
}

/// Gain of each stem, 1 leaving it unchanged.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Levels {
    pub voice: f32,
    pub melody: f32,
    pub bass: f32,
    pub drums: f32,
    pub sfx: f32,
}

impl Default for Levels {
    fn default() -> Self {
        Self {
            voice: 1.0,
            melody: 1.0,
            bass: 1.0,
            drums: 1.0,
            sfx: 1.0,
        }
    }
}

/// Bits of a [`Plugin::drum_fills`] step.
pub const FILL_KICK: u8 = 1;
pub const FILL_SNARE: u8 = 2;
pub const FILL_HAT: u8 = 4;

pub trait Plugin: Debug + DynClone + Send {
    /// Return the mode name
    fn mode(&self) -> &'static str;
    fn mode_string(&self) -> String;

    /// Return the melody scale
    fn scale(&self) -> &[u8] {
        &PENTATONIC_MINOR
    }

    /// Generate a chord progression from a seed
    fn chord_progression_from_seed(&self, seed: u32) -> Vec<usize>;
    /// Generate a tempo from a seed
    fn tempo_from_seed(&self, seed: u32) -> i32;
    /// Sample the square wave of a melody note
    fn sample_melody_note(&self, note: MelodyNote, sample_rate: u32) -> Vec<StemSample>;
    /// Sample the triangle wave of a bass note
    fn sample_bass_note(&self, note: BassNote, sample_rate: u32) -> Vec<StemSample>;

    /// Whether this plugin produces SFX on the sfx stem.
    /// Defaults to false; override to true in plugins that implement `sample_sfx_note`.
    fn has_sfx(&self) -> bool {
        false
    }

    /// Sample an SFX note for a dedicated effects stem.
    /// The default returns silence; plugins override for style-specific SFX.
    fn sample_sfx_note(&self, _note: MelodyNote, _sample_rate: u32) -> Vec<StemSample> {
        Vec::new()
    }

    /// Sample a voice note (humming/singing) following the melody.
    /// The default produces a gentle vibrato sine that blends across all modes;
    /// plugins may override for a style-specific vocal timbre.
    fn sample_voice_note(&self, note: MelodyNote, sample_rate: u32) -> Vec<StemSample> {
        let sr = sample_rate as f64;
        let total = (sr * note.duration).floor() as usize;
        if total == 0 {
            return Vec::new();
        }
        let dur = total as f64 / sr;
        // 5.5 Hz vibrato, ±1.5 % depth — standard human vocal vibrato parameters.
        let raw = vibrato_sine(sr, midi_to_hz(note.midi), dur, 0.12, 5.5, 0.015);
        let shaped = envelope(sr, &raw, 0.030, 0.080, 0.75, 0.10);
        (0..total)
            .map(|i| StemSample {
                value: shaped.get(i).copied().unwrap_or(0.0),
                byte_index: note.byte_index,
            })
            .collect()
    }

    /// Sample a drum step
    fn sample_step<'a>(
        &self,
        step: &DrumStep,
        config: SampleStepConfig<'a>,
        samples: &mut Vec<f32>,
    );

    /// Chords of each scale degree, for styles led by chords.
    ///
    /// When set, the `square` stem plays these chords through [`Plugin::sample_chord`] and the
    /// melody only drives the `voice` stem.
    fn chords(&self) -> Option<&'static [ChordShape]> {
        None
    }

    /// Sample a chord on the square stem. Only used when [`Plugin::chords`] is set.
    fn sample_chord(&self, _note: ChordNote, _sample_rate: u32) -> Vec<StemSample> {
        Vec::new()
    }

    /// Tape wear of this style, `None` for a clean sound.
    fn tape(&self) -> Option<Tape> {
        None
    }

    /// Volume and brightness at a point of a section, `progress` going from 0 to 1.
    fn shape(&self, _kind: SectionKind, _progress: f64) -> Shape {
        Shape::default()
    }

    /// Whether the melody is made of short phrases separated by long rests, rather than
    /// playing all the time.
    fn sparse_melody(&self) -> bool {
        false
    }

    /// Whether the song is built on one loop, as if sampled: all the sections share the same
    /// theme, which hardly varies.
    fn looped(&self) -> bool {
        false
    }

    /// Whether the bass plays together with the kick drum instead of [`Plugin::bass_patterns`].
    fn bass_follows_kick(&self) -> bool {
        false
    }

    /// Whether the roots of the bass are kept between F#1 and F2 in all keys.
    fn low_bass(&self) -> bool {
        self.bass_follows_kick()
    }

    /// Rhythms of a bar of melody, for sparse, normal and busy bars. Each one is made of up to
    /// 8 durations adding up to 16 sixteenths.
    fn rhythms(&self) -> [&'static [&'static [u8]]; 3] {
        crate::note::RHYTHMS
    }

    /// Rhythms of the chords in a bar, as durations adding up to 16 sixteenths.
    fn comping(&self) -> &'static [&'static [u8]] {
        crate::note::COMPING
    }

    /// Change a drum step from one bar to the next. `bar` counts from the start of the section
    /// and `draw` is a random number drawn once per bar.
    fn vary_step(&self, _step: &mut DrumStep, _bar: u64, _draw: u64) {}

    /// Bass figures of this style. One is picked per song, and choruses use the next one.
    fn bass_patterns(&self) -> &'static [BassPattern] {
        use BassTone::*;
        &[
            &[(8, Root), (8, Fifth)],
            &[(6, Root), (2, Root), (4, Fifth), (4, Approach)],
        ]
    }

    /// How busy the melody is, from 0 (long notes) to 1 (short notes).
    /// The file content shifts this further.
    fn melody_density(&self) -> f32 {
        0.45
    }

    /// Fills replacing the second half of the last bar of a section, as `FILL_*` bits per step.
    fn drum_fills(&self) -> &'static [[u8; 8]] {
        &[
            [2, 0, 2, 0, 2, 2, 2, 2],
            [1, 0, 2, 2, 1, 0, 2, 2],
            [2, 2, 0, 2, 2, 0, 2, 2],
        ]
    }

    /// Delay of every second sixteenth of the drums, as a fraction of a sixteenth.
    fn swing(&self) -> f64 {
        0.0
    }

    /// Balance between the stems of this style.
    fn levels(&self) -> Levels {
        Levels::default()
    }

    /// Echo and reverb of this style.
    fn space(&self) -> Space {
        Space {
            echo: 0.2,
            reverb: 0.2,
        }
    }

    /// Build a 16-step drum pattern from an 8-byte seed.
    /// Plugins override this to return sparser or style-specific patterns.
    fn drum_pattern_from_seed(&self, seed: &[u8; 8]) -> DrumPattern {
        DrumPattern::from_seed(seed)
    }

    /// Return a fixed section table for this plugin.
    /// An empty slice (the default) uses the common seed-driven structure.
    fn section_defs(&self) -> &'static [SectionDef] {
        &[]
    }

    /// Generate the section table from the song seed.
    /// Override for seed-driven variation; default uses `section_defs()` when it is not empty.
    fn section_defs_from_seed(&self, seed: u32) -> Vec<SectionDef> {
        match self.section_defs() {
            [] => chiptune::classical_section_defs_from_seed(seed),
            defs => defs.to_vec(),
        }
    }
}

dyn_clone::clone_trait_object!(Plugin);

pub(crate) fn overlay_samples(src: &Vec<f32>, dst: &mut Vec<f32>) {
    for i in 0..dst.len().min(src.len()) {
        dst[i] += src[i];
    }
}
