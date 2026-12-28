//! Interactive player: runs [`App`] in the terminal.

use std::path::Path;
use std::time::Duration;

use anyhow::{Context as _, Result};
use chiptunomatic::Chiptunomatic;
use crossterm::event;

use crate::app::App;
use crate::player::Player;
use crate::ui;

/// Gives the terminal back however the player ends; `ratatui` does it for a panic
struct Restore;

impl Drop for Restore {
    fn drop(&mut self) {
        ratatui::restore();
    }
}

pub fn run(engine: Chiptunomatic, initial_file: Option<&Path>, autoplay: bool) -> Result<()> {
    // Everything that can fail comes before taking over the terminal
    let player = Player::new(*engine.mixer().config())?;
    let save_dir = std::env::current_dir().context("cannot find the current folder")?;
    let mut app = App::new(engine, player, initial_file, autoplay, save_dir)?;

    let result = run_app(&mut app);

    if app.is_saving() {
        eprintln!("Finishing the WAV file…");
        if let Some(saved) = app.finish_saving() {
            println!("Saved {}", saved.context("cannot save")?.display());
        }
    }
    result
}

fn run_app(app: &mut App) -> Result<()> {
    let _restore = Restore;
    let mut terminal = ratatui::try_init().context("cannot use this terminal")?;
    loop {
        app.update();
        terminal.draw(|f| ui::draw(f, app))?;
        if event::poll(Duration::from_millis(1000 / 60))? {
            // Take all that is waiting, to keep up with a key held down
            loop {
                if app.handle(&event::read()?) {
                    return Ok(());
                }
                if !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
    }
}
