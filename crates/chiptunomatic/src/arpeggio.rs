use alloc::boxed::Box;
use alloc::vec::Vec;
use getset::{Getters, Setters};

use crate::constants::CHORD_BEATS;
use crate::note::{harmony_below, is_chord_tone};
use crate::plugin::Plugin;
use crate::{MelodyNote, Note, SongMetadata};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArpeggioPattern {
    #[default]
    Up,
    Down,
    /// Ping-pong: 0 → N-1 → 1 → N-1 → … (endpoints not doubled).
    UpDown,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArpeggiatorConfig {
    /// How many sub-notes each melody note is split into.
    /// 0 and 1 leave the melody unchanged.
    pub subdivisions: u8,
    pub pattern: ArpeggioPattern,
}

/// Wraps [`SongNoteReader`] and expands each [`SongNote::Melody`] into
/// `subdivisions` shorter sub-notes cycling through the active chord tones.
/// Other notes pass through unchanged.
#[derive(Default, Debug, Clone, PartialEq, Getters, Setters)]
pub struct Arpeggiator {
    #[getset(get = "pub", get_mut = "pub", set = "pub")]
    config: ArpeggiatorConfig,
    melody_time: f64,
}

impl Arpeggiator {
    pub fn with_config(self, config: ArpeggiatorConfig) -> Self {
        Self { config, ..self }
    }

    /// Reset the melody time
    pub fn reset(&mut self) {
        self.melody_time = 0.0
    }

    /// Expand a note.
    /// Bass notes are kept unchanged
    pub fn expand_note(
        &mut self,
        metadata: &SongMetadata,
        plugin: &Box<dyn Plugin>,
        note: &Note,
    ) -> Vec<Note> {
        if let Note::Melody(note) = note {
            let n = self.config.subdivisions.max(1) as usize;
            let bar = self.melody_time / metadata.timing.beat_duration / CHORD_BEATS as f64;
            self.melody_time += note.duration;
            if n == 1 || note.velocity == 0.0 {
                return alloc::vec![Note::Melody(*note)];
            }

            // The epsilon absorbs rounding errors of the accumulated time
            let chord = metadata.chord_degree_at_bar((bar + 1e-6) as u64);
            let scale = plugin.scale();
            let base = note.midi as i32 - i32::from(scale[note.degree]);
            // Chord tones from the root up
            let tones: Vec<usize> = (chord..chord + scale.len())
                .filter(|d| is_chord_tone(scale, chord, d % scale.len()))
                .collect();

            (0..n)
                .map(|i| {
                    let tone = tones[self.tone_index(i, tones.len())];
                    let degree = tone % scale.len();
                    let octave = (tone / scale.len()) as i32;
                    let midi = base + i32::from(scale[degree]) + 12 * octave;
                    Note::Melody(MelodyNote {
                        midi: f64::from(midi).clamp(21.0, 108.0),
                        harmony_midi: f64::from(harmony_below(
                            scale,
                            chord,
                            base - 12 * note.octave,
                            midi,
                        ))
                        .clamp(21.0, 108.0),
                        duration: note.duration / n as f64,
                        degree,
                        octave: note.octave + octave,
                        index: note.index * n as u64 + i as u64,
                        ..*note
                    })
                })
                .collect()
        } else {
            let mut notes: Vec<Note> = Default::default();
            notes.push(*note);
            notes
        }
    }

    /// Expand multiple notes.
    /// Bass notes are kept unchanged
    pub fn expand_notes(
        &mut self,
        metadata: &SongMetadata,
        plugin: &Box<dyn Plugin>,
        notes: &[Note],
    ) -> Vec<Note> {
        notes
            .iter()
            .map(|n| self.expand_note(metadata, plugin, n))
            .flatten()
            .collect()
    }

    fn tone_index(&self, i: usize, num_tones: usize) -> usize {
        match self.config.pattern {
            ArpeggioPattern::Up => i % num_tones,
            ArpeggioPattern::Down => (num_tones - 1) - i % num_tones,
            ArpeggioPattern::UpDown => {
                // period = 2*(N-1): e.g. N=3 → 0,1,2,1, 0,1,2,1, …
                let cycle = ((num_tones - 1) * 2).max(1);
                let pos = i % cycle;
                if pos < num_tones {
                    pos
                } else {
                    cycle - pos
                }
            }
        }
    }
}
