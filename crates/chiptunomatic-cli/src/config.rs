use std::path::{Path, PathBuf};

use chiptunomatic::StemOutput;
use serde::Deserialize;

const DEFAULT_CONFIG: &str = "\
# chiptunomatic configuration
# https://github.com/Nauja/chiptunomatic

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

# Per-stem settings (volume, muted, solo)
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
";

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct StemConfig {
    pub volume: Option<f32>,
    pub muted: Option<bool>,
    pub solo: Option<bool>,
}

impl From<StemConfig> for StemOutput {
    fn from(config: StemConfig) -> Self {
        Self {
            volume: config.volume.unwrap_or(1.0),
            muted: config.muted.unwrap_or(false),
            solo: config.solo.unwrap_or(false),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Config {
    pub modes: Option<Vec<String>>,
    pub mode: Option<String>,
    pub autoplay: Option<bool>,
    pub volume: Option<f32>,
    pub muted: Option<bool>,
    pub voice: StemConfig,
    pub square: StemConfig,
    pub triangle: StemConfig,
    pub noise: StemConfig,
    pub sfx: StemConfig,
}

impl Config {
    fn config_path() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "chiptunomatic")
            .map(|dirs| dirs.config_local_dir().join("config.yml"))
    }

    /// Write the default config file if it does not already exist.
    pub fn create_default_if_missing() {
        let Some(path) = Self::config_path() else {
            return;
        };
        if path.exists() {
            return;
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&path, DEFAULT_CONFIG);
    }

    /// Load from the well-known default path. Only a missing file gives the defaults: ignoring a
    /// mistake would silently drop all the other settings.
    pub fn load() -> anyhow::Result<Self> {
        match Self::config_path() {
            Some(path) if path.exists() => Self::load_from(&path),
            _ => Ok(Config::default()),
        }
    }

    /// Load from an explicit path, returning an error if the file cannot be read or parsed.
    pub fn load_from(path: &Path) -> anyhow::Result<Self> {
        let content = std::fs::read_to_string(path)
            .map_err(|e| anyhow::anyhow!("cannot read config '{}': {e}", path.display()))?;
        Self::parse(&content)
            .map_err(|e| anyhow::anyhow!("cannot parse config '{}': {e}", path.display()))
    }

    /// The default file only has comments, which is not a mistake
    fn parse(content: &str) -> Result<Self, serde_yaml::Error> {
        Ok(serde_yaml::from_str::<Option<Self>>(content)?.unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_file_is_valid_and_lists_every_mode() {
        let config = Config::parse(DEFAULT_CONFIG).unwrap();
        assert!(config.modes.is_none() && config.volume.is_none());

        let uncommented: String = DEFAULT_CONFIG
            .lines()
            .skip_while(|l| *l != "#modes:")
            .filter(|l| !l.starts_with("# ") || l.starts_with("#  -"))
            .map(|l| format!("{}\n", l.trim_start_matches('#')))
            .collect();
        let config = Config::parse(&uncommented).unwrap();
        let engine = chiptunomatic::Chiptunomatic::default().with_default_plugins();
        assert_eq!(config.modes.unwrap(), engine.modes_string());
        assert_eq!(config.volume, Some(0.25));
    }

    #[test]
    fn mistakes_are_reported() {
        assert!(Config::parse("volume: [oops").is_err());
        assert!(Config::parse("volume: loud").is_err());
        assert_eq!(Config::parse("").unwrap().volume, None);
    }
}
