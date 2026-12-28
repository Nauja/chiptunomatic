//! End-to-end checks: one file always gives one song, and that song is well formed.

use chiptunomatic::{
    consumer::Consume,
    plugin::{Plugin, SectionKind},
    synth::{karplus_strong, midi_to_hz, square},
    Chiptunomatic, MelodyNote, Note, NoteGenerator, Sample, SongMetadata,
};
use std::f64::consts::TAU;

const RATE: f64 = 44100.0;

fn chip(mode: &str) -> Chiptunomatic {
    let mut chip = Chiptunomatic::default().with_default_plugins();
    chip.set_mode(&mode.to_string()).unwrap();
    chip
}

fn modes() -> Vec<&'static str> {
    Chiptunomatic::default().with_default_plugins().modes()
}

fn random_bytes(len: usize, mut state: u64) -> Vec<u8> {
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect()
}

/// Run a check on every value at once, as rendering songs takes a while.
fn in_parallel<T: Send>(values: impl IntoIterator<Item = T>, check: impl Fn(T) + Sync) {
    std::thread::scope(|scope| {
        for value in values {
            let check = &check;
            scope.spawn(move || check(value));
        }
    });
}

fn play(chip: &mut Chiptunomatic, data: &[u8], chunk: usize) -> Vec<Sample> {
    chip.load_song_metadata_from_string("song.bin", data.len() as u64)
        .unwrap();
    let mut samples = Vec::new();
    for bytes in data.chunks(chunk) {
        chip.extend(bytes);
        samples.extend(chip.samples());
    }
    samples
}

fn pcm(samples: &[Sample]) -> Vec<[i16; 2]> {
    samples.iter().map(Sample::to_pcm16).collect()
}

/// Melody of a song as `(start in beats, note)`.
fn melody(mode: &str, data: &[u8]) -> (SongMetadata, Box<dyn Plugin>, Vec<(f64, MelodyNote)>) {
    let mut chip = chip(mode);
    let metadata = chip
        .load_song_metadata_from_string("song.bin", data.len() as u64)
        .unwrap();
    let mut generator = NoteGenerator::default();
    generator.extend(data);
    let mut time = 0.0;
    let mut notes = Vec::new();
    for note in generator.notes(&metadata, chip.plugin()) {
        if let Note::Melody(n) = note {
            notes.push((time, n));
            time += n.duration / metadata.timing.beat_duration;
        }
    }
    assert!((time - metadata.total_beats as f64).abs() < 1e-6);
    (metadata, chip.plugin().clone(), notes)
}

#[test]
fn same_file_same_song() {
    let data = random_bytes(700, 1);
    in_parallel(modes(), |mode| {
        let mut first = chip(mode);
        let expected = pcm(&play(&mut first, &data, 1024));
        assert!(
            expected == pcm(&play(&mut chip(mode), &data, 7)),
            "{mode}: chunks"
        );
        assert!(
            expected == pcm(&play(&mut first, &data, 1024)),
            "{mode}: replay"
        );
    });
}

#[test]
fn every_byte_matters() {
    for (mode, len) in [
        ("chiptune", 100),
        ("chiptune", 60_000),
        ("lofi", 5000),
        ("rap", 5000),
        ("trap", 5000),
        ("samba", 5000),
        ("koto", 5000),
    ] {
        let data = random_bytes(len, 2);
        let expected = pcm(&play(&mut chip(mode), &data, 4096));
        in_parallel([0, 1, len / 3, len / 2 + 1, len - 2, len - 1], |i| {
            let mut other = data.clone();
            other[i] ^= 1;
            let song = pcm(&play(&mut chip(mode), &other, 4096));
            assert!(song != expected, "{mode}: byte {i} of {len} is ignored");
        });
    }
}

#[test]
fn melody_from_the_file_is_what_plays() {
    // The arpeggiator, off by default, must not rewrite the melody
    let data = random_bytes(5000, 9);
    let (_, _, notes) = melody("chiptune", &data);
    let mut chip = chip("chiptune");
    let metadata = chip
        .load_song_metadata_from_string("song.bin", 5000)
        .unwrap();
    let plugin = chip.plugin().clone();
    for (_, note) in notes {
        let expanded = chip
            .arpeggiator_mut()
            .expand_note(&metadata, &plugin, &Note::Melody(note));
        assert_eq!(expanded, [Note::Melody(note)]);
    }
}

#[test]
fn duration_is_exact() {
    let lengths = [1, 2, 11, 12, 50, 99, 150, 300, 500, 719, 900, 1400, 20_011];
    in_parallel(lengths, |len| {
        let mut chip = chip("chiptune");
        let samples = play(&mut chip, &random_bytes(len, 3), 4096);
        let error = samples.len() as f64 - chip.metadata().total_duration * RATE;
        assert!(error.abs() <= 12.0, "{len} bytes: off by {error} samples");
        assert_eq!(chip.position(), len as u64);
        assert!(
            samples.iter().any(|s| s.value.abs() > 0.1),
            "{len} bytes: silent"
        );
    });
}

#[test]
fn output_is_clean() {
    in_parallel(modes(), |mode| {
        let samples = play(&mut chip(mode), &random_bytes(5000, 4), 4096);
        assert!(samples
            .iter()
            .all(|s| s.left.abs() < 1.0 && s.right.abs() < 1.0));
        let mean = samples.iter().map(|s| s.value as f64).sum::<f64>() / samples.len() as f64;
        assert!(mean.abs() < 0.002, "{mode}: offset {mean}");
        assert!(samples.iter().any(|s| s.left != s.right), "{mode}: mono");
        let last = samples.last().unwrap().value.abs();
        assert!(last < 0.01, "{mode}: cut at the end ({last})");
    });
}

#[test]
fn sections_are_whole_phrases() {
    let chip = chip("chiptune");
    for i in 0..300 {
        for len in [300, 100_000] {
            let metadata = chip
                .song_metadata_from_string(format!("file{i}"), len)
                .unwrap();
            let beats: u64 = metadata.sections.iter().map(|s| s.beats).sum();
            assert_eq!(beats, metadata.total_beats);
            assert_eq!(metadata.sections.last().unwrap().kind, SectionKind::Outro);
            let mut bar = 0;
            for section in &metadata.sections {
                assert_eq!(section.beats % 4, 0);
                if section.kind != SectionKind::Bridge {
                    let first = metadata.chord_progression[0];
                    assert_eq!(metadata.chord_degree_at_bar(bar), first);
                }
                bar += section.beats / 4;
            }
        }
    }
}

#[test]
fn melody_follows_the_chords() {
    for mode in modes() {
        let (metadata, plugin, notes) = melody(mode, &random_bytes(5000, 5));
        let scale = plugin.scale();
        for (beat, note) in notes {
            let chord = metadata.chord_degree_at_bar(((beat + 1e-6) / 4.0) as u64);
            let root = f64::from(metadata.root_semitone) + f64::from(scale[chord]);
            if (beat + 1e-6) % 2.0 < 0.01 {
                let above_root = (note.midi - root).rem_euclid(12.0) as i32;
                assert!([0, 3, 4, 7].contains(&above_root), "{mode} beat {beat}");
            }
            let interval = (note.midi - note.harmony_midi) as i32;
            assert!(interval >= 3);
            assert!(
                ![1, 2, 6, 10, 11].contains(&(interval % 12)),
                "{mode} beat {beat}"
            );
        }
    }
}

#[test]
fn choruses_share_a_theme() {
    let (metadata, _, notes) = melody("chiptune", &random_bytes(100_000, 6));
    let mut start = 0;
    let mut choruses: Vec<Vec<(i64, i64)>> = Vec::new();
    for section in &metadata.sections {
        if section.kind == SectionKind::Chorus {
            // First phrase, on a sixteenth grid
            choruses.push(
                notes
                    .iter()
                    .map(|(beat, n)| (((beat - start as f64) * 4.0).round() as i64, n.midi as i64))
                    .filter(|(t, _)| (0..64).contains(t))
                    .collect(),
            );
        }
        start += section.beats;
    }
    assert!(choruses.len() >= 3);
    for other in &choruses[1..] {
        let shared = other.iter().filter(|n| choruses[0].contains(n)).count();
        assert!(
            shared * 10 >= other.len() * 6,
            "{shared} of {}",
            other.len()
        );
    }
}

#[test]
fn drums_stay_on_the_grid() {
    // At this tempo a sixteenth is far from a whole number of samples
    let mut chip = chip("chiptune");
    let name = (0..)
        .map(|i| format!("song{i}"))
        .find(|n| chip.song_metadata_from_string(n, 100_000).unwrap().bpm == 167)
        .unwrap();
    let metadata = chip.load_song_metadata_from_string(name, 100_000).unwrap();
    chip.extend(&random_bytes(100_000, 7));
    let noise: Vec<f32> = chip.map(|s| s.stems.noise).collect();

    let step = metadata.timing.sixteenth * RATE;
    let (mut beats, mut silence, mut checked) = (0, 0.0, 0);
    for section in &metadata.sections {
        let start = (beats as f64 * 4.0 * step + silence * RATE) as usize;
        if section.stems.noise {
            // Every pattern starts with a kick
            let first = noise[start..].iter().position(|s| s.abs() > 1e-3).unwrap();
            assert!(first < 60, "{:?} starts {first} samples late", section.kind);
            checked += 1;
        }
        beats += section.beats;
        silence += section.silence_after;
    }
    assert!(checked >= 6);
}

#[test]
fn sound_effects_do_not_depend_on_the_file_size() {
    // The first size used to trigger an effect on every note
    for len in [34_162, 40_000] {
        let samples = play(&mut chip("chiptune"), &random_bytes(len, 8), 4096);
        let active = samples.iter().filter(|s| s.stems.sfx.value != 0.0).count();
        assert!(active > 0 && active * 10 < samples.len());
    }
}

/// Amplitude of one frequency.
fn level(samples: &[f32], freq: f64) -> f64 {
    let n = samples.len() as f64;
    let (mut re, mut im) = (0.0, 0.0);
    for (i, &s) in samples.iter().enumerate() {
        let window = 1.0 - (TAU * i as f64 / n).cos();
        let phase = TAU * freq * i as f64 / RATE;
        re += window * s as f64 * phase.cos();
        im += window * s as f64 * phase.sin();
    }
    re.hypot(im) * 2.0 / n
}

#[test]
fn pulses_have_the_right_shape() {
    for duty in [0.5, 0.25, 0.125] {
        let wave = square(RATE, 100.0, 1.0, 1.0, duty);
        let high = wave.iter().filter(|s| **s > 0.0).count() as f64 / wave.len() as f64;
        assert!((high - duty).abs() < 0.01, "duty {high} instead of {duty}");
        assert!(wave.iter().sum::<f32>().abs() / (wave.len() as f32) < 1e-3);
    }
}

#[test]
fn pulses_do_not_alias() {
    for midi in [72.0, 84.0, 95.0] {
        let freq = midi_to_hz(midi);
        let wave = square(RATE, freq, 0.5, 1.0, 0.5);
        // Harmonics folded back below 5 kHz, where they are the most audible
        let worst = (1..400)
            .step_by(2)
            .map(|k| k as f64 * freq)
            .filter(|f| *f > RATE / 2.0)
            .map(|f| (f - RATE * (f / RATE).round()).abs())
            .filter(|f| *f < 5000.0 && ((f / freq).round() * freq - f).abs() > 20.0)
            .map(|f| level(&wave, f))
            .fold(0.0, f64::max);
        let db = 20.0 * (worst / level(&wave, freq)).log10();
        assert!(db < -45.0, "note {midi}: alias at {db:.1} dB");
    }
}

#[test]
fn strings_are_in_tune() {
    for midi in [40.0, 60.0, 72.0, 84.0, 96.0] {
        let freq = midi_to_hz(midi);
        let wave = karplus_strong(RATE, freq, 0.5, 1.0);
        assert!(wave.iter().all(|s| s.abs() <= 2.0));
        let cents: i32 = (-60..=60)
            .max_by_key(|c| (level(&wave, freq * 2f64.powf(*c as f64 / 1200.0)) * 1e9) as u64)
            .unwrap();
        assert!(cents.abs() <= 5, "note {midi} off by {cents} cents");
    }
}

#[test]
fn lofi_chords_are_voiced_smoothly() {
    let mut chip = chip("lofi");
    for i in 0..40 {
        let name = format!("song{i}");
        let metadata = chip.load_song_metadata_from_string(name, 5000).unwrap();
        let shapes = chip.plugin().chords().unwrap();
        let mut generator = NoteGenerator::default();
        generator.extend(&random_bytes(5000, i + 1));

        let mut time = 0.0;
        let mut previous: Option<[f64; 4]> = None;
        for note in generator.notes(&metadata, chip.plugin()) {
            let Note::Chord(chord) = note else { continue };
            let bar = (time / metadata.timing.beat_duration + 1e-6) as u64 / 4;
            time += chord.duration;

            let degree = metadata.chord_degree_at_bar(bar);
            let root = metadata.root_semitone + chip.plugin().scale()[degree];
            let mut expected = shapes[degree].intervals.map(|n| (root + n) % 12);
            let mut played = chord.midi.map(|m| m as u8 % 12);
            expected.sort();
            played.sort();
            assert_eq!(played, expected);

            // Neither muddy nor shrill, and no finger jumps
            assert!(chord.midi[0] >= 50.0 && chord.midi[3] <= 73.0, "{chord:?}");
            if let Some(previous) = previous {
                for (a, b) in previous.iter().zip(chord.midi) {
                    assert!((a - b).abs() <= 5.0, "{previous:?} to {:?}", chord.midi);
                }
            }
            previous = Some(chord.midi);
        }
        assert!((time - metadata.total_beats as f64 * metadata.timing.beat_duration).abs() < 1e-6);
    }
}

/// Work on one mode must not change the others. When a change is intended, update the levels
/// with the ones printed.
#[test]
fn modes_sound_as_intended() {
    let expected = [
        ("chiptune", [0.1840, 0.2034, 0.1971, 0.2056, 0.1824, 0.1794]),
        ("rock", [0.1867, 0.2061, 0.1988, 0.2056, 0.1819, 0.1892]),
        ("metal", [0.1969, 0.2143, 0.2127, 0.2163, 0.1977, 0.1938]),
        ("lofi", [0.1318, 0.1630, 0.1638, 0.1620, 0.1654, 0.1359]),
        ("rap", [0.1330, 0.1680, 0.1673, 0.1651, 0.1691, 0.1451]),
        ("trap", [0.1857, 0.2332, 0.2298, 0.2330, 0.2045, 0.1811]),
        ("toy", [0.1957, 0.2101, 0.2021, 0.2125, 0.1816, 0.1827]),
        ("samba", [0.1717, 0.2058, 0.1911, 0.1937, 0.2006, 0.1707]),
        ("koto", [0.1389, 0.1816, 0.1820, 0.1748, 0.1941, 0.1624]),
    ];
    let data = random_bytes(5000, 88172645463325252);
    in_parallel(expected, |(mode, expected)| {
        let samples = play(&mut chip(mode), &data, 4096);
        let levels: Vec<f64> = samples
            .chunks(samples.len() / 6 + 1)
            .map(|c| {
                (c.iter().map(|s| (s.value as f64).powi(2)).sum::<f64>() / c.len() as f64).sqrt()
            })
            .collect();
        let same = levels
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 0.0002);
        assert!(same, "{mode}: {levels:.4?}");
    });
}

#[test]
fn lofi_lead_leaves_room() {
    for seed in 1..20 {
        let (metadata, _, notes) = melody("lofi", &random_bytes(5000, seed));
        let played: f64 = notes
            .iter()
            .filter(|(_, n)| n.velocity > 0.0)
            .map(|(_, n)| n.duration / metadata.timing.beat_duration)
            .sum();
        let share = played / metadata.total_beats as f64;
        assert!(
            (0.15..0.6).contains(&share),
            "lead plays {share:.2} of the time"
        );
    }
}

#[test]
fn lofi_opens_and_fades() {
    let mut chip = chip("lofi");
    let samples = play(&mut chip, &random_bytes(5000, 11), 4096);
    let level = |from: f64, to: f64| {
        let at = |x: f64| (x * samples.len() as f64) as usize;
        let part = &samples[at(from)..at(to)];
        (part.iter().map(|s| (s.value as f64).powi(2)).sum::<f64>() / part.len() as f64).sqrt()
    };
    assert_eq!(
        chip.metadata().sections.last().unwrap().kind,
        SectionKind::Outro
    );
    assert!(level(0.99, 1.0) < 0.2 * level(0.4, 0.6));
    // No hole anywhere before the fade
    for i in 0..90 {
        let x = f64::from(i) / 100.0;
        assert!(level(x, x + 0.01) > 0.02, "silence at {i} %");
    }
}

#[test]
fn bass_plays_with_the_kick() {
    for mode in ["rap", "trap"] {
        let mut chip = chip(mode);
        for i in 0..30 {
            let name = format!("song{i}");
            let metadata = chip.load_song_metadata_from_string(name, 5000).unwrap();
            let mut generator = NoteGenerator::default();
            generator.extend(&random_bytes(5000, i + 1));
            let last_bar = (metadata.total_bars() - 1) * 16;
            let (mut step, mut lowest, mut highest) = (0, f64::MAX, f64::MIN);
            for note in generator.notes(&metadata, chip.plugin()) {
                let Note::Bass(bass) = note else { continue };
                if step < last_bar {
                    assert!(metadata.drum_pattern.step(step).kick, "{mode} step {step}");
                }
                step += (bass.duration / metadata.timing.sixteenth).round() as u64;
                lowest = bass.midi.min(lowest);
                highest = bass.midi.max(highest);
            }
            assert_eq!(step, metadata.total_bars() * 16);
            assert!(
                lowest >= 27.0 && highest <= 53.0,
                "{mode}: {lowest} to {highest}"
            );
        }
    }
}

#[test]
fn trap_is_half_time() {
    let chip = chip("trap");
    for i in 0..50 {
        let metadata = chip
            .song_metadata_from_string(format!("song{i}"), 5000)
            .unwrap();
        let claps: Vec<usize> = metadata
            .drum_pattern
            .steps
            .iter()
            .filter(|s| s.snare)
            .map(|s| s.offset)
            .collect();
        assert_eq!(claps, [8]);
    }
}

#[test]
fn rhythms_fill_the_bar() {
    for mode in modes() {
        let chip = chip(&mode);
        let plugin = chip.plugin();
        for rhythm in plugin.rhythms().into_iter().flatten() {
            assert!(rhythm.len() <= 8, "{mode} {rhythm:?}");
            assert_eq!(rhythm.iter().sum::<u8>(), 16, "{mode} {rhythm:?}");
        }
        for rhythm in plugin.comping() {
            assert_eq!(rhythm.iter().sum::<u8>(), 16, "{mode} {rhythm:?}");
        }
        for pattern in plugin.bass_patterns() {
            let length: u8 = pattern.iter().map(|(duration, _)| duration).sum();
            assert_eq!(length, 16, "{mode} {pattern:?}");
        }
    }
}

#[test]
fn samba_is_syncopated() {
    let (_, _, notes) = melody("samba", &random_bytes(5000, 3));
    // Starts between two eighths
    let pushed = notes
        .iter()
        .filter(|(start, note)| note.velocity > 0.0 && ((start * 4.0).round() as u64) % 2 == 1)
        .count();
    assert!(pushed * 5 > notes.len(), "{pushed} of {}", notes.len());
}

#[test]
fn koto_strings_ring_over_the_next_notes() {
    let data = random_bytes(5000, 7);
    // Loudness of the lead during the first instants of the silent notes
    let ringing = |mode: &str| {
        let mut chip = chip(mode);
        let samples = play(&mut chip, &data, 4096);
        let metadata = chip
            .song_metadata_from_string("song.bin", data.len() as u64)
            .unwrap();
        let mut generator = NoteGenerator::default();
        generator.extend(&data);
        let (mut time, mut previous, mut found) = (0.0, 0.0, Vec::new());
        for note in generator.notes(&metadata, chip.plugin()) {
            let Note::Melody(note) = note else { continue };
            if note.velocity == 0.0 && previous > 0.0 {
                let start = (time * 44_100.0) as usize + 10;
                let loudest = samples[start..start + 1000]
                    .iter()
                    .fold(0f32, |max, s| s.stems.voice.value.abs().max(max));
                found.push(loudest);
            }
            previous = note.velocity;
            time += note.duration;
        }
        assert!(!found.is_empty());
        found.into_iter().fold(0f32, f32::max)
    };
    assert!(ringing("koto") > 0.01);
    assert_eq!(ringing("rap"), 0.0);
}
