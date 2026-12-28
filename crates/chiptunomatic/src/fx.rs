//! Stereo image, echo and reverb applied to the mix.

use alloc::vec::Vec;

use crate::{
    mix::limit,
    plugin::{Space, Tape},
    Sample, StemsSample,
};

/// Position of each stem from -1 (left) to 1 (right). Low frequencies stay in the middle.
const PAN_SQUARE: f32 = -0.22;
const PAN_VOICE: f32 = 0.22;
const PAN_NOISE: f32 = 0.1;
const PAN_SFX: f32 = 0.35;

/// Reverb delays of the left channel in seconds; the right ones are slightly longer.
const COMBS: [f64; 4] = [0.0297, 0.0371, 0.0411, 0.0437];
const ALL_PASSES: [f64; 2] = [0.0050, 0.0017];
const STEREO_SPREAD: f64 = 0.0007;

#[derive(Default, Debug, Clone)]
struct Delay {
    line: Vec<f32>,
    pos: usize,
    damped: f32,
}

impl Delay {
    fn new(seconds: f64, sample_rate: u32) -> Self {
        let len = ((seconds * f64::from(sample_rate)) as usize).max(1);
        Self {
            line: alloc::vec![0.0; len],
            ..Default::default()
        }
    }

    fn read(&self) -> f32 {
        self.line[self.pos]
    }

    fn write(&mut self, value: f32) {
        self.line[self.pos] = value;
        self.pos = (self.pos + 1) % self.line.len();
    }

    /// Delay with a feedback losing its high frequencies, like sound bouncing off walls
    fn comb(&mut self, input: f32, feedback: f32) -> f32 {
        let out = self.read();
        self.damped = out * 0.65 + self.damped * 0.35;
        self.write(input + self.damped * feedback);
        out
    }

    fn all_pass(&mut self, input: f32) -> f32 {
        let delayed = self.read();
        let out = delayed - 0.5 * input;
        self.write(input + 0.5 * out);
        out
    }
}

/// Remove the frequencies too low to be heard, which only waste headroom
#[derive(Default, Debug, Clone, Copy)]
struct DcBlock {
    x: f32,
    y: f32,
}

impl DcBlock {
    fn process(&mut self, x: f32) -> f32 {
        self.y = x - self.x + 0.9975 * self.y;
        self.x = x;
        self.y
    }
}

#[derive(Default, Debug, Clone)]
struct Channel {
    echo: Delay,
    combs: Vec<Delay>,
    all_passes: Vec<Delay>,
    dc: DcBlock,
}

impl Channel {
    fn new(echo: f64, spread: f64, sample_rate: u32) -> Self {
        let delays = |times: &[f64]| {
            times
                .iter()
                .map(|t| Delay::new(t + spread, sample_rate))
                .collect()
        };
        Self {
            echo: Delay::new(echo, sample_rate),
            combs: delays(&COMBS),
            all_passes: delays(&ALL_PASSES),
            dc: Default::default(),
        }
    }

    fn reverb(&mut self, input: f32) -> f32 {
        let sum: f32 = self.combs.iter_mut().map(|c| c.comb(input, 0.78)).sum();
        self.all_passes
            .iter_mut()
            .fold(sum * 0.25, |s, a| a.all_pass(s))
    }
}

/// Wear of a tape machine: unsteady speed, dull highs, saturation, and the kick pushing the
/// music down
#[derive(Default, Debug, Clone)]
struct TapeState {
    lines: [Vec<f32>; 2],
    tone: [[f32; 2]; 2],
    pos: usize,
    time: f64,
    kick: f32,
    duck: f32,
}

impl TapeState {
    const WOW_HZ: f64 = 0.55;
    const FLUTTER_HZ: f64 = 6.3;

    /// Follow the kick and return the gain of the other stems
    fn duck(&mut self, drums: f32, amount: f32, sample_rate: f64) -> f32 {
        let low = one_pole(120.0, sample_rate);
        let release = one_pole(1.2, sample_rate);
        self.kick += (drums - self.kick) * low;
        self.duck = self.kick.abs().max(self.duck * (1.0 - release));
        1.0 - amount * (self.duck * 5.0).min(1.0)
    }

    fn process(&mut self, mix: [f32; 2], tape: &Tape, sample_rate: f64) -> [f32; 2] {
        // Reading a delay line at a moving position changes the pitch by its speed
        let tau = 2.0 * core::f64::consts::PI;
        let depth = |drift: f64, hz: f64| drift / (tau * hz) * sample_rate;
        let (wow, flutter) = (
            depth(tape.wow, Self::WOW_HZ),
            depth(tape.flutter, Self::FLUTTER_HZ),
        );
        let len = (2.0 * (wow + flutter)) as usize + 4;
        let delay = 1.0
            + wow * (1.0 + (tau * Self::WOW_HZ * self.time).sin())
            + flutter * (1.0 + (tau * Self::FLUTTER_HZ * self.time).sin());
        let (whole, fraction) = (delay as usize, delay.fract() as f32);
        self.time += 1.0 / sample_rate;

        let smooth = one_pole(tape.cutoff, sample_rate);
        let mut out = [0.0; 2];
        for (channel, line) in self.lines.iter_mut().enumerate() {
            line.resize(len, 0.0);
            line[self.pos] = (mix[channel] * tape.drive).tanh() / tape.drive;
            let near = line[(self.pos + len - whole) % len];
            let far = line[(self.pos + len - whole - 1) % len];
            let mut value = near + (far - near) * fraction;
            for state in &mut self.tone[channel] {
                *state += (value - *state) * smooth;
                value = *state;
            }
            out[channel] = value;
        }
        self.pos = (self.pos + 1) % len;
        out
    }
}

/// Coefficient of a one-pole low-pass filter
fn one_pole(cutoff: f64, sample_rate: f64) -> f32 {
    (1.0 - (-2.0 * core::f64::consts::PI * cutoff / sample_rate).exp()) as f32
}

/// State of the effects of a song. The buffers are allocated by the first sample.
#[derive(Default, Debug, Clone)]
pub(crate) struct Fx {
    channels: Option<[Channel; 2]>,
    tape: TapeState,
}

impl Fx {
    pub(crate) fn process(
        &mut self,
        stems: StemsSample,
        space: Space,
        tape: Option<Tape>,
        volume: f32,
        sixteenth: f64,
        sample_rate: u32,
    ) -> Sample {
        // Echo on the dotted eighth, so that repeats fall between the notes
        let [left, right] = self.channels.get_or_insert_with(|| {
            [
                Channel::new(3.0 * sixteenth, 0.0, sample_rate),
                Channel::new(3.0 * sixteenth, STEREO_SPREAD, sample_rate),
            ]
        });

        let (square, voice, sfx) = (stems.square.value, stems.voice.value, stems.sfx.value);
        let melodic = square + voice + 0.5 * sfx;

        // The repeats alternate between both sides
        let (echo_l, echo_r) = (left.echo.read(), right.echo.read());
        left.echo.write(melodic * space.echo + echo_r * 0.4);
        right.echo.write(echo_l * 0.7);

        let send = (melodic + 0.35 * stems.noise + 0.4 * (echo_l + echo_r)) * space.reverb;
        let duck = tape.map_or(1.0, |t| {
            self.tape.duck(stems.noise, t.duck, f64::from(sample_rate))
        });
        // Tape noise comes from the middle
        let pan_sfx = if tape.is_some() { 0.0 } else { PAN_SFX };
        let drums = |side: f32| stems.noise * (1.0 + side * PAN_NOISE);
        let mix = |channel: &mut Channel, side: f32, echo: f32| {
            let dry = stems.triangle.value
                + square * (1.0 + side * PAN_SQUARE)
                + voice * (1.0 + side * PAN_VOICE)
                + stems.noise * (1.0 + side * PAN_NOISE)
                + sfx * (1.0 + side * pan_sfx);
            let wet = echo + channel.reverb(send);
            // With a tape, the drums are kept apart until the rest is ducked
            channel.dc.process(match tape {
                Some(_) => (dry + wet - drums(side)) * duck + drums(side),
                None => dry + wet,
            })
        };
        let mixed = [mix(left, -1.0, echo_l), mix(right, 1.0, echo_r)];
        let [l, r] = match &tape {
            Some(tape) => self.tape.process(mixed, tape, f64::from(sample_rate)),
            None => mixed,
        }
        .map(|v| limit(v) * volume);

        Sample {
            stems,
            value: (l + r) * 0.5,
            left: l,
            right: r,
        }
    }
}
