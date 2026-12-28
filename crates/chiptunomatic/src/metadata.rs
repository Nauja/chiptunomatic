//! [`SongMetadata`] construction from seeds, strings, or filesystem paths.

use core::fmt::Display;

use alloc::{string::String, vec::Vec};

use crate::constants::{CHORD_BEATS, NOTE_NAMES};
use crate::plugin::{SectionDef, SectionKind, StemMask};
use crate::DrumPattern;

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Timing {
    pub bpm: i32,
    pub beat_duration: f64,
    pub sixteenth: f64,
}

impl Timing {
    pub fn from_bpm(bpm: i32) -> Self {
        let beat_duration = 60.0 / f64::from(bpm);
        Self {
            bpm,
            beat_duration,
            sixteenth: beat_duration / 4.0,
        }
    }
}

/// Timing, key, BPM, chords, drum loop, etc. derived from a file seed.
#[derive(Default, Debug, Clone, PartialEq)]
pub struct SongMetadata {
    pub seed: Vec<u8>,
    pub rng_seed: u64,
    pub root_semitone: u8,
    pub bpm: i32,
    pub chord_progression: Vec<usize>,
    pub chord_description: String,
    pub timing: Timing,
    pub total_beats: u64,
    /// Exact playback length in seconds, silences between sections included.
    pub total_duration: f64,
    pub total_duration_str: String,
    pub data_byte_len: u64,
    pub data_byte_len_str: String,
    pub drum_pattern: DrumPattern,
    pub drum_seed: [u8; 8],
    /// Song structure; the beats of all sections add up to `total_beats`.
    pub sections: Vec<SectionDef>,
}

impl SongMetadata {
    /// Number of 4-beat bars in the song.
    pub fn total_bars(&self) -> u64 {
        self.total_beats / CHORD_BEATS as u64
    }

    /// Section playing at `beat`, and how many beats into that section we are.
    pub fn section_at(&self, beat: u64) -> Option<(&SectionDef, u64)> {
        let mut start = 0;
        for section in &self.sections {
            if beat < start + section.beats {
                return Some((section, beat - start));
            }
            start += section.beats;
        }
        None
    }

    /// Scale degree of the chord root for a bar.
    ///
    /// The progression restarts with every section so that sections always begin on its first
    /// chord. The bridge starts halfway through for contrast, and the last bar of the song
    /// resolves to the tonic.
    pub fn chord_degree_at_bar(&self, bar: u64) -> usize {
        let len = self.chord_progression.len() as u64;
        if len == 0 || bar + 1 >= self.total_bars() {
            return 0;
        }
        let (bar, shift) = match self.section_at(bar * CHORD_BEATS as u64) {
            Some((s, beat)) if s.kind == SectionKind::Bridge => {
                (beat / CHORD_BEATS as u64, len / 2)
            }
            Some((_, beat)) => (beat / CHORD_BEATS as u64, 0),
            None => (bar, 0),
        };
        self.chord_progression[((bar + shift) % len) as usize]
    }
}

/// Fit a song structure into `total_beats` beats.
///
/// Files too small for the whole structure get a shorter one that still has a beginning, a
/// hook and an end, instead of the first few seconds of the full song.
pub(crate) fn fit_sections(full: &[SectionDef], total_beats: u64) -> Vec<SectionDef> {
    if full.iter().map(|s| s.beats).sum::<u64>() <= total_beats {
        return full.to_vec();
    }

    let make = |kind: SectionKind, beats: u64, silence_after: f64| SectionDef {
        kind,
        beats,
        silence_after,
        stems: full
            .iter()
            .find(|s| s.kind == kind)
            .map_or(StemMask::ALL, |s| s.stems),
    };

    const BOOKEND: u64 = 8;
    const BODY: u64 = 16;
    const TAIL: f64 = 1.5;
    if total_beats < 2 * BOOKEND + BODY {
        return alloc::vec![make(SectionKind::Chorus, total_beats, TAIL)];
    }

    let mut sections = alloc::vec![make(SectionKind::Intro, BOOKEND, 0.0)];
    let body = total_beats - 2 * BOOKEND;
    let count = body / BODY;
    for i in 0..count {
        // Always finish on a chorus, which also takes the beats left over.
        let kind = if (count - i) % 2 == 1 {
            SectionKind::Chorus
        } else {
            SectionKind::Verse
        };
        let extra = if i + 1 == count { body % BODY } else { 0 };
        sections.push(make(kind, BODY + extra, 0.0));
    }
    sections.push(make(SectionKind::Outro, BOOKEND, TAIL));
    sections
}

impl Display for SongMetadata {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        writeln!(
            f,
            "root: {} bpm: {} beats: {}",
            NOTE_NAMES[usize::from(self.root_semitone) % 12],
            self.bpm,
            self.total_beats
        )?;
        writeln!(
            f,
            "duration: {} data: {}",
            self.total_duration_str, self.data_byte_len_str
        )?;
        writeln!(f, "chords: {}", self.chord_description)
    }
}
