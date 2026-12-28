use alloc::vec::Vec;
use getset::{Getters, MutGetters, Setters, WithSetters};

use crate::{plugin::StemMask, StemsSample};

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub stems: StemsSample,
    /// Mono mix, the average of `left` and `right`.
    pub value: f32,
    pub left: f32,
    pub right: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MasterOutput {
    pub volume: f32,
    pub muted: bool,
}

impl Default for MasterOutput {
    fn default() -> Self {
        Self {
            volume: 1.0,
            muted: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StemOutput {
    pub volume: f32,
    pub muted: bool,
    pub solo: bool,
}

impl Default for StemOutput {
    fn default() -> Self {
        Self {
            volume: 1.0,
            muted: false,
            solo: false,
        }
    }
}

/// Configure the volumes
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct MixerConfig {
    pub master_output: MasterOutput,
    pub voice_output: StemOutput,
    pub square_output: StemOutput,
    pub triangle_output: StemOutput,
    pub noise_output: StemOutput,
    pub sfx_output: StemOutput,
}

impl MixerConfig {
    /// Return if any solo is true for any stem
    pub fn any_solo(&self) -> bool {
        self.voice_output.solo
            || self.square_output.solo
            || self.triangle_output.solo
            || self.noise_output.solo
            || self.sfx_output.solo
    }

    pub fn effective_master_volume(&self) -> f32 {
        if self.master_output.muted {
            0.0
        } else {
            self.master_output.volume
        }
    }

    pub fn effective_voice_volume(&self) -> f32 {
        if self.voice_output.muted || (self.any_solo() && !self.voice_output.solo) {
            0.0
        } else {
            self.voice_output.volume
        }
    }

    pub fn effective_square_volume(&self) -> f32 {
        if self.square_output.muted || (self.any_solo() && !self.square_output.solo) {
            0.0
        } else {
            self.square_output.volume
        }
    }

    pub fn effective_triangle_volume(&self) -> f32 {
        if self.triangle_output.muted || (self.any_solo() && !self.triangle_output.solo) {
            0.0
        } else {
            self.triangle_output.volume
        }
    }

    pub fn effective_noise_volume(&self) -> f32 {
        if self.noise_output.muted || (self.any_solo() && !self.noise_output.solo) {
            0.0
        } else {
            self.noise_output.volume
        }
    }

    pub fn effective_sfx_volume(&self) -> f32 {
        if self.sfx_output.muted || (self.any_solo() && !self.sfx_output.solo) {
            0.0
        } else {
            self.sfx_output.volume
        }
    }
}

/// Apply the volumes to the stems and mix them.
#[derive(Default, Debug, Clone, Copy, PartialEq, Getters, MutGetters, Setters, WithSetters)]
pub struct Mixer {
    #[getset(get = "pub", get_mut = "pub", set = "pub", set_with = "pub")]
    config: MixerConfig,
}

impl Mixer {
    /// Apply the volume of each stem, silencing the ones that are masked out
    pub fn apply(&self, mut sample: StemsSample, mask: &StemMask) -> StemsSample {
        let volume = |audible: bool, volume: f32| if audible { volume } else { 0.0 };
        sample.voice.value *= volume(mask.voice, self.config.effective_voice_volume());
        sample.square.value *= volume(mask.square, self.config.effective_square_volume());
        sample.triangle.value *= volume(mask.triangle, self.config.effective_triangle_volume());
        sample.noise *= volume(mask.noise, self.config.effective_noise_volume());
        sample.sfx.value *= volume(mask.sfx, self.config.effective_sfx_volume());
        sample
    }

    /// Mix one sample without any effect
    pub fn mix_sample(&self, sample: StemsSample, mask: &StemMask) -> Sample {
        let stems = self.apply(sample, mask);
        let mixed = stems.voice.value
            + stems.square.value
            + stems.triangle.value
            + stems.noise
            + stems.sfx.value;
        let value = limit(mixed) * self.config.effective_master_volume();
        Sample {
            stems,
            value,
            left: value,
            right: value,
        }
    }

    // Mix multiple samples
    pub fn mix_samples(&self, samples: &[StemsSample], mask: &StemMask) -> Vec<Sample> {
        samples.iter().map(|s| self.mix_sample(*s, mask)).collect()
    }
}

/// Soft limiter: transparent up to `KNEE`, then bends smoothly and never reaches `CEILING`.
///
/// It only depends on the current sample, so the volume of a song does not change with what was
/// played before.
pub(crate) fn limit(x: f32) -> f32 {
    const KNEE: f32 = 0.6;
    const CEILING: f32 = 0.97;
    let over = x.abs() - KNEE;
    if over <= 0.0 {
        return x;
    }
    let room = CEILING - KNEE;
    (KNEE + room * over / (over + room)).copysign(x)
}

impl Sample {
    /// Left and right channels as 16-bit PCM
    pub fn to_pcm16(&self) -> [i16; 2] {
        [self.left, self.right].map(|v| (v * 32767.0).clamp(-32768.0, 32767.0) as i16)
    }
}
