//! State of the interactive player and what the keys do.

use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

use anyhow::{Context as _, Result};
use chiptunomatic::{Chiptunomatic, MixerConfig, SongMetadata, StemOutput};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::widgets::ListState;
use ratatui_explorer::{FileExplorer, FileExplorerBuilder};

use crate::player::{audible_mix, load_metadata, Player};

const SEEK_SECONDS: f64 = 5.0;
const VOLUME_STEP: f32 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stem {
    Voice,
    Square,
    Triangle,
    Noise,
    Sfx,
}

impl Stem {
    /// In the order they are on screen
    const ALL: [Self; 5] = [
        Self::Square,
        Self::Voice,
        Self::Sfx,
        Self::Triangle,
        Self::Noise,
    ];

    pub(crate) fn output(self, mix: &MixerConfig) -> &StemOutput {
        match self {
            Self::Voice => &mix.voice_output,
            Self::Square => &mix.square_output,
            Self::Triangle => &mix.triangle_output,
            Self::Noise => &mix.noise_output,
            Self::Sfx => &mix.sfx_output,
        }
    }

    fn output_mut(self, mix: &mut MixerConfig) -> &mut StemOutput {
        match self {
            Self::Voice => &mut mix.voice_output,
            Self::Square => &mut mix.square_output,
            Self::Triangle => &mut mix.triangle_output,
            Self::Noise => &mut mix.noise_output,
            Self::Sfx => &mut mix.sfx_output,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Button {
    Mute(Stem),
    Solo(Stem),
}

pub(crate) struct Song {
    pub(crate) path: PathBuf,
    pub(crate) metadata: SongMetadata,
    /// Files of its folder when it was started, in the order of the browser
    folder: Vec<PathBuf>,
    pub(crate) over: bool,
}

/// File under the cursor
pub(crate) struct Selected {
    path: PathBuf,
    pub(crate) name: String,
    /// `None` for a folder
    pub(crate) metadata: Option<Result<SongMetadata, String>>,
}

pub(crate) struct App {
    pub(crate) engine: Chiptunomatic,
    pub(crate) player: Player,
    pub(crate) explorer: FileExplorer,
    pub(crate) list: ListState,
    pub(crate) song: Option<Song>,
    pub(crate) selected: Option<Selected>,
    pub(crate) focus: Option<Button>,
    pub(crate) autoplay: bool,
    pub(crate) help: bool,
    pub(crate) message: String,
    save_dir: PathBuf,
    saving: Option<JoinHandle<Result<PathBuf>>>,
}

impl App {
    pub(crate) fn new(
        engine: Chiptunomatic,
        player: Player,
        initial_file: Option<&Path>,
        autoplay: bool,
        save_dir: PathBuf,
    ) -> Result<Self> {
        let builder = FileExplorerBuilder::default();
        let explorer = match initial_file {
            // The browser needs the folder, which a bare file name does not have
            Some(path) => builder.working_file(std::path::absolute(path)?),
            None => builder,
        }
        .build()
        .context("cannot open the folder")?;

        let mut app = Self {
            engine,
            player,
            explorer,
            list: ListState::default(),
            song: None,
            selected: None,
            focus: None,
            autoplay,
            help: false,
            message: "Press Enter on a file to play it.".to_string(),
            save_dir,
            saving: None,
        };
        if initial_file.is_some() && !app.explorer.current().is_dir {
            app.play_selected();
        }
        Ok(app)
    }

    /// Song that is playing or paused
    pub(crate) fn active_song(&self) -> Option<&Song> {
        self.song.as_ref().filter(|s| !s.over)
    }

    /// Follow what happened since the last call
    pub(crate) fn update(&mut self) {
        if let Some(outcome) = self.player.take_outcome() {
            if let Some(song) = &mut self.song {
                song.over = true;
            }
            match outcome {
                Ok(()) if self.autoplay => self.play_next(1),
                Ok(()) => self.message = "Playback finished.".to_string(),
                Err(e) => self.message = format!("Playback stopped: {e}"),
            }
        }

        if self.saving.as_ref().is_some_and(|s| s.is_finished()) {
            if let Some(result) = self.finish_saving() {
                self.message = match result {
                    Ok(path) => format!("Saved {}", path.display()),
                    Err(e) => format!("Cannot save: {e:#}"),
                };
            }
        }

        let file = self.explorer.current();
        if self.selected.as_ref().is_none_or(|s| s.path != file.path) {
            self.selected = Some(Selected {
                path: file.path.clone(),
                name: file.name.clone(),
                metadata: (!file.is_dir).then(|| {
                    load_metadata(&mut self.engine.clone(), &file.path)
                        .map_err(|e| format!("{e:#}"))
                }),
            });
        }
    }

    /// Wait for the file being saved, if any
    pub(crate) fn finish_saving(&mut self) -> Option<Result<PathBuf>> {
        let thread = self.saving.take()?;
        Some(
            thread
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("unexpected failure"))),
        )
    }

    pub(crate) fn is_saving(&self) -> bool {
        self.saving.is_some()
    }

    /// Returns true to quit
    pub(crate) fn handle(&mut self, event: &Event) -> bool {
        let Event::Key(key) = event else { return false };
        if key.kind == KeyEventKind::Release {
            return false;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return true;
        }
        if self.help {
            self.help = false;
            return false;
        }
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            || !self.handle_key(key)
        {
            if matches!(key.code, KeyCode::Char('q') | KeyCode::Esc) {
                return true;
            }
            if let Err(e) = self.explorer.handle(event) {
                self.message = format!("Cannot open: {e}");
            }
        }
        false
    }

    /// Returns false for the keys that are not for the player
    fn handle_key(&mut self, key: &KeyEvent) -> bool {
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc if self.focus.is_some() => self.focus = None,
            KeyCode::Tab => self.move_focus(1),
            KeyCode::BackTab => self.move_focus(-1),
            KeyCode::Char(' ') => match self.focus {
                Some(button) => self.press(button),
                None => self.toggle_pause(),
            },
            KeyCode::Enter if !self.explorer.current().is_dir => {
                let path = &self.explorer.current().path;
                if self.active_song().is_some_and(|s| s.path == *path) {
                    self.toggle_pause();
                } else {
                    self.play_selected();
                }
            }
            KeyCode::Char('n') => self.play_next(1),
            KeyCode::Char('p') => self.play_next(-1),
            KeyCode::Char(',') => self.seek(-SEEK_SECONDS),
            KeyCode::Char('.') => self.seek(SEEK_SECONDS),
            KeyCode::Char('+' | '=') => self.change_volume(VOLUME_STEP),
            KeyCode::Char('-') => self.change_volume(-VOLUME_STEP),
            KeyCode::Char('0') => {
                let mut mix = *self.player.mix();
                mix.master_output.muted = !mix.master_output.muted;
                self.player.set_mix(mix);
            }
            KeyCode::Char('m') => self.change_mode(1),
            KeyCode::Char('M') => self.change_mode(-1),
            KeyCode::Char('a') => self.autoplay = !self.autoplay,
            KeyCode::Char('w') => self.save(),
            KeyCode::Char('?') => self.help = true,
            _ => return false,
        }
        true
    }

    fn play(&mut self, path: PathBuf, folder: Vec<PathBuf>) -> Result<()> {
        let metadata = self.player.play(self.engine.clone(), &path)?;
        self.message.clear();
        self.song = Some(Song {
            path,
            metadata,
            folder,
            over: false,
        });
        Ok(())
    }

    fn play_selected(&mut self) {
        let path = self.explorer.current().path.clone();
        self.play_or_explain(path, self.folder());
    }

    fn play_or_explain(&mut self, path: PathBuf, folder: Vec<PathBuf>) {
        let name = file_name(&path);
        if let Err(e) = self.play(path, folder) {
            self.message = format!("Cannot play {name}: {e:#}");
        }
    }

    /// Files listed by the browser
    fn folder(&self) -> Vec<PathBuf> {
        let files = self.explorer.files().iter();
        files
            .filter(|f| !f.is_dir)
            .map(|f| f.path.clone())
            .collect()
    }

    /// Play the file after or before the current song, wherever the cursor is
    fn play_next(&mut self, step: isize) {
        let cursor = self.explorer.current().path.clone();
        let (folder, from) = match &self.song {
            Some(song) => (song.folder.clone(), song.path.clone()),
            None => (self.folder(), cursor.clone()),
        };
        let count = folder.len() as isize;
        let start = match folder.iter().position(|p| *p == from) {
            Some(index) => index as isize,
            // The cursor is on a folder, above the files
            None if step > 0 => -1,
            None => 0,
        };
        for i in 1..=count {
            let path = folder[(start + step * i).rem_euclid(count) as usize].clone();
            // Skip the files that cannot be played
            if self.play(path.clone(), folder.clone()).is_ok() {
                if cursor == from {
                    let files = self.explorer.files();
                    if let Some(index) = files.iter().position(|f| f.path == path) {
                        self.explorer.set_selected_idx(index);
                    }
                }
                return;
            }
        }
        self.message = "No file to play in this folder.".to_string();
    }

    fn toggle_pause(&mut self) {
        match &self.song {
            Some(song) if song.over => {
                self.play_or_explain(song.path.clone(), song.folder.clone());
            }
            Some(_) => {
                let paused = !self.player.is_paused();
                self.player.set_paused(paused);
                self.message.clear();
            }
            None if !self.explorer.current().is_dir => self.play_selected(),
            None => {}
        }
    }

    fn seek(&mut self, seconds: f64) {
        if self.active_song().is_some() {
            self.player.seek_by(seconds);
        }
    }

    fn change_volume(&mut self, change: f32) {
        let mut mix = *self.player.mix();
        let steps = ((mix.master_output.volume + change) / VOLUME_STEP).round();
        mix.master_output.volume = (steps * VOLUME_STEP).clamp(0.0, 1.0);
        mix.master_output.muted = false;
        self.player.set_mix(mix);
    }

    fn change_mode(&mut self, step: isize) {
        let modes = self.engine.modes_string();
        let index = modes.iter().position(|m| m == self.engine.mode());
        let index = index.unwrap_or(0) as isize + step;
        let mode = &modes[index.rem_euclid(modes.len() as isize) as usize];
        if self.engine.set_mode(mode).is_err() {
            return;
        }
        // The button may be gone
        if matches!(self.focus, Some(Button::Mute(s) | Button::Solo(s)) if !self.shows(s)) {
            self.focus = None;
        }
        self.selected = None;
        if let Some(song) = self.active_song() {
            self.play_or_explain(song.path.clone(), song.folder.clone());
        }
    }

    pub(crate) fn shows(&self, stem: Stem) -> bool {
        stem != Stem::Sfx || self.engine.has_sfx()
    }

    fn move_focus(&mut self, step: isize) {
        let stems = Stem::ALL.into_iter().filter(|s| self.shows(*s));
        let buttons: Vec<Button> = stems
            .flat_map(|s| [Button::Mute(s), Button::Solo(s)])
            .collect();
        let index = match self.focus {
            Some(focus) => buttons.iter().position(|b| *b == focus).unwrap_or(0) as isize + step,
            None => step.min(0),
        };
        self.focus = Some(buttons[index.rem_euclid(buttons.len() as isize) as usize]);
    }

    fn press(&mut self, button: Button) {
        let mut mix = *self.player.mix();
        let on = match button {
            Button::Mute(stem) => &mut stem.output_mut(&mut mix).muted,
            Button::Solo(stem) => &mut stem.output_mut(&mut mix).solo,
        };
        *on = !*on;
        self.player.set_mix(mix);
    }

    /// Save the current song, or else the selected file, with the current instruments
    fn save(&mut self) {
        if self.saving.is_some() {
            self.message = "Already saving a song, try again in a moment.".to_string();
            return;
        }
        let path = match (&self.song, self.explorer.current()) {
            (Some(song), _) => song.path.clone(),
            (None, file) if !file.is_dir => file.path.clone(),
            _ => {
                self.message = "Select a file to save first.".to_string();
                return;
            }
        };
        let mut engine = self.engine.clone();
        let mut mix = audible_mix(*self.player.mix(), engine.has_sfx());
        // The volume is for listening, a file is always at full volume
        mix.master_output = Default::default();
        engine.mixer_mut().set_config(mix);

        let output = free_path(
            &self.save_dir,
            &format!("{}-{}", engine.mode(), file_name(&path)),
        );
        self.message = format!("Saving {}…", file_name(&output));
        self.saving = Some(std::thread::spawn(move || {
            load_metadata(&mut engine, &path)?;
            if let Err(e) = engine.file_to_wav(&path, &output) {
                // Do not leave half a song
                let _ = std::fs::remove_file(&output);
                return Err(e.into());
            }
            Ok(output)
        }));
    }
}

pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// Path of a new WAV file, numbered rather than replacing an existing one
fn free_path(dir: &Path, name: &str) -> PathBuf {
    let mut path = dir.join(format!("{name}.wav"));
    let mut number = 2;
    while path.exists() {
        path = dir.join(format!("{name}-{number}.wav"));
        number += 1;
    }
    path
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::player::{
        tests::{Patient, FULL},
        PlayerSource,
    };
    use crate::test_files::TestDir;

    pub(crate) fn app(dir: &TestDir, file: Option<&str>) -> (App, PlayerSource) {
        let (player, source) = Player::detached(FULL);
        let engine = Chiptunomatic::default().with_default_plugins();
        let path = dir.path().join(file.unwrap_or("."));
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).unwrap();
        let mut app = App::new(engine, player, file.map(|_| path.as_path()), false, out).unwrap();
        if file.is_none() {
            app.explorer.set_cwd(dir.path()).unwrap();
        }
        app.update();
        (app, source)
    }

    pub(crate) fn press(app: &mut App, keys: &str) -> bool {
        let mut quit = false;
        for c in keys.chars() {
            let code = match c {
                '\n' => KeyCode::Enter,
                '\t' => KeyCode::Tab,
                '\x1b' => KeyCode::Esc,
                c => KeyCode::Char(c),
            };
            quit = app.handle(&Event::Key(KeyEvent::new(code, KeyModifiers::NONE)));
            app.update();
        }
        quit
    }

    fn playing(app: &App) -> String {
        app.active_song()
            .map_or(String::new(), |s| file_name(&s.path))
    }

    fn cursor(app: &App) -> String {
        app.explorer.current().name.clone()
    }

    /// Four songs, with an empty file in the middle
    fn songs() -> TestDir {
        let dir = TestDir::new();
        for name in ["1", "2", "4", "5"] {
            dir.file(name, 30);
        }
        dir.file("3", 0);
        dir
    }

    #[test]
    fn next_and_previous_do_not_depend_on_the_cursor() {
        let dir = songs();
        let (mut app, _source) = app(&dir, Some("2"));
        assert_eq!((playing(&app), cursor(&app)), ("2".into(), "2".into()));
        press(&mut app, "n");
        assert_eq!((playing(&app), cursor(&app)), ("4".into(), "4".into()));
        press(&mut app, "kkk");
        assert_eq!(cursor(&app), "1");
        press(&mut app, "n");
        assert_eq!((playing(&app), cursor(&app)), ("5".into(), "1".into()));
        press(&mut app, "n");
        assert_eq!(playing(&app), "1");
        press(&mut app, "p");
        assert_eq!(playing(&app), "5");
        press(&mut app, "h");
        press(&mut app, "p");
        assert_eq!(playing(&app), "4", "still in the folder of the song");
    }

    #[test]
    fn autoplay_continues_after_the_song_not_the_cursor() {
        let dir = songs();
        let (mut app, source) = app(&dir, Some("2"));
        let mut source = Patient(source);
        press(&mut app, "akk");
        let (_, total) = app.player.progress();
        source.frames(total as usize + 1000);
        app.update();
        assert_eq!(playing(&app), "4");
        press(&mut app, "a");
        let (_, total) = app.player.progress();
        source.frames(total as usize + 1000);
        app.update();
        assert_eq!(playing(&app), "");
        press(&mut app, " ");
        assert_eq!(playing(&app), "4", "space plays it again");
    }

    #[test]
    fn pause_volume_and_mode() {
        let dir = songs();
        let (mut app, _source) = app(&dir, Some("2"));
        press(&mut app, "j ");
        assert!(app.player.is_paused());
        press(&mut app, "k\n");
        assert!(!app.player.is_paused(), "Enter on the song resumes it");

        press(&mut app, "--");
        assert!((app.player.mix().master_output.volume - 0.9).abs() < 1e-6);
        press(&mut app, "0");
        assert_eq!(app.player.mix().effective_master_volume(), 0.0);
        press(&mut app, "++++");
        assert_eq!(app.player.mix().effective_master_volume(), 1.0);

        let modes = app.engine.modes_string();
        press(&mut app, "M");
        assert_eq!(app.engine.mode(), modes[modes.len() - 1]);
        press(&mut app, "m");
        assert_eq!(app.engine.mode(), modes[0]);
        assert_eq!(playing(&app), "2");
    }

    #[test]
    fn focus_only_reaches_visible_buttons() {
        let dir = songs();
        let (mut app, _source) = app(&dir, Some("2"));
        for mode in app.engine.modes_string() {
            app.engine.set_mode(&mode).unwrap();
            app.focus = None;
            let count = if app.engine.has_sfx() { 10 } else { 8 };
            press(&mut app, "\t");
            let first = app.focus;
            for _ in 1..count {
                press(&mut app, "\t");
                assert_ne!(app.focus, first);
            }
            press(&mut app, "\t");
            assert_eq!(app.focus, first);
        }
        press(&mut app, " ");
        assert!(app.player.mix().square_output.muted);
        assert!(!press(&mut app, "q"), "leaves the buttons first");
        assert!(press(&mut app, "q"));
    }

    #[test]
    fn explains_what_cannot_be_played() {
        let dir = songs();
        let (mut app, _source) = app(&dir, Some("3"));
        assert!(app.message.contains("empty"), "{}", app.message);
        assert_eq!(playing(&app), "");
        press(&mut app, "j\n");
        assert_eq!(playing(&app), "4");
        assert_eq!(app.message, "");
    }

    #[test]
    fn saves_the_song_at_full_volume_without_replacing_a_file() {
        let dir = songs();
        let (mut app, _source) = app(&dir, Some("2"));
        let mut expected = Chiptunomatic::default().with_default_plugins();
        let reference = dir.path().join("reference.wav");
        expected
            .file_to_wav(dir.path().join("2"), &reference)
            .unwrap();
        let reference = std::fs::read(reference).unwrap();

        press(&mut app, "-----j");
        for name in ["chiptune-2.wav", "chiptune-2-2.wav"] {
            press(&mut app, "w");
            let path = app.finish_saving().unwrap().unwrap();
            assert_eq!(file_name(&path), name);
            assert!(std::fs::read(path).unwrap() == reference);
        }
    }
}
