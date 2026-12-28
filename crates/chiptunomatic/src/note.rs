//! Composition: turns the byte stream into melody and bass notes, one bar at a time.
//!
//! Every bar owns an equal slice of the file. All its bytes are folded into a running hash, so
//! that changing any byte of the file changes the song from that bar on. Each kind of section
//! has a four-bar theme, written from the file the first time it is needed and then recalled
//! with small variations, which is what makes choruses recognisable.

use alloc::boxed::Box;
use alloc::collections::vec_deque::VecDeque;
use alloc::vec::Vec;

use crate::{
    constants::{BASS_BASE, CHORD_BEATS, MELODY_BASE},
    consumer::Consume,
    plugin::{BassTone, Plugin, SectionKind},
    random::mix64,
    DescribeNote, SongMetadata,
};

/// Note for the melody
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct MelodyNote {
    pub midi: f64,
    pub harmony_midi: f64,
    pub duration: f64,
    pub degree: usize,
    pub octave: i32,
    pub byte_index: u64,
    /// Position of this note in the melody.
    pub index: u64,
    /// Number drawn once per song, for styles having several lead instruments.
    pub variant: u8,
    /// Loudness from 0 (rest) to 1.
    pub velocity: f32,
}

impl DescribeNote for MelodyNote {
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

/// Note for the bass
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct BassNote {
    pub midi: f64,
    /// Pitch of the note before, to slide from; the same as `midi` when there is none.
    pub previous_midi: f64,
    pub duration: f64,
    pub byte_index: u64,
    /// Loudness from 0 (rest) to 1.
    pub velocity: f32,
}

impl DescribeNote for BassNote {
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

/// Chord played as a whole
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct ChordNote {
    /// Pitches from low to high.
    pub midi: [f64; 4],
    pub duration: f64,
    pub byte_index: u64,
    /// Position of this chord in the song.
    pub index: u64,
    /// Loudness from 0 (rest) to 1.
    pub velocity: f32,
}

/// Either a melody, bass or chord note
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Note {
    Melody(MelodyNote),
    Bass(BassNote),
    Chord(ChordNote),
}

impl Default for Note {
    fn default() -> Self {
        Self::Melody(Default::default())
    }
}

/// Sixteenths in a bar.
const BAR: u8 = 16;
/// Bars in a theme.
const THEME_BARS: usize = 4;
/// Most notes a bar can hold.
const MAX_NOTES: usize = 8;

/// Rhythms of a bar in sixteenths, from sparse to busy.
pub(crate) const RHYTHMS: [&[&[u8]]; 3] = [
    &[&[8, 8], &[6, 2, 8], &[4, 4, 8], &[12, 4], &[8, 4, 4]],
    &[
        &[4, 4, 4, 4],
        &[6, 2, 4, 4],
        &[4, 2, 2, 4, 4],
        &[6, 6, 4],
        &[4, 4, 2, 2, 4],
        &[2, 2, 4, 8],
        &[6, 2, 6, 2],
    ],
    &[
        &[2, 2, 2, 2, 4, 4],
        &[4, 2, 2, 2, 2, 4],
        &[2, 2, 4, 2, 2, 4],
        &[3, 3, 2, 4, 4],
        &[3, 3, 2, 3, 3, 2],
        &[2, 2, 2, 2, 2, 2, 4],
    ],
];

/// Short phrases for sparse melodies, as `(sixteenths, played)`.
const PHRASES: &[&[(u8, bool)]] = &[
    &[(4, false), (2, true), (2, true), (8, true)],
    &[(2, false), (2, true), (4, true), (6, true), (2, false)],
    &[(4, true), (2, true), (6, true), (4, false)],
    &[(6, false), (2, true), (2, true), (6, true)],
    &[(2, true), (2, true), (2, true), (6, true), (4, false)],
    &[(8, true), (8, false)],
];

/// Rhythms of the chords in a bar, in sixteenths. They only use even positions, which swing
/// leaves in place.
pub(crate) const COMPING: &[&[u8]] = &[
    &[16],
    &[10, 6],
    &[6, 10],
    &[6, 8, 2],
    &[4, 6, 6],
    &[10, 4, 2],
];

/// Random draws derived from the bytes of one bar.
struct Draw(u64);

impl Draw {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = mix64(self.0);
        (self.0 >> 32) % n
    }

    /// Uniform in `[0, 1)`.
    fn unit(&mut self) -> f32 {
        self.below(1 << 16) as f32 / 65536.0
    }
}

/// One bar of melody, with pitches as positions in the scale (0 = tonic, `scale.len()` = the
/// tonic one octave up) so that it can be moved onto any chord.
#[derive(Default, Debug, Clone, Copy, PartialEq)]
struct Motif {
    len: usize,
    durations: [u8; MAX_NOTES],
    pitches: [i32; MAX_NOTES],
    rests: [bool; MAX_NOTES],
}

impl Motif {
    fn with_rhythm(rhythm: &[u8]) -> Self {
        let mut motif = Self {
            len: rhythm.len(),
            ..Default::default()
        };
        motif.durations[..rhythm.len()].copy_from_slice(rhythm);
        motif
    }

    /// Write a new bar as a walk of mostly small steps around `center`.
    fn compose(
        draw: &mut Draw,
        rhythms: &[&[&[u8]]; 3],
        density: f32,
        rising: bool,
        center: i32,
    ) -> Self {
        let density = density + (draw.unit() - 0.5) * 0.4;
        let rhythms = rhythms[if density < 0.38 {
            0
        } else if density < 0.65 {
            1
        } else {
            2
        }];
        let mut motif = Self::with_rhythm(rhythms[draw.below(rhythms.len() as u64) as usize]);

        let mut pitch = center + draw.below(4) as i32 - 1;
        let mut direction = if rising { 1 } else { -1 };
        for i in 0..motif.len {
            motif.pitches[i] = pitch;
            let step = match draw.below(16) {
                0..=8 => direction,
                9..=11 => {
                    direction = -direction;
                    direction
                }
                12 => 0,
                13 | 14 => direction * 2,
                _ => {
                    // A leap is balanced by moving back the other way.
                    let leap = direction * 3;
                    direction = -direction;
                    leap
                }
            };
            pitch += step;
            if (pitch - center).abs() > 4 {
                direction = (center - pitch).signum();
                pitch += direction * 2;
            }
        }
        // Leave some room to breathe, but never on the downbeat.
        if motif.len > 3 && draw.below(3) == 0 {
            motif.rests[1 + draw.below(motif.len as u64 - 1) as usize] = true;
        }
        motif
    }

    /// Write a bar of a sparse melody: a phrase, an optional answer, the phrase again, a rest.
    fn compose_phrase(draw: &mut Draw, slot: usize, rising: bool, center: i32) -> Self {
        // Always draw the pitches from the walk, and only replace the rhythm
        let walk = Self::compose(draw, &RHYTHMS, 1.0, rising, center);
        if slot == 3 || (slot == 1 && draw.below(2) == 0) {
            let mut silence = Self::with_rhythm(&[BAR]);
            silence.rests[0] = true;
            return silence;
        }
        let phrase = PHRASES[draw.below(PHRASES.len() as u64) as usize];
        let mut motif = Self {
            len: phrase.len(),
            pitches: walk.pitches,
            ..Default::default()
        };
        for (i, &(duration, played)) in phrase.iter().enumerate() {
            motif.durations[i] = duration;
            motif.rests[i] = !played;
        }
        motif
    }

    /// Another take on a phrase, keeping its rhythm.
    fn vary_phrase(mut self, draw: &mut Draw) -> Self {
        let i = draw.below(self.len as u64) as usize;
        if draw.below(2) == 0 {
            self.pitches[i] += if draw.below(2) == 0 { 1 } else { -1 };
        }
        self
    }

    /// Slightly different version of a bar already heard.
    fn vary(mut self, draw: &mut Draw) -> Self {
        if self.len > 2 && draw.below(2) == 0 {
            let i = 1 + draw.below(self.len as u64 - 2) as usize;
            self.pitches[i] += if draw.below(2) == 0 { 1 } else { -1 };
            self.rests[i] = false;
        }
        if self.len < MAX_NOTES && draw.below(3) == 0 {
            // Ornament: split a note and pass through the neighbouring scale tone.
            let i = draw.below(self.len as u64) as usize;
            if self.durations[i] >= 4 && !self.rests[i] {
                for j in (i + 1..=self.len).rev() {
                    self.durations[j] = self.durations[j - 1];
                    self.pitches[j] = self.pitches[j - 1];
                    self.rests[j] = self.rests[j - 1];
                }
                self.durations[i] -= 2;
                self.durations[i + 1] = 2;
                self.pitches[i + 1] += if draw.below(2) == 0 { 1 } else { -1 };
                self.len += 1;
            }
        }
        self
    }
}

/// Drives interleaved melody/bass notes generation from a growable byte stream
#[derive(Default, Debug, Clone)]
pub struct NoteGenerator {
    // Input byte stream
    stream: VecDeque<u8>,
    // Position in the input byte stream
    pub(crate) position: u64,
    // Hash of all the bytes read so far
    hash: u64,
    // Statistics on the bytes of the current bar
    previous_byte: u8,
    bar_bytes: u64,
    bar_sum: u64,
    bar_change: u64,
    // Next bar to write
    bar: u64,
    // Notes of the last written bar
    pending: VecDeque<Note>,
    // Index of the next melody note
    melody_index: u64,
    // Index of the next chord
    chord_index: u64,
    // Pitch of the last bass note, unless it was a rest
    bass_midi: Option<f64>,
    // Pitches of the last chord
    voicing: Option<[i32; 4]>,
    // Chord rhythm of each theme, for odd and even bars
    comping: [[Option<usize>; 2]; 4],
    // Current time of the melody
    pub(crate) melody_time: f64,
    // Current time of the bass
    pub(crate) bass_time: f64,
    themes: [[Option<Motif>; THEME_BARS]; 4],
}

impl Consume for NoteGenerator {
    type Item = u8;

    // Add a single byte to the buffer
    fn push(&mut self, byte: u8) {
        self.stream.push_back(byte);
    }

    // Add bytes to the buffer
    fn extend(&mut self, bytes: &[u8]) {
        self.stream.extend(bytes);
    }

    // Capacity of the byte buffer
    fn capacity(&self) -> usize {
        self.stream.capacity()
    }

    // Length of the byte buffer
    fn len(&self) -> usize {
        self.stream.len()
    }

    // If the byte buffer is empty
    fn is_empty(&self) -> bool {
        self.stream.is_empty()
    }
}

impl NoteGenerator {
    // Generate the next note from the byte buffer, returning None if more
    // bytes are needed or the song is over
    pub fn note(&mut self, metadata: &SongMetadata, plugin: &Box<dyn Plugin>) -> Option<Note> {
        loop {
            if let Some(note) = self.pending.pop_front() {
                match &note {
                    Note::Melody(n) => self.melody_time += n.duration,
                    Note::Bass(n) => self.bass_time += n.duration,
                    Note::Chord(_) => {}
                }
                return Some(note);
            }

            let total_bars = metadata.total_bars();
            if self.bar >= total_bars {
                // The song is over
                self.position += self.stream.len() as u64;
                self.stream.clear();
                return None;
            }

            // Spread the whole file evenly over the bars
            let bar_end = ((self.bar + 1) as u128 * metadata.data_byte_len as u128
                / total_bars as u128) as u64;
            while self.position < bar_end {
                let byte = self.stream.pop_front()?;
                self.read_byte(byte);
            }

            self.write_bar(metadata, plugin);
            self.bar += 1;
        }
    }

    // Generate all notes from the byte buffer
    pub fn notes(&mut self, metadata: &SongMetadata, plugin: &Box<dyn Plugin>) -> Vec<Note> {
        core::iter::from_fn(|| self.note(metadata, plugin)).collect()
    }

    // Read n notes from the byte buffer
    pub fn notes_buf(
        &mut self,
        metadata: &SongMetadata,
        plugin: &Box<dyn Plugin>,
        notes: &mut [Note],
    ) -> usize {
        for i in 0..notes.len() {
            match self.note(metadata, plugin) {
                None => return i,
                Some(n) => notes[i] = n,
            }
        }
        notes.len()
    }

    fn read_byte(&mut self, byte: u8) {
        // Each step is a bijection of the hash, so two files differing by a single byte can
        // never end up with the same hash.
        self.hash = (self.hash ^ u64::from(byte))
            .wrapping_mul(0x0000_0100_0000_01B3)
            .rotate_left(23);
        self.bar_change += u64::from(byte.abs_diff(self.previous_byte));
        self.bar_sum += u64::from(byte);
        self.bar_bytes += 1;
        self.previous_byte = byte;
        self.position += 1;
    }

    /// Write the notes of the current bar.
    fn write_bar(&mut self, metadata: &SongMetadata, plugin: &Box<dyn Plugin>) {
        let bar = self.bar;
        let (kind, section_bar, section_bars) = match metadata.section_at(bar * CHORD_BEATS as u64)
        {
            Some((s, beat)) => (s.kind, beat / 4, s.beats / 4),
            None => (SectionKind::Verse, bar, metadata.total_bars()),
        };
        let last_of_section = section_bar + 1 == section_bars;
        let last_of_song = bar + 1 == metadata.total_bars();

        // Random data changes by 85 per byte on average, text much less, padding not at all:
        // busy data makes a busy melody.
        let bytes = self.bar_bytes.max(1) as f32;
        let activity = (self.bar_change as f32 / bytes / 85.0).min(1.0);
        let rising = self.bar_sum as f32 / bytes >= 127.5;
        (self.bar_bytes, self.bar_sum, self.bar_change) = (0, 0, 0);

        let mut draw = Draw(self.hash);
        let scale = plugin.scale();
        let chord = metadata.chord_degree_at_bar(bar);

        // The intro announces the chorus theme and the outro recalls it. Choruses sit higher.
        let (theme, center, lift) = match kind {
            SectionKind::Intro | SectionKind::Outro => (0, 4, -0.1),
            SectionKind::Chorus => (0, 4, 0.05),
            SectionKind::Verse => (1, 2, 0.0),
            SectionKind::PreChorus => (2, 3, 0.0),
            SectionKind::Bridge => (3, 1, -0.1),
        };
        let slot = section_bar as usize % THEME_BARS;
        let sparse = plugin.sparse_melody();
        let looped = plugin.looped();
        let (theme, center) = if looped { (0, 3) } else { (theme, center) };
        let motif = match self.themes[theme][slot] {
            Some(motif) if looped && draw.below(4) > 0 => motif,
            Some(motif) if sparse || looped => motif.vary_phrase(&mut draw),
            Some(motif) => motif.vary(&mut draw),
            None => {
                let motif = match self.themes[theme][0] {
                    // The third bar answers the first one
                    Some(first) if slot == 2 && looped => first,
                    Some(first) if slot == 2 && sparse => first.vary_phrase(&mut draw),
                    Some(first) if slot == 2 => first.vary(&mut draw),
                    _ if sparse => Motif::compose_phrase(&mut draw, slot, rising, center),
                    _ => {
                        let density = plugin.melody_density() + lift + (activity - 0.5) * 0.4;
                        Motif::compose(&mut draw, &plugin.rhythms(), density, rising, center)
                    }
                };
                self.themes[theme][slot] = Some(motif);
                motif
            }
        };
        let motif = if last_of_song {
            // Hold the tonic
            Motif::with_rhythm(&[BAR])
        } else {
            motif
        };

        let resolve = last_of_song || (last_of_section && !sparse && !looped);
        self.write_melody(metadata, scale, chord, &motif, resolve, &mut draw);

        if let Some(shapes) = plugin.chords() {
            let comping = plugin.comping();
            let rhythm = if last_of_song {
                &[BAR][..]
            } else {
                let known = &mut self.comping[theme][slot % 2];
                let rhythm = match *known {
                    // Mostly keep the groove, with a different bar once in a while
                    Some(rhythm) if draw.below(5) > 0 => rhythm,
                    _ => {
                        let rhythm = draw.below(comping.len() as u64) as usize;
                        known.get_or_insert(rhythm);
                        rhythm
                    }
                };
                comping[rhythm]
            };
            let root = i32::from(metadata.root_semitone) + i32::from(scale[chord]);
            let shape = &shapes[chord % shapes.len()];
            self.write_chords(metadata, root, &shape.intervals, rhythm, &mut draw);
        }

        let patterns = plugin.bass_patterns();
        let song_pattern = metadata.seed.get(6).copied().unwrap_or(0) as usize;
        let pattern = if last_of_song || patterns.is_empty() {
            &[(BAR, BassTone::Root)][..]
        } else {
            patterns[(song_pattern + (kind == SectionKind::Chorus) as usize) % patterns.len()]
        };
        let next_chord = metadata.chord_degree_at_bar(bar + 1);
        if plugin.bass_follows_kick() && !last_of_song {
            let pattern = kick_bass(metadata, &mut draw);
            self.write_bass(
                metadata, scale, chord, next_chord, &pattern, true, &mut draw,
            );
        } else {
            let low = plugin.low_bass();
            self.write_bass(metadata, scale, chord, next_chord, pattern, low, &mut draw);
        }
    }

    fn write_melody(
        &mut self,
        metadata: &SongMetadata,
        scale: &[u8],
        chord: usize,
        motif: &Motif,
        resolve: bool,
        draw: &mut Draw,
    ) {
        // Keep the register similar in all keys
        let root = i32::from(metadata.root_semitone);
        let tonic = MELODY_BASE as i32 + if root > 6 { root - 12 } else { root };
        let mut start = 0;
        for i in 0..motif.len {
            let duration = motif.durations[i];
            let last = i + 1 == motif.len;
            // Notes on beats 1 and 3 and long notes belong to the chord, others may pass
            let pitch = if resolve && last {
                nearest(motif.pitches[i], |p| {
                    p.rem_euclid(scale.len() as i32) == chord as i32
                })
            } else if start % 8 == 0 || duration >= 6 {
                nearest(motif.pitches[i], |p| {
                    is_chord_tone(scale, chord, p.rem_euclid(scale.len() as i32) as usize)
                })
            } else {
                motif.pitches[i]
            };
            let degree = pitch.rem_euclid(scale.len() as i32) as usize;
            let octave = pitch.div_euclid(scale.len() as i32);
            let midi = tonic + i32::from(scale[degree]) + 12 * octave;

            let accent = match start {
                0 => 1.0,
                8 => 0.95,
                s if s % 4 == 0 => 0.9,
                _ => 0.82,
            };
            let velocity = accent * (0.9 + 0.1 * draw.unit());
            self.pending.push_back(Note::Melody(MelodyNote {
                midi: f64::from(midi).clamp(21.0, 108.0),
                harmony_midi: f64::from(harmony_below(scale, chord, tonic, midi))
                    .clamp(21.0, 108.0),
                duration: f64::from(duration) * metadata.timing.sixteenth,
                degree,
                octave,
                byte_index: self.position,
                index: self.melody_index,
                variant: metadata.seed.get(7).copied().unwrap_or(0),
                velocity: if motif.rests[i] && !(resolve && last) {
                    0.0
                } else {
                    velocity
                },
            }));
            self.melody_index += 1;
            start += duration;
        }
    }

    fn write_chords(
        &mut self,
        metadata: &SongMetadata,
        root: i32,
        intervals: &[u8; 4],
        rhythm: &[u8],
        draw: &mut Draw,
    ) {
        let voicing = voice_chord(root, intervals, self.voicing);
        self.voicing = Some(voicing);
        for (i, &duration) in rhythm.iter().enumerate() {
            let accent = if i == 0 { 0.9 } else { 0.7 };
            self.pending.push_back(Note::Chord(ChordNote {
                midi: voicing.map(f64::from),
                duration: f64::from(duration) * metadata.timing.sixteenth,
                byte_index: self.position,
                index: self.chord_index,
                velocity: accent + 0.1 * draw.unit(),
            }));
            self.chord_index += 1;
        }
    }

    fn write_bass(
        &mut self,
        metadata: &SongMetadata,
        scale: &[u8],
        chord: usize,
        next_chord: usize,
        pattern: &[(u8, BassTone)],
        low: bool,
        draw: &mut Draw,
    ) {
        let tonic = BASS_BASE + f64::from(metadata.root_semitone);
        let root = tonic + f64::from(scale[chord]);
        // Step into the next root from the side we are on
        let approach = if next_chord > chord {
            next_chord - 1
        } else {
            next_chord + 1
        };
        let approach = f64::from(scale[approach % scale.len()])
            + 12.0 * (approach / scale.len()) as f64
            + tonic;
        // Sub-bass styles keep all the roots between F#1 and F2, and lead to the next one there
        let fold = |root: f64| {
            if low {
                ((root - 41.0) / 12.0).ceil().max(0.0) * 12.0
            } else {
                0.0
            }
        };
        let approach = approach - fold(tonic + f64::from(scale[next_chord]));
        let root = root - fold(root);
        for &(duration, tone) in pattern {
            let midi = match tone {
                BassTone::Root | BassTone::Rest => root,
                BassTone::Fifth => root + 7.0,
                BassTone::Octave => root + 12.0,
                BassTone::Approach => approach,
            };
            let midi = midi.clamp(21.0, 108.0);
            let previous_midi = self.bass_midi.unwrap_or(midi);
            self.bass_midi = (tone != BassTone::Rest).then_some(midi);
            self.pending.push_back(Note::Bass(BassNote {
                midi,
                previous_midi,
                duration: f64::from(duration) * metadata.timing.sixteenth,
                byte_index: self.position,
                velocity: if tone == BassTone::Rest {
                    0.0
                } else {
                    0.88 + 0.12 * draw.unit()
                },
            }));
        }
    }
}

/// Bass hitting with every kick and held until the next one.
fn kick_bass(metadata: &SongMetadata, draw: &mut Draw) -> Vec<(u8, BassTone)> {
    let steps = &metadata.drum_pattern.steps;
    let kicks: Vec<u8> = (0..BAR).filter(|&i| steps[i as usize].kick).collect();
    let mut pattern = Vec::new();
    match kicks.first() {
        None => pattern.push((BAR, BassTone::Root)),
        Some(0) => {}
        Some(&first) => pattern.push((first, BassTone::Rest)),
    }
    for (i, &kick) in kicks.iter().enumerate() {
        let end = kicks.get(i + 1).copied().unwrap_or(BAR);
        // The bar opens on the root, its last note may move
        let tone = match draw.below(6) {
            _ if i == 0 || i + 1 < kicks.len() => BassTone::Root,
            0 | 1 => BassTone::Approach,
            2 => BassTone::Octave,
            3 => BassTone::Fifth,
            _ => BassTone::Root,
        };
        pattern.push((end - kick, tone));
    }
    pattern
}

/// Whether a scale degree is the root, third or fifth of the chord built on another degree.
pub(crate) fn is_chord_tone(scale: &[u8], chord: usize, degree: usize) -> bool {
    let interval = (12 + i32::from(scale[degree]) - i32::from(scale[chord])) % 12;
    matches!(interval, 0 | 3 | 4 | 7)
}

/// Arrange the notes of a chord around middle C, moving as little as possible from the
/// previous chord, like a pianist does.
fn voice_chord(root: i32, intervals: &[u8; 4], previous: Option<[i32; 4]>) -> [i32; 4] {
    const LOWEST: i32 = 50;
    const CENTER: i32 = 60;
    let candidates = (0..4).map(|lowest| {
        // Each inversion, in close position
        let bottom = LOWEST + (root + i32::from(intervals[lowest]) - LOWEST).rem_euclid(12);
        let mut notes = intervals.map(|i| bottom + (root + i32::from(i) - bottom).rem_euclid(12));
        notes.sort_unstable();
        notes
    });
    let cost = |notes: &[i32; 4]| {
        let moved: i32 =
            previous.map_or(0, |p| p.iter().zip(notes).map(|(a, b)| (a - b).abs()).sum());
        let off_center = (notes.iter().sum::<i32>() - 4 * CENTER).abs();
        // The register matters, but less than smooth movements
        3 * moved + off_center
    };
    candidates.min_by_key(cost).unwrap_or_default()
}

/// Closest position accepted by `accept`, which must accept at least one position per octave.
fn nearest(pitch: i32, accept: impl Fn(i32) -> bool) -> i32 {
    (0..=12)
        .flat_map(|d| [pitch - d, pitch + d])
        .find(|&p| accept(p))
        .unwrap_or(pitch)
}

/// Highest chord tone making a consonant interval below a melody note.
pub(crate) fn harmony_below(scale: &[u8], chord: usize, tonic: i32, midi: i32) -> i32 {
    [3, 4, 5, 7, 8, 9, 12, 15, 16]
        .into_iter()
        .map(|interval| midi - interval)
        .find(|&m| {
            let semitone = (m - tonic).rem_euclid(12);
            (0..scale.len())
                .any(|d| i32::from(scale[d]) == semitone && is_chord_tone(scale, chord, d))
        })
        .unwrap_or(midi - 12)
}
