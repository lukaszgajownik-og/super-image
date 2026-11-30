//! The random generator of section 11 of the DSL spec, written from the
//! spec text: SplitMix64 seeding, xoshiro256**, streams, `uniform` by
//! rejection and the bottom-up Fisher–Yates shuffle.

use std::collections::VecDeque;

const GOLDEN_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;

/// The finalizer of SplitMix64 (section 11.1).
#[must_use]
pub fn mix64(z: u64) -> u64 {
    let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// SplitMix64: a generator whose whole state is one word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// A generator started from `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// The next output.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(GOLDEN_GAMMA);
        mix64(self.state)
    }
}

/// xoshiro256** with the stream seeding of section 11.2.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Rng {
    s: [u64; 4],
}

impl Rng {
    /// Stream `stream` of master seed `seed`. Stream 0 is the rules stream,
    /// stream 1 is used by the drivers of section 5.2 of the contract.
    #[must_use]
    pub fn stream(seed: u64, stream: u64) -> Self {
        let mut sm = SplitMix64::new(seed ^ mix64(stream));
        let s0 = sm.next_u64();
        let s1 = sm.next_u64();
        let s2 = sm.next_u64();
        let s3 = sm.next_u64();
        Self {
            s: [s0, s1, s2, s3],
        }
    }

    /// The rules stream (stream 0) of `seed`.
    #[must_use]
    pub fn rules(seed: u64) -> Self {
        Self::stream(seed, 0)
    }

    /// The four state words.
    #[must_use]
    pub fn state(&self) -> [u64; 4] {
        self.s
    }

    /// The next 64-bit output.
    pub fn next_u64(&mut self) -> u64 {
        let [s0, s1, s2, s3] = self.s;
        let result = s1.wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = s1 << 17;
        let s2 = s2 ^ s0;
        let s3 = s3 ^ s1;
        let s1 = s1 ^ s2;
        let s0 = s0 ^ s3;
        let s2 = s2 ^ t;
        let s3 = s3.rotate_left(45);
        self.s = [s0, s1, s2, s3];
        result
    }

    /// A uniform integer in `0..k`, without bias (section 11.3). `k` must
    /// be at least 1; `uniform(0)` returns 0 without drawing (the rules
    /// never ask for it).
    pub fn uniform(&mut self, k: u64) -> u64 {
        if k == 0 {
            return 0;
        }
        let threshold = k.wrapping_neg() % k;
        loop {
            let x = self.next_u64();
            if x >= threshold {
                return x % k;
            }
        }
    }

    /// Fisher–Yates from the bottom up (section 11.4). Position 0 (the
    /// front of the deque) is the top of the zone.
    pub fn shuffle<T>(&mut self, items: &mut VecDeque<T>) {
        let n = items.len();
        for i in (1..n).rev() {
            let bound = u64::try_from(i).map_or(u64::MAX, |v| v.wrapping_add(1));
            let j = usize::try_from(self.uniform(bound)).unwrap_or(i);
            items.swap(i, j);
        }
    }
}
