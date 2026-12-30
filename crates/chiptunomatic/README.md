# chiptunomatic

The core synthesis library. Turns any byte sequence into a deterministic chiptune: the same file name and content always produce the same music. The name and length set the key, tempo, chords, drums and structure; every byte of the content shapes the melody.

The library is `no_std` + `alloc` with an optional `std` layer, so it works on native targets and in WebAssembly (`wasm32-unknown-unknown`).

## Adding the dependency

```toml
[dependencies]
chiptunomatic = "0.4"
```

For WebAssembly in a JS host, enable the `js` feature so `getrandom` uses its JS backend:

```toml
[dependencies]
chiptunomatic = { version = "0.4", default-features = false, features = ["js", "std"] }
```

## Quick start

```rust
use chiptunomatic::{consumer::Consume, Chiptunomatic};

// Build an instance with all built-in modes.
let mut chip = Chiptunomatic::default().with_default_plugins();

// Load metadata from a file (derives seed from filename + byte length).
let meta = chip.load_song_metadata_from_path("my_file.bin")?;
println!("BPM: {}  duration: {}", meta.bpm, meta.total_duration_str);

// Feed the content, then collect every mixed sample into a Vec<Sample>.
chip.extend(&std::fs::read("my_file.bin")?);
let samples: Vec<_> = chip.samples();
for s in &samples {
    // s.left and s.right are the stereo mix in ]-1, 1[, s.value their mono average.
    // s.stems gives per-stem (voice, square, triangle, noise, sfx) floats.
}
```

## Metadata

`SongMetadata` is derived deterministically from a seed (typically the file name) and a byte length. It carries all musical decisions for the track.

```rust
// Non-mutating: compute without changing the instance state.
let meta = chip.song_metadata_from_path("file.bin")?;

// Mutating: compute and install (required before synthesis).
let meta = chip.load_song_metadata_from_path("file.bin")?;

// From a string name + known byte count — works on wasm32 too.
let meta = chip.load_song_metadata_from_string("my_song", 102_400)?;

// From raw seed bytes.
let meta = chip.load_song_metadata_from_seed(b"custom_seed", 102_400)?;
```

Key fields on `SongMetadata`:

| Field | Type | Description |
|---|---|---|
| `bpm` | `i32` | Beats per minute |
| `root_semitone` | `u8` | Root note (0 = C) |
| `chord_description` | `String` | Human-readable chord loop (e.g. `"C – D# – G – D#"`) |
| `total_beats` | `u64` | Total number of beats |
| `total_duration` | `f64` | Exact duration in seconds, silences included |
| `data_byte_len` | `u64` | Byte length used as seed |

## Streaming synthesis (`SampleReader`)

For large files, generate samples on the fly from any `std::io::Read` source without loading everything into memory first:

```rust
use std::fs::File;
use chiptunomatic::{Chiptunomatic, Sample};

let mut chip = Chiptunomatic::default().with_default_plugins();

chip.load_song_metadata_from_path("big_file.bin")?;

let file = File::open("big_file.bin")?;
let mut reader = chip.sample_reader(file);
let mut buf = [Sample::default(); 1024];

loop {
    let n = reader.next_buf(&mut buf)?;
    if n == 0 {
        break; // end of stream
    }
    for sample in &buf[..n] {
        // process sample.left and sample.right
    }
}
```

`SampleReader` also implements `Iterator<Item = std::io::Result<Sample>>`.

## Mixer and stem control

Each track has five stems — **voice**, **square** (melody), **triangle** (bass), **noise** (drums), **sfx** — plus a master output. All are controlled through `MixerConfig`:

```rust
use chiptunomatic::{MasterOutput, MixerConfig, StemOutput};

chip.mixer_mut().set_config(MixerConfig {
    master_output: MasterOutput {
        volume: 0.8,
        muted: false,
    },
    voice_output:    StemOutput { volume: 1.0, muted: false, solo: false },
    square_output:   StemOutput { volume: 1.0, muted: false, solo: true },  // melody only
    triangle_output: StemOutput { volume: 1.0, muted: true,  solo: false }, // bass muted
    noise_output:    StemOutput { volume: 1.0, muted: false, solo: false },
    sfx_output:      StemOutput { volume: 1.0, muted: false, solo: false },
});
```

Multiple solos are additive: every stem whose `solo` flag is `true` is heard; the rest are silenced.

`Sample::left` and `Sample::right` are the final stereo mix and `Sample::value` their mono average. `Sample::stems` exposes the per-stem floats before the effects and the limiter, useful for visualisation or custom mixing.

## Modes

Each mode produces a different musical style. The default instance has only the `chiptune` mode. Call `.with_default_plugins()` to register all built-in modes:

```rust
// List available modes.
let modes = chip.modes(); // ["chiptune", "lofi", "rock", "metal", ...]

// Switch mode, then load the metadata: the tempo, chords and structure depend on the mode.
chip.set_mode(&"rock".to_string())?;
chip.load_song_metadata_from_path("my_file.bin")?;
```

| Mode | Character |
|---|---|
| `chiptune` | Classic 8-bit square / triangle / noise |
| `lofi` | Jazz chords on electric piano, dusty swung drums, worn tape |
| `rock` | Power chords, overdriven bass, loud kit |
| `metal` | Hard-clipped power chords, double-kick patterns |
| `rap` | 90s boom-bap: chopped soul loop, crunchy drums, bass on the kick |
| `trap` | Half-time: dark keys and bells, sliding 808, rolling hi-hats |
| `toy` | FM kalimba tines with octave shimmer |
| `samba` | Strummed cavaquinho, syncopated melody, full batucada with surdos on beats 2 & 4 |
| `koto` | Koto ensemble in the hirajoshi scale: ringing strings, shakuhachi, sparse taiko |

Two more modes, `persian` and `medieval`, are not registered by default. Add them with `register_plugin`, e.g. `chip.register_plugin(Box::new(PersianPlugin {}))`.

## Custom mode (Plugin)

Implement `Plugin` to register a completely custom mode:

```rust
use chiptunomatic::plugin::{Plugin, SampleStepConfig};
use chiptunomatic::{synth, BassNote, DrumStep, MelodyNote, SampleStem, StemSample, TriangleNote};

#[derive(Debug, Clone)]
struct MyPlugin;

impl Plugin for MyPlugin {
    fn mode(&self) -> &'static str { "my_mode" }
    fn mode_string(&self) -> String { self.mode().to_string() }

    fn tempo_from_seed(&self, seed: u32) -> i32 { 100 + (seed % 20) as i32 }

    // Degrees of the scale, one chord per bar.
    fn chord_progression_from_seed(&self, _seed: u32) -> Vec<usize> { vec![0, 3, 4, 3] }

    fn sample_melody_note(&self, note: MelodyNote, sample_rate: u32) -> Vec<StemSample> {
        let sr = f64::from(sample_rate);
        let raw = synth::square(sr, synth::midi_to_hz(note.midi), note.duration, 0.3, 0.5);
        synth::envelope(sr, &raw, 0.005, 0.05, 0.7, 0.05)
            .into_iter()
            .map(|value| StemSample { value, byte_index: note.byte_index })
            .collect()
    }

    fn sample_bass_note(&self, note: BassNote, sample_rate: u32) -> Vec<StemSample> {
        TriangleNote { midi: note.midi, duration: note.duration, byte_index: note.byte_index }
            .sample_triangle(sample_rate)
    }

    // Add the sound of one drum step to `samples`.
    fn sample_step(&self, step: &DrumStep, config: SampleStepConfig, samples: &mut Vec<f32>) {
        if step.kick {
            let raw = synth::sine(config.sample_rate, 60.0, 0.1, 0.5);
            let kick = synth::envelope(config.sample_rate, &raw, 0.001, 0.08, 0.0, 0.01);
            for (out, value) in samples.iter_mut().zip(kick) {
                *out += value;
            }
        }
    }
}

chip.register_plugin(Box::new(MyPlugin));
chip.set_mode(&"my_mode".to_string())?;
```

All the other methods have a default. Override them to change the scale, the drum patterns and fills, the bass and melody rhythms, the voice, the chords, the song structure, the balance and the effects: see the documentation of `Plugin`.

## Custom random

The noise of the drums comes from a `Random` implementation, seeded by each song. The default, `SeededRandom`, gives the same sequence on every platform and version, so keep it if songs must be reproducible. `StdRandom` is also deterministic, but its sequence may change with the version of the `rand` crate:

```rust
use chiptunomatic::random::StdRandom;

let chip = Chiptunomatic::default()
    .with_random(Box::new(StdRandom::new()));
```

## WAV export

With the `wav` feature (included in `default`), convert any file directly to a stereo WAV on native targets:

```rust
chip.file_to_wav("input.bin", "output.wav")?;
```

This calls `load_song_metadata_from_path` and streams synthesis internally; no large intermediate buffer is allocated.

## Feature flags

| Flag | Default | Description |
|---|---|---|
| `std` | yes | Enables `std`-dependent APIs (`SampleReader`, path helpers, `StdRandom`) |
| `wav` | yes | Enables `file_to_wav` via the `hound` crate (requires `std`) |
| `js` | no | Wires `getrandom`'s JS backend for `wasm32-unknown-unknown` in a JS host |

## Constants

```rust
use chiptunomatic::constants::SAMPLE_RATE; // 44_100 u32
```

All synthesis runs at 44 100 Hz. `Sample::to_pcm16` gives the left and right channels as 16-bit PCM.
