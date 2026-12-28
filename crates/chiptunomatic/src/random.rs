use core::fmt::Debug;

use dyn_clone::DynClone;

/// Hide the generic Rng object
pub trait Random: Debug + DynClone + Send {
    fn set_seed(&mut self, seed: u64);
    fn next_float(&mut self) -> f32;
}

dyn_clone::clone_trait_object!(Random);

/// Scramble a 64-bit value (SplitMix64).
pub(crate) fn mix64(value: u64) -> u64 {
    let z = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Default generator. Unlike `StdRandom`, its output is fixed by this crate, so a file keeps
/// the same song whatever the platform or the version of the `rand` crate.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeededRandom {
    state: u64,
}

impl Random for SeededRandom {
    fn set_seed(&mut self, seed: u64) {
        self.state = seed;
    }

    fn next_float(&mut self) -> f32 {
        self.state = self.state.wrapping_add(1);
        (mix64(self.state) >> 40) as f32 / (1u32 << 24) as f32
    }
}

/// Always return 1.0 so the randomness is disabled
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoRandom {}

impl Random for NoRandom {
    fn set_seed(&mut self, _seed: u64) {}

    fn next_float(&mut self) -> f32 {
        1.0
    }
}

#[cfg(feature = "std")]
mod std {
    use rand::{rngs::StdRng, Rng, SeedableRng};

    use crate::random::Random;

    /// Random implementation using StdRng
    #[derive(Debug, Clone)]
    pub struct StdRandom {
        rng: StdRng,
    }

    impl Random for StdRandom {
        fn set_seed(&mut self, seed: u64) {
            self.rng = StdRng::seed_from_u64(seed);
        }

        fn next_float(&mut self) -> f32 {
            self.rng.gen::<f32>()
        }
    }

    impl StdRandom {
        pub fn new() -> Self {
            Self {
                rng: StdRng::from_entropy(),
            }
        }

        pub fn with_seed(self, seed: u64) -> Self {
            Self {
                rng: StdRng::seed_from_u64(seed),
            }
        }
    }
}

#[cfg(feature = "std")]
pub use std::*;
