//! Composes a song in a thread, a little ahead of what is heard, and feeds it to the sound device.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Read as _, Seek as _, SeekFrom};
use std::path::Path;
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::time::Duration;

use anyhow::{Context as _, Result};
use chiptunomatic::constants::SAMPLE_RATE;
use chiptunomatic::consumer::Consume as _;
use chiptunomatic::{Chiptunomatic, MasterOutput, MixerConfig, Sample, SongMetadata};
use rodio::{OutputStream, Source};

use crate::stem_plot::StemPlotBuffer;

/// Samples handed over at once, about 6 ms
const BLOCK: usize = 256;
/// How far ahead to compose. Some modes need up to 0.15 s for a single step; anything longer
/// would delay the effect of the mute and solo buttons.
const LOOKAHEAD: usize = SAMPLE_RATE as usize / 4;
/// Distance between the states of the engine that are kept to jump back in the song
const CHECKPOINT: u64 = 5 * SAMPLE_RATE as u64;
/// Samples taken to fade in after a cut
const FADE: f32 = 128.0;

struct Shared {
    blocks: VecDeque<Vec<Sample>>,
    queued: usize,
    /// Changes with every song and jump, so that late blocks of the previous one are dropped
    epoch: u64,
    /// The next block does not follow what was last heard
    cut: bool,
    position: u64,
    /// Nothing is left to compose
    composed: bool,
    outcome: Option<Result<(), String>>,
    paused: bool,
    volume: f32,
    plot: StemPlotBuffer,
}

impl Shared {
    /// Forget what is queued, to continue from `position`
    fn restart(&mut self, position: u64) -> u64 {
        self.blocks.clear();
        self.queued = 0;
        self.epoch += 1;
        self.cut = position > 0;
        self.position = position;
        self.composed = false;
        self.outcome = None;
        self.epoch
    }
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

enum Command {
    Play {
        engine: Box<Chiptunomatic>,
        file: File,
        epoch: u64,
    },
    Seek {
        target: u64,
        epoch: u64,
    },
    Mix(MixerConfig),
}

/// State of the engine at some point of the song
struct Checkpoint {
    position: u64,
    offset: u64,
    engine: Chiptunomatic,
}

struct Composer {
    engine: Chiptunomatic,
    file: File,
    position: u64,
    epoch: u64,
    checkpoints: Vec<Checkpoint>,
    done: bool,
}

impl Composer {
    fn new(engine: Chiptunomatic, file: File, epoch: u64) -> Self {
        Self {
            engine,
            file,
            position: 0,
            epoch,
            checkpoints: Vec::new(),
            done: false,
        }
    }

    /// Compose up to `max` samples; fewer means that the song is over
    fn compose(&mut self, max: usize) -> io::Result<Vec<Sample>> {
        let due = self
            .checkpoints
            .last()
            .map_or(0, |c| c.position + CHECKPOINT);
        if self.position >= due {
            self.checkpoints.push(Checkpoint {
                position: self.position,
                offset: self.file.stream_position()?,
                engine: self.engine.clone(),
            });
        }

        let mut samples = Vec::with_capacity(max);
        let mut bytes = [0; 1024];
        while samples.len() < max {
            if let Some(sample) = self.engine.next() {
                samples.push(sample);
                continue;
            }
            match self.file.read(&mut bytes) {
                Ok(0) => {
                    self.done = true;
                    break;
                }
                Ok(n) => self.engine.extend(&bytes[..n]),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        self.position += samples.len() as u64;
        Ok(samples)
    }

    fn seek(&mut self, target: u64) -> io::Result<()> {
        let nearest = self.checkpoints.iter().rev().find(|c| c.position <= target);
        if let Some(c) = nearest {
            if self.position > target || self.position < c.position {
                let mix = *self.engine.mixer().config();
                self.file.seek(SeekFrom::Start(c.offset))?;
                self.engine = c.engine.clone();
                self.engine.mixer_mut().set_config(mix);
                self.position = c.position;
                self.done = false;
            }
        }
        while self.position < target && !self.done {
            self.compose((target - self.position).min(4096) as usize)?;
        }
        Ok(())
    }
}

fn compose_songs(commands: mpsc::Receiver<Command>, shared: Arc<Mutex<Shared>>) {
    let mut composer: Option<Composer> = None;
    loop {
        // Sleep while there is nothing to do
        let busy = composer.as_ref().is_some_and(|c| !c.done);
        let first = if !busy {
            match commands.recv() {
                Ok(command) => Some(command),
                Err(_) => return,
            }
        } else if lock(&shared).queued >= LOOKAHEAD {
            match commands.recv_timeout(Duration::from_millis(10)) {
                Ok(command) => Some(command),
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        } else {
            None
        };

        // Only the last of several jumps matters
        let mut jump = None;
        for command in first.into_iter().chain(commands.try_iter()) {
            match command {
                Command::Play {
                    engine,
                    file,
                    epoch,
                } => {
                    composer = Some(Composer::new(*engine, file, epoch));
                    jump = None;
                }
                Command::Seek { target, epoch } => jump = Some((target, epoch)),
                Command::Mix(mix) => {
                    if let Some(c) = &mut composer {
                        c.engine.mixer_mut().set_config(mix);
                    }
                }
            }
        }

        let Some(c) = &mut composer else { continue };
        let block = match jump {
            Some((target, epoch)) => {
                c.epoch = epoch;
                c.seek(target)
            }
            None => Ok(()),
        }
        .and_then(|()| c.compose(BLOCK));

        let mut s = lock(&shared);
        if s.epoch != c.epoch {
            // Replaced in the meantime, the next command says by what
            continue;
        }
        match block {
            Ok(block) => {
                s.composed = c.done;
                if !block.is_empty() {
                    s.queued += block.len();
                    s.blocks.push_back(block);
                }
            }
            Err(e) => {
                c.done = true;
                s.outcome = Some(Err(e.to_string()));
            }
        }
    }
}

/// What the sound device plays: a single endless stream, silent between the songs.
///
/// The device often runs at another sample rate, and converting separate sounds one by one
/// would leave a small click between them.
pub(crate) struct PlayerSource {
    shared: Arc<Mutex<Shared>>,
    block: std::vec::IntoIter<Sample>,
    /// Samples of silence before looking for a new block
    silence: usize,
    silent: bool,
    volume: f32,
    gain: f32,
    fade: f32,
    last: [f32; 2],
    /// Fades out what was playing before a cut
    tail: [f32; 2],
    right: Option<f32>,
}

impl PlayerSource {
    fn new(shared: Arc<Mutex<Shared>>) -> Self {
        let volume = lock(&shared).volume;
        Self {
            shared,
            block: Vec::new().into_iter(),
            silence: 0,
            silent: true,
            volume,
            gain: volume,
            fade: 1.0,
            last: [0.0; 2],
            tail: [0.0; 2],
            right: None,
        }
    }

    fn next_block(&mut self) {
        let mut s = lock(&self.shared);
        self.volume = s.volume;
        let block = if s.paused { None } else { s.blocks.pop_front() };
        match block {
            Some(block) => {
                if s.cut || (self.silent && s.position > 0) {
                    self.fade = 0.0;
                    self.tail = self.last;
                } else if s.position == 0 {
                    // Keep the attack of the first note
                    self.fade = 1.0;
                    self.tail = self.last;
                }
                s.cut = false;
                s.queued -= block.len();
                s.position += block.len() as u64;
                s.plot.push_samples(&block);
                self.silent = false;
                self.block = block.into_iter();
            }
            None => {
                if s.composed && !s.paused && s.outcome.is_none() {
                    s.outcome = Some(Ok(()));
                }
                if !self.silent {
                    self.tail = self.last;
                }
                self.silent = true;
                self.silence = BLOCK;
            }
        }
    }

    fn next_frame(&mut self) -> [f32; 2] {
        if self.silence == 0 && self.block.len() == 0 {
            self.next_block();
        }
        self.tail = self.tail.map(|v| v * 0.97);
        self.gain += (self.volume - self.gain) * 0.01;
        self.last = match self.block.next() {
            Some(sample) => {
                let gain = self.gain * self.fade;
                self.fade = (self.fade + 1.0 / FADE).min(1.0);
                [
                    sample.left * gain + self.tail[0],
                    sample.right * gain + self.tail[1],
                ]
            }
            None => {
                self.silence = self.silence.saturating_sub(1);
                self.tail
            }
        };
        self.last
    }
}

impl Iterator for PlayerSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if let Some(right) = self.right.take() {
            return Some(right);
        }
        let [left, right] = self.next_frame();
        self.right = Some(right);
        Some(left)
    }
}

impl Source for PlayerSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        2
    }

    fn sample_rate(&self) -> u32 {
        SAMPLE_RATE
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

pub(crate) struct Player {
    shared: Arc<Mutex<Shared>>,
    commands: mpsc::Sender<Command>,
    mix: MixerConfig,
    has_sfx: bool,
    total: u64,
    _stream: Option<OutputStream>,
}

impl Player {
    /// Play on the default sound device
    pub(crate) fn new(mix: MixerConfig) -> Result<Self> {
        let (mut player, source) = Self::detached(mix);
        let (stream, handle) =
            OutputStream::try_default().context("cannot open the sound device")?;
        handle
            .play_raw(source)
            .context("cannot play on the sound device")?;
        player._stream = Some(stream);
        Ok(player)
    }

    /// Player whose sound has to be read from the returned source
    pub(crate) fn detached(mix: MixerConfig) -> (Self, PlayerSource) {
        let shared = Arc::new(Mutex::new(Shared {
            blocks: VecDeque::new(),
            queued: 0,
            epoch: 0,
            cut: false,
            position: 0,
            composed: false,
            outcome: None,
            paused: false,
            volume: mix.effective_master_volume(),
            plot: StemPlotBuffer::new(SAMPLE_RATE as usize * 150 / 1000),
        }));
        let (commands, receiver) = mpsc::channel();
        let composer = Arc::clone(&shared);
        std::thread::spawn(move || compose_songs(receiver, composer));
        let source = PlayerSource::new(Arc::clone(&shared));
        let player = Self {
            shared,
            commands,
            mix,
            has_sfx: true,
            total: 0,
            _stream: None,
        };
        (player, source)
    }

    /// Start a song in the mode of `engine`, stopping the current one
    pub(crate) fn play(&mut self, mut engine: Chiptunomatic, path: &Path) -> Result<SongMetadata> {
        let metadata = load_metadata(&mut engine, path)?;
        let file = File::open(path)?;
        self.has_sfx = engine.has_sfx();
        engine.mixer_mut().set_config(self.engine_mix());
        self.total = (metadata.total_duration * f64::from(SAMPLE_RATE)).round() as u64;

        let mut s = lock(&self.shared);
        s.paused = false;
        s.plot.clear();
        let epoch = s.restart(0);
        drop(s);
        self.send(Command::Play {
            engine: Box::new(engine),
            file,
            epoch,
        });
        Ok(metadata)
    }

    /// Jump forward or backward in the song
    pub(crate) fn seek_by(&mut self, seconds: f64) {
        let mut s = lock(&self.shared);
        let target = s.position as f64 + seconds * f64::from(SAMPLE_RATE);
        let target = target.clamp(0.0, self.total as f64) as u64;
        let epoch = s.restart(target);
        // Unlike the start of a song, its beginning is reached through a cut
        s.cut = true;
        drop(s);
        self.send(Command::Seek { target, epoch });
    }

    pub(crate) fn set_paused(&mut self, paused: bool) {
        lock(&self.shared).paused = paused;
    }

    pub(crate) fn is_paused(&self) -> bool {
        lock(&self.shared).paused
    }

    pub(crate) fn mix(&self) -> &MixerConfig {
        &self.mix
    }

    /// The master volume applies at once, the rest after what is already composed
    pub(crate) fn set_mix(&mut self, mix: MixerConfig) {
        self.mix = mix;
        lock(&self.shared).volume = mix.effective_master_volume();
        self.send(Command::Mix(self.engine_mix()));
    }

    /// The master volume is left to [`PlayerSource`]
    fn engine_mix(&self) -> MixerConfig {
        MixerConfig {
            master_output: MasterOutput::default(),
            ..audible_mix(self.mix, self.has_sfx)
        }
    }

    /// How the song ended, once
    pub(crate) fn take_outcome(&mut self) -> Option<Result<(), String>> {
        let mut s = lock(&self.shared);
        let outcome = s.outcome.take();
        if outcome.is_some() {
            s.composed = false;
        }
        outcome
    }

    /// Samples played and length of the song
    pub(crate) fn progress(&self) -> (u64, u64) {
        (lock(&self.shared).position.min(self.total), self.total)
    }

    pub(crate) fn with_plot<T>(&self, read: impl FnOnce(&StemPlotBuffer) -> T) -> T {
        read(&lock(&self.shared).plot)
    }

    fn send(&self, command: Command) {
        // The thread only stops with the player
        let _ = self.commands.send(command);
    }
}

/// Ignore the solo of an instrument that the mode does not have, which would silence the song
pub(crate) fn audible_mix(mut mix: MixerConfig, has_sfx: bool) -> MixerConfig {
    mix.sfx_output.solo &= has_sfx;
    mix
}

/// Prepare `engine` for a file, refusing what cannot be played
pub(crate) fn load_metadata(engine: &mut Chiptunomatic, path: &Path) -> Result<SongMetadata> {
    let info = std::fs::metadata(path)?;
    // Reading a pipe or a device could block forever
    anyhow::ensure!(info.is_file(), "not a regular file");
    anyhow::ensure!(info.len() > 0, "the file is empty");
    Ok(engine.load_song_metadata_from_path(path)?)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::test_files::TestDir;

    pub(crate) const FULL: MixerConfig = MixerConfig {
        master_output: MasterOutput {
            volume: 1.0,
            muted: false,
        },
        voice_output: STEM,
        square_output: STEM,
        triangle_output: STEM,
        noise_output: STEM,
        sfx_output: STEM,
    };
    const STEM: chiptunomatic::StemOutput = chiptunomatic::StemOutput {
        volume: 1.0,
        muted: false,
        solo: false,
    };

    fn engine(mode: &str) -> Chiptunomatic {
        let mut engine = Chiptunomatic::default().with_default_plugins();
        engine.set_mode(&mode.to_string()).unwrap();
        engine
    }

    /// The song as the engine writes it in a WAV file
    fn reference(mode: &str, path: &Path) -> Vec<[f32; 2]> {
        let mut engine = engine(mode);
        engine.load_song_metadata_from_path(path).unwrap();
        engine
            .sample_reader(File::open(path).unwrap())
            .map(|s| s.unwrap())
            .map(|s| [s.left, s.right])
            .collect()
    }

    /// Read a source without ever being faster than the composer
    pub(crate) struct Patient(pub(crate) PlayerSource);

    impl Iterator for Patient {
        type Item = f32;

        fn next(&mut self) -> Option<f32> {
            if self.0.right.is_none() && self.0.block.len() == 0 {
                self.0.silence = 0;
                loop {
                    let s = lock(&self.0.shared);
                    if s.paused || s.composed || s.outcome.is_some() || !s.blocks.is_empty() {
                        break;
                    }
                    drop(s);
                    std::thread::sleep(Duration::from_micros(100));
                }
            }
            self.0.next()
        }
    }

    impl Source for Patient {
        fn current_frame_len(&self) -> Option<usize> {
            self.0.current_frame_len()
        }
        fn channels(&self) -> u16 {
            self.0.channels()
        }
        fn sample_rate(&self) -> u32 {
            self.0.sample_rate()
        }
        fn total_duration(&self) -> Option<Duration> {
            None
        }
    }

    impl Patient {
        pub(crate) fn frames(&mut self, n: usize) -> Vec<[f32; 2]> {
            (0..n)
                .map(|_| [self.next().unwrap(), self.next().unwrap()])
                .collect()
        }
    }

    fn assert_close(a: &[[f32; 2]], b: &[[f32; 2]]) {
        assert_eq!(a.len(), b.len());
        for (i, (a, b)) in a.iter().zip(b).enumerate() {
            assert!(
                (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4,
                "sample {i}: {a:?} {b:?}"
            );
        }
    }

    #[test]
    fn plays_the_exact_song_then_ends() {
        let dir = TestDir::new();
        let path = dir.file("a.bin", 90);
        let expected = reference("koto", &path);
        let (mut player, source) = Player::detached(FULL);
        let mut source = Patient(source);
        player.play(engine("koto"), &path).unwrap();
        assert!(source.frames(expected.len()) == expected);
        source.frames(BLOCK);
        assert_eq!(player.take_outcome(), Some(Ok(())));
        assert!(source.0.by_ref().take(8 * BLOCK).all(|v| v.abs() < 1e-3));
        assert_eq!(player.take_outcome(), None, "ends only once");
        let (position, total) = player.progress();
        assert!(total.abs_diff(expected.len() as u64) < 5 && total - position < 5);
    }

    #[test]
    fn jumps_land_at_the_right_place() {
        let dir = TestDir::new();
        let path = dir.file("a.bin", 5000);
        let expected = reference("lofi", &path);
        let (mut player, source) = Player::detached(FULL);
        let mut source = Patient(source);
        player.play(engine("lofi"), &path).unwrap();
        // Whole blocks, as the rest of a block is played before jumping
        source.frames(4 * BLOCK);
        let fade = 1000;
        for seconds in [12.0, -5.0, 20.0, -5.0, -5.0, -100.0, 3.0] {
            player.seek_by(seconds);
            let at = player.progress().0 as usize;
            let heard = source.frames(12 * BLOCK);
            assert_close(&heard[fade..], &expected[at + fade..at + heard.len()]);
        }
        player.seek_by(1e6);
        source.frames(2 * BLOCK);
        assert_eq!(player.take_outcome(), Some(Ok(())));
    }

    #[test]
    fn pausing_loses_nothing_and_does_not_click() {
        let dir = TestDir::new();
        let path = dir.file("a.bin", 300);
        let expected = reference("chiptune", &path);
        let (mut player, source) = Player::detached(FULL);
        let mut source = Patient(source);
        player.play(engine("chiptune"), &path).unwrap();
        source.frames(100 * BLOCK);
        player.set_paused(true);
        let silence = source.frames(10 * BLOCK);
        assert!(silence[1000..].iter().all(|v| v[0].abs() < 1e-6));
        assert!(silence.windows(2).all(|w| (w[1][0] - w[0][0]).abs() < 0.05));
        assert_eq!(player.progress().0 as usize, 100 * BLOCK);
        player.set_paused(false);
        let at = 100 * BLOCK;
        let heard = source.frames(3000);
        assert_close(&heard[1000..], &expected[at + 1000..at + 3000]);
    }

    #[test]
    fn mute_applies_to_the_current_and_the_next_song() {
        let dir = TestDir::new();
        let path = dir.file("a.bin", 5000);
        let (mut player, source) = Player::detached(FULL);
        let mut source = Patient(source);
        player.play(engine("rock"), &path).unwrap();
        assert!(source.frames(44100).iter().any(|v| v[0].abs() > 0.05));

        let mut mix = FULL;
        for stem in [
            &mut mix.voice_output,
            &mut mix.square_output,
            &mut mix.triangle_output,
            &mut mix.noise_output,
            &mut mix.sfx_output,
        ] {
            stem.muted = true;
        }
        player.set_mix(mix);
        // Let the composed part and the echo go
        source.frames(8 * 44100);
        let quiet = |v: &[[f32; 2]]| v.iter().all(|v| v[0].abs() < 1e-3);
        assert!(quiet(&source.frames(44100)));
        // Also when jumping back to before the change
        player.seek_by(-9.0);
        source.frames(4 * 44100);
        assert!(quiet(&source.frames(44100)));
        player.play(engine("rap"), &path).unwrap();
        source.frames(BLOCK * 4);
        assert!(quiet(&source.frames(5 * 44100)));
    }

    #[test]
    fn a_hidden_solo_does_not_silence_the_song() {
        let mut mix = FULL;
        mix.sfx_output.solo = true;
        assert_eq!(audible_mix(mix, true).effective_square_volume(), 0.0);
        assert_eq!(audible_mix(mix, false).effective_square_volume(), 1.0);
    }

    #[test]
    fn converting_to_another_rate_adds_no_seam() {
        use rodio::{buffer::SamplesBuffer, source::UniformSourceIterator};
        let dir = TestDir::new();
        let path = dir.file("a.bin", 90);
        let whole = reference("chiptune", &path).concat();
        let n = whole.len();
        let (mut player, source) = Player::detached(FULL);
        player.play(engine("chiptune"), &path).unwrap();
        let live = UniformSourceIterator::<_, f32>::new(Patient(source), 2, 48000);
        // Same length limit as the buffer, which is otherwise converted 32768 samples at a time
        let once = UniformSourceIterator::<_, f32>::new(
            SamplesBuffer::new(2, 44100, &whole[..32768.min(n)]),
            2,
            48000,
        );
        let once: Vec<f32> = once.take(32000).collect();
        assert!(live.take(32000).eq(once));
    }

    #[test]
    fn refuses_what_cannot_be_played() {
        let dir = TestDir::new();
        let (mut player, _source) = Player::detached(FULL);
        let mut error = |path: &Path| player.play(engine("toy"), path).unwrap_err().to_string();
        assert!(error(&dir.file("empty", 0)).contains("empty"));
        assert!(error(dir.path()).contains("regular"));
        assert!(!error(&dir.path().join("missing")).is_empty());
    }
}
