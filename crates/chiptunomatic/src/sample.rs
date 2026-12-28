use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::vec::Vec;

use crate::consumer::Consume;
use crate::plugin::Plugin;
use crate::synth::{envelope, midi_to_hz, square, triangle};
use crate::{BassNote, ChordNote, MelodyNote, Note};

/// Sample of an individual stem
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct StemSample {
    pub value: f32,
    pub byte_index: u64,
}

/// Single sample of the stems
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct StemsSample {
    pub voice: StemSample,
    pub square: StemSample,
    pub triangle: StemSample,
    pub noise: f32,
    pub sfx: StemSample,
}

pub trait SampleStem {
    /// Sample the square stem
    fn sample_square(&self, sample_rate: u32) -> Vec<StemSample>;
    /// Sample the triangle stem
    fn sample_triangle(&self, sample_rate: u32) -> Vec<StemSample>;
}

pub trait DescribeNote {
    fn midi(&self) -> f64;
    fn duration(&self) -> f64;
    fn byte_index(&self) -> u64;
}

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct SquareNote {
    pub midi: f64,
    pub duration: f64,
    pub amp: f32,
    pub duty: f64,
    pub byte_index: u64,
}

impl DescribeNote for SquareNote {
    fn midi(&self) -> f64 {
        self.midi
    }

    fn duration(&self) -> f64 {
        self.duration
    }

    fn byte_index(&self) -> u64 {
        self.byte_index
    }
}

impl SampleStem for SquareNote {
    fn sample_square(&self, sample_rate: u32) -> Vec<StemSample> {
        let sample_rate = sample_rate as f64;
        let total_samples = (sample_rate * self.duration).floor() as usize;
        if total_samples == 0 {
            return Vec::new();
        }

        let dur_sec = total_samples as f64 / sample_rate;
        let chunk = square(
            sample_rate,
            midi_to_hz(self.midi),
            dur_sec,
            self.amp,
            self.duty,
        );
        let chunk = envelope(sample_rate, &chunk, 0.005, 0.05, 0.7, 0.05);
        let mut samples = Vec::new();
        for (i, &s) in chunk.iter().enumerate() {
            if i >= total_samples {
                break;
            }

            samples.push(StemSample {
                value: s,
                byte_index: self.byte_index,
            });
        }

        samples
    }

    fn sample_triangle(&self, _sample_rate: u32) -> Vec<StemSample> {
        Default::default()
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct TriangleNote {
    pub midi: f64,
    pub duration: f64,
    pub byte_index: u64,
}

impl DescribeNote for TriangleNote {
    fn midi(&self) -> f64 {
        self.midi
    }

    fn duration(&self) -> f64 {
        self.duration
    }

    fn byte_index(&self) -> u64 {
        self.byte_index
    }
}

impl SampleStem for TriangleNote {
    fn sample_square(&self, _sample_rate: u32) -> Vec<StemSample> {
        Default::default()
    }

    fn sample_triangle(&self, sample_rate: u32) -> Vec<StemSample> {
        let sample_rate = sample_rate as f64;
        let total_beats = (sample_rate as f64 * self.duration).floor() as usize;
        if total_beats == 0 {
            return Vec::new();
        }

        let dur_sec = total_beats as f64 / sample_rate;
        let chunk = triangle(sample_rate, midi_to_hz(self.midi), dur_sec, 0.25);
        let chunk = envelope(sample_rate, &chunk, 0.005, 0.05, 0.7, 0.05);
        let mut samples = Vec::new();
        for (i, &s) in chunk.iter().enumerate() {
            if i >= total_beats {
                break;
            }

            samples.push(StemSample {
                value: s,
                byte_index: self.byte_index,
            });
        }

        samples
    }
}

/// Turn a running time into whole numbers of samples without accumulating rounding errors
#[derive(Default, Debug, Clone, Copy, PartialEq)]
struct SampleClock {
    time: f64,
    samples: u64,
}

impl SampleClock {
    /// Advance by `duration` seconds and return how many samples that covers
    fn advance(&mut self, duration: f64, sample_rate: u32) -> usize {
        self.time += duration;
        let end = (self.time * f64::from(sample_rate)).round() as u64;
        let count = end.saturating_sub(self.samples);
        self.samples = self.samples.max(end);
        count as usize
    }
}

/// Sample the voice, square and triangle stems
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Sampler {
    melody_notes: VecDeque<MelodyNote>,
    bass_notes: VecDeque<BassNote>,
    melody_clock: SampleClock,
    bass_clock: SampleClock,
    chord_notes: VecDeque<ChordNote>,
    chord_clock: SampleClock,
    voice_samples: VecDeque<StemSample>,
    sfx_samples: VecDeque<StemSample>,
    square_samples: VecDeque<StemSample>,
    triangle_samples: VecDeque<StemSample>,
    // What still rings from the previous notes
    voice_tail: Vec<f32>,
    square_tail: Vec<f32>,
    triangle_tail: Vec<f32>,
}

impl Consume for Sampler {
    type Item = Note;

    fn push(&mut self, note: Note) {
        match note {
            Note::Melody(n) => self.melody_notes.push_back(n),
            Note::Bass(n) => self.bass_notes.push_back(n),
            Note::Chord(n) => self.chord_notes.push_back(n),
        }
    }

    fn extend(&mut self, notes: &[Note]) {
        for note in notes {
            self.push(*note);
        }
    }

    fn capacity(&self) -> usize {
        self.melody_notes.capacity().min(self.bass_notes.capacity())
    }

    fn len(&self) -> usize {
        self.melody_notes.len().min(self.bass_notes.len())
    }

    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Sampler {
    /// Return the next sample, or None if more notes are needed
    pub fn sample(&mut self, plugin: &Box<dyn Plugin>, sample_rate: u32) -> Option<StemsSample> {
        // The voice always covers the melody notes, the square stem may play chords instead
        while self.voice_samples.is_empty() {
            let note = self.melody_notes.pop_front()?;
            self.play_melody(note, plugin, sample_rate);
        }
        while self.square_samples.is_empty() {
            let note = self.chord_notes.pop_front()?;
            self.play_chord(note, plugin, sample_rate);
        }
        while self.triangle_samples.is_empty() {
            let note = self.bass_notes.pop_front()?;
            self.play_bass(note, plugin, sample_rate);
        }

        Some(StemsSample {
            voice: self.voice_samples.pop_front().unwrap_or_default(),
            square: self.square_samples.pop_front()?,
            triangle: self.triangle_samples.pop_front()?,
            noise: 0.0,
            sfx: self.sfx_samples.pop_front().unwrap_or_default(),
        })
    }

    /// Sample the notes currently in the buffer
    pub fn samples(&mut self, plugin: &Box<dyn Plugin>, sample_rate: u32) -> Vec<StemsSample> {
        core::iter::from_fn(|| self.sample(plugin, sample_rate)).collect()
    }

    fn play_melody(&mut self, mut note: MelodyNote, plugin: &Box<dyn Plugin>, sample_rate: u32) {
        let count = self.melody_clock.advance(note.duration, sample_rate);
        note.duration = exact_duration(count, sample_rate);

        let has_chords = plugin.chords().is_some();
        let (mut square, mut voice) = (Vec::new(), Vec::new());
        if note.velocity > 0.0 {
            if !has_chords {
                square = plugin.sample_melody_note(note, sample_rate);
            }
            voice = plugin.sample_voice_note(note, sample_rate);
        }
        if !has_chords {
            queue(
                &mut self.square_samples,
                &mut self.square_tail,
                square,
                count,
                note.velocity,
            );
        }
        queue(
            &mut self.voice_samples,
            &mut self.voice_tail,
            voice,
            count,
            note.velocity,
        );

        // Effects may outlast the note: mix them with what is still playing
        let sfx = plugin.sample_sfx_note(note, sample_rate);
        if self.sfx_samples.len() < sfx.len() {
            self.sfx_samples.resize(sfx.len(), Default::default());
        }
        for (out, sample) in self.sfx_samples.iter_mut().zip(&sfx) {
            out.value += sample.value;
            out.byte_index = sample.byte_index;
        }
    }

    fn play_chord(&mut self, mut note: ChordNote, plugin: &Box<dyn Plugin>, sample_rate: u32) {
        let count = self.chord_clock.advance(note.duration, sample_rate);
        note.duration = exact_duration(count, sample_rate);
        let samples = plugin.sample_chord(note, sample_rate);
        queue(
            &mut self.square_samples,
            &mut self.square_tail,
            samples,
            count,
            note.velocity,
        );
    }

    fn play_bass(&mut self, mut note: BassNote, plugin: &Box<dyn Plugin>, sample_rate: u32) {
        let count = self.bass_clock.advance(note.duration, sample_rate);
        note.duration = exact_duration(count, sample_rate);
        let samples = if note.velocity > 0.0 {
            plugin.sample_bass_note(note, sample_rate)
        } else {
            Vec::new()
        };
        queue(
            &mut self.triangle_samples,
            &mut self.triangle_tail,
            samples,
            count,
            note.velocity,
        );
    }
}

/// Duration for which plugins, which round down, render exactly `count` samples
fn exact_duration(count: usize, sample_rate: u32) -> f64 {
    (count as f64 + 0.5) / f64::from(sample_rate)
}

/// Append exactly `count` samples to a stem. Longer notes keep ringing under the next ones.
fn queue(
    stem: &mut VecDeque<StemSample>,
    tail: &mut Vec<f32>,
    samples: Vec<StemSample>,
    count: usize,
    velocity: f32,
) {
    let start = stem.len();
    stem.extend(samples.iter().take(count).map(|s| StemSample {
        value: s.value * velocity,
        ..*s
    }));
    stem.resize(start + count, Default::default());

    if !tail.is_empty() {
        for (out, value) in stem.iter_mut().skip(start).zip(tail.iter()) {
            out.value += value;
        }
        tail.drain(..count.min(tail.len()));
    }
    if samples.len() > count {
        let rest = &samples[count..];
        if tail.len() < rest.len() {
            tail.resize(rest.len(), 0.0);
        }
        for (out, sample) in tail.iter_mut().zip(rest) {
            *out += sample.value * velocity;
        }
    }
}
