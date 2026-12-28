# chiptunomatic

[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-blue.svg)](https://www.gnu.org/licenses/agpl-3.0)
[![GitHub Pages](https://img.shields.io/badge/deployed-GitHub%20Pages-blue?logo=github)](https://nauja.github.io/chiptunomatic)

<p align="center"><img src="https://raw.githubusercontent.com/Nauja/chiptunomatic/media/preview-v0.3.0.gif"/></p>

Turn any file into a chiptune. Drop in a binary, an executable, a document — anything. The file name and its byte length set the frame of the song: key, tempo, chord progression, drum pattern and structure. The bytes themselves write the melody, and every single byte counts. The same file always produces the same tune.

The output is a 44 100 Hz stereo mix of synthesized stems:

- **Voice** — mode-specific melodic lead layered over the melody (vibrato sine in Chiptune, FM ney flute in Persian, saturated vocal in Metal, …)
- **Square** — melody over a pentatonic chord progression
- **Triangle** — bass line
- **Noise** — kick / snare / hi-hat drum pattern, with fills
- **SFX** — video-game effects in Chiptune, vinyl and tape texture in Lofi

The project is a Rust workspace with three crates and a Next.js web UI:

| Crate | Description |
|---|---|
| `chiptunomatic` | Core library — `no_std` + WASM-compatible, no I/O |
| `chiptunomatic-cli` | Native CLI with interactive TUI and WAV export |
| `chiptunomatic-wasm` | wasm-bindgen bindings for the browser |

## Demo

The web app runs entirely in your browser — no file is ever uploaded. Drop any file, get a chiptune, download the WAV. Drop several files to play them one after the other as a playlist. The music starts while the rest of the song is still being composed.

**https://nauja.github.io/chiptunomatic**

## Why

Chiptunomatic is a long-standing personal project: generate procedural chiptune music directly from arbitrary files, with no manual composition involved. The original question was simple — given that every file is just a stream of bytes, how would an AI like Claude decide to map those bytes to music?

The first results were exactly what you'd expect: a wall of essentially random notes with no structure, no rhythm, and no harmonic logic. From there the project was refined entirely through prompting — describing what was missing, explaining what "better" should sound like, and letting Claude propose and implement the changes. Chord progressions were added so notes relate to each other. Structured drum patterns replaced the noise. A classic song form (intro → verse → chorus → bridge → outro) gave each file a shape that feels like a real track rather than an accident. Synthesis was tuned mode by mode until each one had a recognisable character.

The result is less "AI writes music" and more "AI and human iterate together on a rule system until the output is worth listening to" — which turned out to be the more interesting experiment.

**Disclaimer.** The author knows nothing about music. All musical terminology, synthesis descriptions, mode breakdowns, and in-depth technical explanations in this README were written by Claude. If something sounds wrong to a musician, it probably is — but it was Claude's call, not mine.

## CLI

### Download

Pre-built binaries are attached to every [GitHub release](https://github.com/Nauja/chiptunomatic/releases/latest):

| Platform | File |
|---|---|
| Linux x86-64 | `chiptunomatic-x86_64-unknown-linux-gnu` |
| macOS Apple Silicon | `chiptunomatic-aarch64-apple-darwin` |
| Windows x86-64 | `chiptunomatic-x86_64-pc-windows-msvc.exe` |

### Build from source

**Linux** — install ALSA headers first:

```sh
sudo apt-get install libasound2-dev pkg-config
cargo build --release -p chiptunomatic-cli
# binary at target/release/chiptunomatic
```

**macOS** (Apple Silicon and Intel — no extra dependencies; uses Core Audio):

```sh
cargo build --release -p chiptunomatic-cli
# binary at target/release/chiptunomatic
```

**Windows** (no extra dependencies):

```sh
cargo build --release -p chiptunomatic-cli
# binary at target\release\chiptunomatic.exe
```

### Usage

```
chiptunomatic [FILE] [OPTIONS]
```

| Mode | Command |
|---|---|
| Open TUI and start playing `FILE` | `chiptunomatic path/to/file` |
| Open TUI with file browser | `chiptunomatic` |
| Export to WAV and exit | `chiptunomatic path/to/file -o out.wav` |
| Print song metadata and exit | `chiptunomatic path/to/file --info` |
| Play in lofi mode | `chiptunomatic path/to/file -m lofi` |
| Play in rock mode | `chiptunomatic path/to/file -m rock` |
| Play in metal mode | `chiptunomatic path/to/file -m metal` |
| Play in trap mode | `chiptunomatic path/to/file -m trap` |
| Play in rap mode | `chiptunomatic path/to/file -m rap` |
| Play in koto mode | `chiptunomatic path/to/file -m koto` |
| Play in toy mode | `chiptunomatic path/to/file -m toy` |
| Play in samba mode | `chiptunomatic path/to/file -m samba` |

**Options**

```
-o, --output <FILE>   Write generated audio to a WAV file and exit
    --info            Print metadata for the input file and exit
-m, --mode <MODE>     Music mode: chiptune (default), lofi, rock, metal, rap, trap, toy, samba, koto
    --volume <FLOAT>  Master playback volume (default: 0.25)
    --muted           Mute master output
    --config <FILE>   Path to a custom config file
    --autoplay        Start with autoplay enabled
```

Per-stem settings (volume, mute, solo) are configured through the [config file](#config-file).

### Config file

On first run the CLI creates a commented-out default config at:

| Platform | Path |
|---|---|
| Linux / macOS | `~/.config/chiptunomatic/config.yml` |
| Windows | `%LOCALAPPDATA%\chiptunomatic\config.yml` |

All fields are optional. Uncomment and edit the ones you want to change:

```yaml
# Enabled music modes (at least one required).
# Comment out the whole block to enable all modes.
#modes:
#  - chiptune
#  - lofi
#  - rock
#  - metal
#  - rap
#  - trap
#  - toy
#  - samba
#  - koto

# Default music mode (must be one of the enabled modes above)
#mode: chiptune

# Start with autoplay enabled (automatically advance to the next file when playback ends)
#autoplay: false

# Master volume (0.0 = silent, 1.0 = full)
#volume: 0.25

# Mute master output
#muted: false

# Per-stem settings
#voice:
#  volume: 1.0
#  muted: false
#  solo: false

#square:
#  volume: 1.0
#  muted: false
#  solo: false

#triangle:
#  volume: 1.0
#  muted: false
#  solo: false

#noise:
#  volume: 1.0
#  muted: false
#  solo: false

#sfx:
#  volume: 1.0
#  muted: false
#  solo: false
```

The `modes` list restricts which modes are available in the TUI's mode switcher (`m` / `Shift+M`). If omitted, all modes are enabled. At least one valid mode name must be listed — the CLI exits with an error otherwise. It also exits with an error, rather than ignoring the file, when the config cannot be read or `mode` is not one of the enabled modes.

CLI flags (`--volume`, `--muted`, `--mode`) override the config file. Multiple solos are additive — if both `square` and `triangle` are soloed, only those two stems are heard.

### TUI key bindings

| Key | Action |
|---|---|
| `?` | Show all the keys |
| `q` / `Esc` | Quit (if a stem button is focused, unfocuses it first) |
| `h` `j` `k` `l` / arrow keys | Navigate the file browser |
| `Ctrl+h` | Toggle hidden files |
| `Enter` | Play the selected file; if it is already playing, pause / resume |
| `Space` | Pause / resume, wherever the cursor is |
| `n` / `p` | Next / previous song of the folder |
| `,` / `.` | Go back / forward 5 seconds |
| `a` | Toggle autoplay, which plays the files of the folder one after the other |
| `m` / `Shift+M` | Next / previous music mode; restarts the current song in the new mode |
| `+` / `-` | Change the volume |
| `0` | Mute / unmute |
| `Tab` / `Shift+Tab` | Cycle focus forward / backward through the stem M/S buttons; `Space` then toggles the focused M (mute) or S (solo) button |
| `w` | Save the song as `<mode>-<file>.wav` in the current directory, at full volume and with the stems that are not muted. An existing file is never replaced |

The TUI shows the real-time waveform of each stem (square top-left, voice and sfx top-right, triangle bottom-left, noise bottom-right) with its peak level, the progress of the song, and the root note, BPM, chord progression, beats and duration of the current song and of the selected file.

### From bytes to music

**Reading the file.** The song is made of 4-beat bars and every bar reads an equal share of the file, however big it is. The bytes are folded into a running hash, so changing any byte changes the song from that point on. A file provides one beat every 3 bytes, up to the full song structure (about 720 bytes); smaller files get a shorter song that still has a hook and an ending.

**Themes.** Intro/chorus/outro, verse, pre-chorus and bridge each have a four-bar theme. It is written from the file the first time it is needed, then recalled with small variations drawn from the bytes of the current bar. Busy data (compressed or binary) gives busier melodies than repetitive data (text, padding).

**Harmony.** The chord progression restarts with every section. Notes on beats 1 and 3 and long notes belong to the current chord, the others may pass between them, and each section ends on the root of its chord. The second voice is always a consonant interval below the melody. The song ends on the tonic.

**Bass and drums.** Each mode has its own bass figures; choruses switch to another one. Sections end with a drum fill, and lofi and rap swing.

**Mix.** Levels are balanced per mode, with stereo placement, an echo on the dotted eighth and a light reverb. A soft limiter replaces normalisation, so the volume is constant from the first note.

### Mode comparison

| | Chiptune | Lofi | Rock | Metal | Persian | Trap | Rap | Medieval | Koto | Toy | Samba |
|---|---|---|---|---|---|---|---|---|---|---|---|
| **BPM** | 150–179 | 70–87 | 115–145 | 140–175 | 72–90 | 132–151 | 84–95 | 80–100 | 77–94 | 95–114 | 96–111 |
| **Scale** | Pentatonic minor | Major (7 notes) | Pentatonic minor | Pentatonic minor | Persian (b2, M3, P4, P5) | Harmonic minor | Natural minor | Dorian pentatonic | Hirajoshi (M2, m3, P5, m6) | Major pentatonic | Major (7 notes) |
| **Melody** | Square wave | Electric piano jazz chords + vibraphone, guitar or flute lead | Power chord square + soft clip | Power chord square + hard clip | FM ney flute (1:1, β=0.35) + octave whistle | Electric piano or inharmonic FM bell + choir | Chopped electric piano loop + soloist | Additive recorder (3 partials) + KS lute | Lead koto + arpeggios of a second one, shakuhachi | FM tine (3:1, β=1.2) + octave shimmer | Strummed cavaquinho + softer cavaquinho lead |
| **Bass** | Triangle wave | Round upright-like bass | Overdriven triangle | Saturated square, very heavy | Karplus-Strong setar/oud | Distorted sliding 808, on the kick | Filtered bass, on the kick | Open-fifth organum drone (root + P5) | Bass koto | Gentle sine | Plucked, root and fifth |
| **Kick** | Square wave | Pitch-sweep sine, soft | Square + sine sub, heavy | Square + sine sub, loud | Sine thump 130–145 Hz (tombak dom) | Short pitch-sweep sine | Pitch-sweep sine + knock, crunchy | Sine thump + noise transient (tabor) | Two-mode sine sweeps + thud (large taiko) | Sine thump, very soft | Three pitch-sweep sines, deepest on beats 2+4 (surdos) |
| **Snare** | Noise burst | Muffled noise + 185 Hz body, late | Loud noise + 200 Hz body | Explosive noise + 220 Hz body | Noise + 380 Hz body, short (tombak tak) | Three-burst clap on beat 3 | Noise + 192/331 Hz body + room | Noise + 100 Hz body (frame drum) + tambourine jingles | 330 Hz skin + stick (small taiko) | Noise + 150 Hz body, barely audible | Accented sixteenths (caixa) + shaker |
| **Hi-hat** | Moderate noise | Dusty, swung | Crisp, loud | Crisp, aggressive (8ths or 16ths) | Very sparse, restrained (finger cymbals) | Straight with rolls | Swung, crunchy | 4-partial inharmonic bell (cymbala) + metallic transient | Wood blocks + temple bell | Nearly silent tick | Teleco-teco on a tight skin (tamborim) + bells (agogô) |
| **Chords** | Pentatonic minor | maj9 / m9 / 13 turnarounds | I–V–IV rock patterns | Dark minor loops (i–m3–P5, i–m7) | Modal drone (i–M3–i–P4, i–b2–i–M3) | Harmonic minor loops | Two- to four-chord soul loops | Root–P4–P5 modal | Slow i–VI–v movements | Major pentatonic bright loops | 6/9, m7 and 9 turnarounds |

### Chiptune mode

Chiptune mode emulates the sound of a late-1980s game console — NES-style pulse waves, a triangle bass, noise percussion, and short video-game SFX interjections. It is the default mode.

**Tempo and chords.** BPM ranges from 150 to 179 (base 165, ±14 from the seed). Chord progressions are drawn from a shared pentatonic-minor table.

**Melody — NES pulse waves.** The melody combines two square-wave voices:
- *Lead* — amplitude 0.28, duty cycle tied to the scale degree (0.5 / 0.25 / 0.5 / 0.125 cycling through the four NES duty positions), pitched one octave below the raw MIDI value for a warmer register.
- *Harmony* — amplitude 0.18, duty cycle offset from the lead (0.25 / 0.5 / 0.125 / 0.5) so the two voices never share the same waveform shape at the same time.

**Bass.** Triangle wave at the raw MIDI pitch, ADSR-shaped for a smooth attack and decay.

**Drums.** All three voices use a lightweight square/noise synthesis:
- *Kick* — short square wave (60–72 Hz depending on the seed's colour byte), hard-decay envelope, ~120 ms.
- *Snare* — noise burst; backbeats (steps 4 and 12) hit at 0.22 amplitude, off-beats at 0.09.
- *Hi-hat* — closed: 18 ms noise at alternating amplitude (0.10 / 0.05). Open: 90 ms noise with a gentle sustain.

**SFX stem.** Once every 24 melody notes the SFX stem fires a short video-game sound effect. Five types cycle deterministically from the seed:

| # | Name | Synthesis | Duration |
|---|---|---|---|
| 0 | Coin | Two percussive pings (C6 → G6), zero sustain | ~95 ms |
| 1 | Jump | Linear upward pitch glide 180 → 650 Hz, narrow duty | ~180 ms |
| 2 | Power-up | 10-note arpeggio sweep C3 → C6 (18 ms per step) | ~180 ms |
| 3 | Laser | Exponential downward sweep 1800 → 80 Hz, 10 % duty | ~220 ms |
| 4 | 1-UP | E5–G5–E6–C6–D6–G6 jingle, short-short-long rhythm | ~480 ms |

**Song structure.** The section layout is generated from the seed rather than being fixed, giving many song shapes while keeping the same high-level arc. The structure is always: intro → verse → pre-chorus → chorus → verse → pre-chorus → chorus → [bridge →] chorus → outro.

Each structural parameter is derived from a dedicated bit range of the root seed (bits 0–3 are the root note; bits 8–12 are the BPM offset):

| Seed bits | Parameter | Choices |
|---|---|---|
| 16–17 | Verse length | 16 beats (25 %) or 32 beats (75 %) |
| 18 | Intro / outro length | 16 beats (50 %) or 8 beats (50 %) |
| 19 | Pre-chorus length | 16 beats (50 %) or 8 beats (50 %) |
| 20 | Chorus length | 32 beats (50 %) or 24 beats (50 %) |
| 21–22 | Silence after each chorus | 0.3 / 0.5 / 0.7 / 1.0 s (25 % each) |
| 23–24 | Voice active in verse | Yes (~25 %, both bits set) or No (~75 %) |
| 25 | Bridge present | Yes (50 %) or No (50 %) |
| 26 | Bridge length | 16 beats (50 %) or 8 beats (50 %) |

Every mode uses this structure except Rock, which has a fixed one, and Lofi, Rap and Trap, which have their own.

### Lofi mode

Warm and jazzy "beats to study to": chords in front, a sparse lead, dusty drums and a worn tape.

**Tempo and chords.** BPM ranges from 70 to 87. Lofi is the only mode built on the seven-note major scale, which jazz chords need. Six turnarounds (e.g. ii – V – I – vi) use maj9, m9, m7 and 13 chords. The chord names shown in the metadata include the quality, e.g. `Bm9 – E13 – Amaj9 – F#m9`.

**Square stem — electric piano.** This stem plays chords rather than the melody. The bass has the root, so the piano plays the other notes, arranged to move as little as possible from one chord to the next. The file picks the rhythm of the chords. Each one is slightly rolled and behind the beat.

**Voice stem — lead.** Short phrases separated by long rests. The seed picks the instrument: vibraphone, muted jazz guitar or breathy flute.

**Bass.** A round, upright-like tone kept in the low register whatever the key, sliding slightly into each new note.

**Drums.** Soft kick, muffled snare dragging 14 ms behind the beat, ghost notes and heavily swung sixteenths. The drums drop out before a new section instead of playing a fill, and rest during the bridge.

**Structure.** A loop whose layers come and go: intro → beat → lead → beat → break without drums → lead → beat → outro. The intro starts muffled and opens up, the outro fades away, and there are no silences. The seed picks the length of most sections.

**SFX stem — hiss and crackle.** Continuous tape hiss and random vinyl ticks, drawn from the bytes of the file.

**Tape.** The whole mix goes through a tape model: slow pitch drift (wow), a faster and smaller one (flutter), dull highs and gentle saturation. The kick slightly pushes the other instruments down.

### Persian mode

Persian mode is the most harmonically distinctive mode in the collection. It replaces the pentatonic minor scale with a Persian pentatonic that contains an augmented second — the interval that gives Middle Eastern music its instantly recognisable sound.

**Tempo and chords.** BPM sits between 72 and 90, the slowest and most meditative of all modes. Chord progressions are drone-centred and circular, built to emphasise the two most characteristic scale degrees: the flat second (b2) and the major third (M3). Typical patterns: i – M3 – i – P4, or i – b2 – i – M3 — neither resolves in the Western sense; they simply circle back to the root.

**Scale.** Persian mode uses a custom 5-note scale: `[0, 1, 4, 5, 7]` — root, b2 (1 semitone), M3 (4 semitones), P4 (5 semitones), P5 (7 semitones). The crucial interval is the **augmented second** between b2 and M3 — a 3-semitone jump, compared to the standard 2-semitone whole step — which gives every melodic phrase that distinctive Eastern quality. Every note in the melody and every chord root is drawn from this scale.

**Melody — ney flute.** FM synthesis at a 1:1 modulator ratio with β=0.35. The 1:1 ratio means the modulator oscillates at the same frequency as the carrier; this adds mild sidebands that thicken the fundamental without adding bright high harmonics, producing the hollow, slightly reedy tone of the Persian ney reed flute. A faint second voice at twice the frequency (amplitude 0.04) mimics the weak octave overtone present in real ney playing. The envelope has a 40 ms attack — the time the air column takes to establish — followed by a high 78 % sustain and a slow 120 ms release for legato note flow.

**Bass — setar / oud.** Karplus-Strong plucked-string synthesis at the chord root. A 6 ms linear ramp softens the initial pluck transient into the mellow, warm attack of a gut or nylon string. Natural pitch-dependent decay from the algorithm means low notes sustain much longer than high notes, matching the acoustic behaviour of a real setar or oud.

**Voice.** A slow (4.5 Hz), deep (±2.5 %) vibrato sine with a long 60 ms onset. The slow rate and wide depth produce the winding, melismatic character of Persian classical singing — long sustained tones with expressive pitch inflection.

**Drums — tombak goblet drum.** The tombak is the primary Persian percussion instrument. Two stroke types dominate:
- *Dom (kick)* — the deep bass stroke, synthesised as a pitched sine at 130–145 Hz (seeded per file) plus a sub-octave sine layer. Both decay in ~65–70 ms to silence, creating the resonant body thump of a goblet drum head. Patterns are drawn from three dedicated tables that reflect common tombak rhythms: dom on beats 1, &2, 4; a 3-beat feel inside 4/4; or a sparse ornate figure.
- *Tak (snare)* — the high-pitched finger-snap stroke on the drum edge. A short (≤40 ms) noise burst is blended with a 380 Hz body tone for the crisp, bright crack of a hard edge hit. Patterns fill the spaces left by the dom strokes, creating the interlocking quality of real tombak playing.
- *Finger cymbals (hat)* — very sparse metallic accents at low amplitude (10–12 %). Closed hits are under 18 ms; an open ring (120 ms with 20 % sustain) appears at most once per pattern on beat 3, giving the percussion section a moment to breathe.

### Rap mode

90s boom-bap: a chopped minor loop, crunchy drums and a deep bass.

**Tempo and chords.** BPM ranges from 84 to 95. Short loops in natural minor go back and forth between a few soul chords (e.g. `Am9 – Dm9`), and hardly change during the song, as a sample would.

**Square stem — the sample.** Chords cut short like chops from an old record, played by an electric piano, then degraded by a sampler model (22 kHz, 9 bits).

**Voice stem — soloist.** Short phrases during the hooks: muted trumpet, flute, vibraphone or guitar. Verses leave the space to a rapper.

**Triangle stem — bass.** A filtered bass playing exactly with the kick.

**Drums.** Heavy kick, cracking snare on 2 and 4, swung hats and ghost notes that change from bar to bar, all through a 26 kHz, 10-bit sampler model.

**SFX stem.** Vinyl hiss and crackle.

**Structure.** Intro with the loop behind a filter → verse → hook → verse → drum break → hook → fade-out. The beat stops or stutters before each new section.

### Trap mode

Dark, half-time trap: sliding 808s, minor keys and bells, and rolling hi-hats.

**Tempo and chords.** BPM ranges from 132 to 151, felt at half speed because the clap lands on beat 3. The scale is the harmonic minor, whose raised seventh gives a sinister colour. One four-bar loop runs through the whole song with hardly any variation.

**Square stem — lead.** An electric piano or a glassy, inharmonic FM bell depending on the seed, with a quiet second voice below, through a wide echo and reverb.

**Voice stem — choir.** Two slightly detuned singers on "ah", an octave below the lead. They come in for the drops.

**Triangle stem — 808.** A distorted sine that always hits together with the kick, holds until the next one, and slides from note to note.

**Drums.** Short hard kick, a clap made of three quick bursts, and straight hi-hats broken by rolls of 2 to 4 strokes per sixteenth that change in every bar. Sections end with a snare build-up or a sudden silence.

**Structure.** Filtered intro → drop → stripped verse → drop → rhythm section alone → break rising from under water → drop → outro. The seed picks the length of the middle sections.

### Metal mode

Metal mode pushes everything as hard and fast as it goes — distorted power chords, double-kick patterns, and an explosive snare.

**Tempo and chords.** BPM sits between 140 and 175 — the fastest of all modes. Chord progressions are locked to dark, circular minor loops (i – m3 – P5 – m3, i – m7 – m3 – i, etc.) that never resolve, holding that relentlessly ominous quality characteristic of the genre.

**Melody.** Two square waves form a power chord — root and perfect fifth (7 semitones). Both go through a very fast 1 ms attack and a high 92 % sustain envelope, then the combined signal is **hard-clipped** at ±0.65 and scaled down. Hard clipping (as opposed to the soft `x / (1 + |x|)` saturation used in rock) squares off the peaks completely, adding the dense harmonic cloud that distinguishes a truly distorted guitar tone. A quieter harmony voice is layered underneath with the same treatment.

**Bass.** A square wave driven through a soft saturator `d / (1 + |d|)` at gain × 2.2, resulting in a thick, compressed bass tone with significant upper harmonics. The envelope has a very fast 1 ms attack, 18 ms decay to a 75 % sustain — always present, never sustained loosely.

**Voice.** The default vibrato sine is replaced with a harsher vocal: faster vibrato (7 Hz), wider pitch depth (±4 %), then the result is pushed through the same soft saturator at gain × 2.2. This produces the clipped, harmonic-rich character of metal harsh vocals without generating noise.

**Drums.** The kit is the punchiest of all modes, with tight double-kick patterns and a cracking snare:
- *Kick* — a square wave at 55–63 Hz (higher than rock, punchier) layered with a 42 Hz sine sub. Both are enveloped tightly (40–55 ms decay) for a sharp double-kick attack at 48–26 % amplitude respectively. Patterns are drawn from three dedicated tables: 8th-note double-kick (every two 16th steps), gallop (1+&1+2), or syncopated 16ths — the specific pattern is seeded so each file gets a consistent feel.
- *Snare* — a noise burst at up to 36 % amplitude on the backbeats (steps 4 and 12), with a 220 Hz sine crack layered on accented positions. Non-backbeat hits drop to 16 % amplitude.
- *Hi-hat* — crisp noise bursts at 14 % amplitude, very short (under 14 ms on closed steps). Three hat patterns — 8th notes, relentless 16ths, or syncopated 16ths — driven by the seed. An open hat on beat 3 or &4 (seed-dependent) gives a brief ring between sections.

### Rock mode

Rock mode pushes every layer harder and faster.

**Tempo and chords.** BPM ranges from 115 to 145. Chord progressions use driving I–V–IV patterns (e.g. I – V – IV – V, I – IV – V – IV) to keep the harmonic motion energetic.

**Melody.** Two square waves are stacked to form a power chord — the root note and the perfect fifth 7 semitones above it. Both are passed through soft saturation (`x / (1 + |x|)`) after mixing, which rounds off the harsh square-wave peaks and adds a subtle distortion character. The envelope has a very fast 2 ms attack, minimal decay, and a high 80 % sustain so the notes hold aggressively.

**Bass.** A triangle wave is driven hard (amplitude × 1.8) then soft-clipped, adding upper harmonics that give the bass line a gritty, overdriven quality. A snappy 2 ms attack and 75 % sustain keep it punchy and forward in the mix.

**Drums.** All three drum voices are significantly louder and more present:
- *Kick* — a square wave at ~65 Hz layered with a 50 Hz sine sub for physical low-end weight. Both are enveloped tightly for a sharp, heavy thud.
- *Snare* — a loud noise burst (35 % amplitude on backbeats 2 and 4, 15 % elsewhere), with a 200 Hz sine tone blended in on the accented backbeats for a cracking snap.
- *Hi-hat* — crisp and tight, roughly twice the amplitude of the chiptune hi-hat; open hats ring for up to 120 ms with a slow decay.

### Medieval mode

Medieval mode is the most harmonically distinctive — it replaces the pentatonic minor scale with a Dorian pentatonic (root, M2, P4, P5, m7) built entirely on perfect consonances, and replaces every synthesised voice with period-appropriate timbres.

**Tempo and chords.** BPM sits between 80 and 100 — unhurried and processional. Chord progressions are restricted to the root, perfect fourth, and perfect fifth (e.g. i – P5 – P4 – P5, i – P4 – i – P5). These are the intervals that defined medieval polyphony: no thirds, no sevenths, just open perfect consonances that give the music its characteristic spaciousness and modal ambiguity.

**Scale.** Unlike every other mode, medieval uses a different melodic scale: `[0, 2, 5, 7, 10]` — a Dorian pentatonic. The melody algorithm operates on this scale, so all melodic steps and harmony notes are drawn from it. The absence of the minor third makes the mode feel neither clearly major nor minor — exactly the tonal quality of Gregorian and early secular music.

**Melody.** Two voices layer to form a two-part texture:
- *Recorder (lead)* — additive synthesis with three near-harmonic partials on the melody pitch: a strong fundamental (amplitude 0.32), a faint second harmonic at ~8 % (0.026), and a fainter third harmonic at ~4 % (0.013). Stacking these partials gives the slightly hollow, breathy character of a wooden recorder without any buzz or edge. The envelope has a slow 22 ms attack — real recorders need time before the tone speaks cleanly — a short 30 ms decay to a high 88 % sustain, and a 100 ms release so notes flow legato.
- *Lute (accompaniment)* — Karplus-Strong plucked-string synthesis on the harmony pitch at amplitude 0.20. The physical model produces natural pitch-dependent decay: high notes ring briefly, low notes sustain longer, matching the behaviour of a real lute string.

**Bass.** An open-fifth organum drone: root sine (amplitude 0.28) plus a perfect fifth 7 semitones up (amplitude 0.14), both shaped by a 20 ms attack, a 50 ms decay to a 70 % sustain, and a 200 ms release. Sustained parallel fifths were the defining bass texture of early medieval polyphony (organum).

**Drums.** Patterns are sparse and processional — at most 2–4 hits per bar, drawn from dedicated medieval pattern tables rather than the denser patterns used by other modes. All three voices are restrained, evoking period percussion rather than a modern kit:
- *Tabor (kick)* — a pitched sine at 150–170 Hz, shaped to a 120 ms decay to silence, with a short 12 ms beater-on-skin noise transient layered at the attack. The noise burst gives the dry initial impact of a mallet striking a small drum; the sine carries the body resonance.
- *Frame drum + tambourine jingles (snare)* — a noise burst blended with a 100 Hz membrane tone produces the soft thud of a hand-held frame drum. Overlaid on every hit are three detuned tambourine jingles — sines at 3 100–3 700 Hz at ratios 1 : 1.09 : 1.21 plus a noise component — giving the shimmering metallic jangle of zill pairs. Accented positions hit at full amplitude; others are halved.
- *Cymbala (hat)* — four inharmonic bell-mode partials at ratios 1 : 2.76 : 5.4 : 8.93 (hum, tierce, quint, and nominal modes of a cast-bronze resonator), with a fundamental at 1 000–1 580 Hz, combined with a brief 12 ms broadband noise burst for the metallic clang of the strike. The four inharmonic partials remove the "electronic bip" character that two pure sines produce and give the cymbal its cast-metal shimmer. Closed hits decay in ~110 ms; open-hat steps ring for up to 300 ms.

### Koto mode

A small Japanese ensemble around a koto, slow and spacious.

**Tempo and chords.** BPM ranges from 77 to 94. The scale is hirajoshi `[0, 2, 3, 7, 8]`, the usual tuning of the koto and the scale of *Sakura*. Slow movements around the tonic only use the degrees that have a fifth in this scale.

**Voice stem — lead koto.** Each string is the sum of the modes of a string plucked near its end, the high ones dying first, with the touch of an ivory pick. Strings keep ringing under the next notes. Strong notes are doubled an octave below, and long ones may receive a gesture of koto players: a pressed string gliding up to its note, a vibrato, the same string repeated faster and faster, or a run down the strings.

**Square stem — second koto.** Arpeggios on softer strings.

**Triangle stem — bass koto.** Thick strings on the root and fifth.

**SFX stem — shakuhachi.** A breathy bamboo flute following the melody a little freely, in the choruses and in a quiet solo.

**Drums.** Sparse on purpose: a large taiko, a small one that may end a phrase with a roll, wood blocks, and a temple bell opening each phrase.

**Structure.** Koto alone → verse with the other strings → chorus with everybody → shakuhachi solo → verse → chorus → fade-out.

### Toy mode

Toy mode is built around the sound of a kalimba — a small lamellaphone whose tines produce a bright, bell-like pluck with a natural octave shimmer. The overall character is intentionally small, sweet, and light.

**Tempo and chords.** BPM sits between 95 and 114 — moderate and playful. Chord progressions are drawn from the major pentatonic scale in simple, upbeat loops (e.g. root – M3 – P5 – M3, root – M6 – P5 – root) that feel unambiguously cheerful.

**Scale.** Toy mode uses the major pentatonic: `[0, 2, 4, 7, 9]` (root, M2, M3, P5, M6). Every melodic step and harmony note is drawn from this scale, keeping the mood bright and avoiding any minor-mode tension.

**Melody — FM tine with octave shimmer.** Unlike the koto (which uses Karplus-Strong), the kalimba melody uses FM synthesis to capture the character of a struck metal tine. A 3:1 modulator ratio and a modulation index of 1.2 introduce the slight inharmonicity of metal without going into bell territory — the result is bright and clear rather than twangy or plucked. The envelope has a very fast 1 ms attack (the immediate snap of the tine), a 220 ms decay to a low 8 % sustain, and a 100 ms release — so each note has a prominent "tink" front edge that then settles into a quiet ring.

The octave shimmer is a second FM voice at the same parameters pitched one octave up (amplitude 0.28). Its envelope decays in just 100 ms to a 2 % sustain, so it vanishes well before the fundamental — matching exactly what happens on a real kalimba tine, where the upper partial fades within the first fraction of a second and leaves the fundamental to sustain alone.

**Bass.** A gentle sine wave at moderate amplitude (0.28) with a slow-ish 120 ms decay to a 45 % sustain. Warm harmonic support without competing with the tines.

**Percussion.** Deliberately minimal and delicate — nothing that would overpower the subtle plucked texture:
- *Toy kick* — a soft pitched sine at ~100–120 Hz, low amplitude (22 %), short 80 ms decay. A gentle thump rather than a heavy hit.
- *Toy tap* — a very quiet noise burst blended with a 150 Hz body tone. Barely audible on non-accented steps; accented backbeats are still restrained.
- *Shimmer hat* — tiny noise bursts at 2–4 % amplitude, under 10 ms. Essentially inaudible on closed steps; open-hat steps get a slightly longer airy puff.

### Samba mode

A roda de samba: strummed cavaquinho, a syncopated melody, a walking bass and a full batucada.

**Tempo and chords.** BPM ranges from 96 to 111. The scale is the major scale, with turnarounds of four rich chords that always fall back on the tonic (e.g. `A6/9 – F#m7 – Bm7 – E9`).

**Square stem — cavaquinho.** Plucked strings strummed up and down, with a nylon guitar an octave below. They play teleco-teco rhythms that lean on the beat in the first half of the bar and avoid it in the second.

**Voice stem — lead.** A second cavaquinho with a softer tone than the strummed one, and a quieter voice below the melody. Its phrases have their own syncopated rhythms, many with the short-long-short figure typical of Brazilian music.

**Triangle stem — bass.** A round plucked bass going from the root to the fifth, pushed by a sixteenth, and leading into the next chord.

**Drums.**
- *Surdos* — three sizes: a short one on beats 1 and 3, the deepest on beats **2 and 4**, which makes the music sway, and a third one cutting between them.
- *Caixa and shaker* — on all the sixteenths, leaning on the first and last of each beat.
- *Tamborim* — one of three teleco-teco figures, in the same direction as the cavaquinho.
- *Agogô* — two iron bells joining every other phrase.
- *Repinique* — calls the next section while the others stop.

**SFX stem.** The laughing glides of a cuíca, in the choruses and the percussion break.

**Structure.** Strings alone → verse → chorus → percussion break → verse → chorus → fade-out.

## Feedback & Support

Feedback, bug reports, and feature ideas are very welcome — feel free to [open an issue](https://github.com/Nauja/chiptunomatic/issues) on GitHub.

If you find the app useful and want to support its development:

[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/P8H4213C8K)