//! The random generator of section 11 of the spec: xoshiro256** seeded with
//! SplitMix64, numbered streams of one master seed, unbiased uniform
//! integers by rejection, `roll` and the Fisher–Yates shuffle.
//!
//! Every operation is on `u64` with explicitly wrapping multiplication and
//! addition, as the spec defines them: these are technical values of the
//! generator, not rule values, so the checked arithmetic of section 8.2 does
//! not apply to them. The state is four words, so copying it is cheap (E-6).

/// The rules stream (section 11.2). The engine uses no other stream.
pub const RULES_STREAM: u64 = 0;

const GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;

/// The SplitMix64 finaliser of section 11.1.
pub const fn mix64(z: u64) -> u64 {
    let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// SplitMix64 (section 11.1), used only to seed xoshiro256**.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// A generator started from `seed`.
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// The next output.
    pub const fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(GOLDEN);
        mix64(self.state)
    }
}

/// xoshiro256** (Blackman and Vigna, 2018), the generator of section 11.1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rng {
    s: [u64; 4],
}

impl Rng {
    /// Stream `k` of master seed `seed` (section 11.2): the four state words
    /// are the first four SplitMix64 outputs from `seed xor mix64(k)`.
    pub const fn stream(seed: u64, k: u64) -> Self {
        let mut sm = SplitMix64::new(seed ^ mix64(k));
        let a = sm.next_u64();
        let b = sm.next_u64();
        let c = sm.next_u64();
        let d = sm.next_u64();
        Self { s: [a, b, c, d] }
    }

    /// The rules stream of `seed` (stream 0, section 11.2).
    pub const fn rules(seed: u64) -> Self {
        Self::stream(seed, RULES_STREAM)
    }

    /// A generator with the given state words, for a state read back from
    /// a saved game (US-108). `None` when all four words are zero, which
    /// xoshiro256** cannot use.
    pub const fn from_state(words: [u64; 4]) -> Option<Self> {
        if words[0] == 0 && words[1] == 0 && words[2] == 0 && words[3] == 0 {
            None
        } else {
            Some(Self { s: words })
        }
    }

    /// The four state words, part of the game state (section 10.1).
    pub const fn state(&self) -> [u64; 4] {
        self.s
    }

    /// The next 64-bit output (`xoshiro_next` of section 11.1).
    pub const fn next_u64(&mut self) -> u64 {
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

    /// A uniform integer from 0 to `k - 1` by rejection (section 11.3).
    /// `uniform(1)` still draws one number. `None` for `k == 0`, which has
    /// no value to return; nothing is drawn then.
    pub fn uniform(&mut self, k: u64) -> Option<u64> {
        let threshold = k.wrapping_neg().checked_rem(k)?;
        loop {
            let x = self.next_u64();
            if x >= threshold {
                return x.checked_rem(k);
            }
        }
    }

    /// `roll a to b` (sections 9.4 and 11.3): `a + uniform(b - a + 1)`.
    /// `None` for the cases of rule error `E3009`: `a > b`, or the full
    /// 64-bit range, whose size does not fit in `u64`. Nothing is drawn then.
    pub fn roll(&mut self, a: i64, b: i64) -> Option<i64> {
        if a > b {
            return None;
        }
        let size = i128::from(b).checked_sub(i128::from(a))?.checked_add(1)?;
        let k = u64::try_from(size).ok()?;
        let offset = self.uniform(k)?;
        let value = i128::from(a).checked_add(i128::from(offset))?;
        i64::try_from(value).ok()
    }

    /// Fisher–Yates from the bottom up (section 11.4); position 0 is the
    /// top. A sequence of 0 or 1 elements draws nothing.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        let mut i = items.len();
        while i > 1 {
            i = i.saturating_sub(1);
            // `i + 1` is the length of the unshuffled prefix, at most
            // `items.len()`, so it fits in u64 and `j <= i`.
            let k = u64::try_from(i).unwrap_or(u64::MAX).saturating_add(1);
            let Some(j) = self.uniform(k) else { return };
            let j = usize::try_from(j).unwrap_or(i);
            items.swap(i, j.min(i));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Rng, SplitMix64, mix64};

    // US-106 D-2 N-1: the vectors of section 11.5 of the spec.
    #[test]
    fn splitmix_and_mix64_vectors() {
        let mut sm = SplitMix64::new(1_234_567);
        let got: Vec<u64> = (0..5).map(|_| sm.next_u64()).collect();
        assert_eq!(
            got,
            [
                6_457_827_717_110_365_317,
                3_203_168_211_198_807_973,
                9_817_491_932_198_370_423,
                4_593_380_528_125_082_431,
                16_408_922_859_458_223_821
            ]
        );
        assert_eq!(mix64(1), 6_238_072_747_940_578_789);
        assert_eq!(mix64(1), 0x5692_161d_100b_05e5);
        assert_eq!(mix64(0), 0);
    }

    // US-106 D-2 N-1 (section 11.5)
    #[test]
    fn rules_stream_vectors() {
        let r = Rng::rules(0);
        assert_eq!(
            r.state(),
            [
                0xe220_a839_7b1d_cdaf,
                0x6e78_9e6a_a1b9_65f4,
                0x06c4_5d18_8009_454f,
                0xf88b_b8a8_724c_81ec
            ]
        );
        let mut r = Rng::rules(0);
        let got: Vec<u64> = (0..5).map(|_| r.next_u64()).collect();
        assert_eq!(
            got,
            [
                11_091_344_671_253_066_420,
                13_793_997_310_169_335_082,
                1_900_383_378_846_508_768,
                7_684_712_102_626_143_532,
                13_521_403_990_117_723_737
            ]
        );
        let mut r = Rng::rules(42);
        let got: Vec<u64> = (0..5).map(|_| r.next_u64()).collect();
        assert_eq!(
            got,
            [
                1_546_998_764_402_558_742,
                6_990_951_692_964_543_102,
                12_544_586_762_248_559_009,
                17_057_574_109_182_124_193,
                18_295_552_978_065_317_476
            ]
        );
        let mut r = Rng::stream(42, 1);
        let got: Vec<u64> = (0..3).map(|_| r.next_u64()).collect();
        assert_eq!(
            got,
            [
                7_284_982_534_971_705_589,
                4_309_365_612_182_931_655,
                10_355_837_192_019_320_926
            ]
        );
    }

    // US-106 D-2 N-1 (section 11.5): shuffle and roll.
    #[test]
    fn shuffle_and_roll_vectors() {
        let mut items: Vec<u32> = (0..10).collect();
        Rng::rules(42).shuffle(&mut items);
        assert_eq!(items, [7, 3, 8, 9, 5, 6, 4, 1, 0, 2]);
        let mut r = Rng::rules(7);
        let rolls: Vec<i64> = (0..10).map(|_| r.roll(1, 6).unwrap()).collect();
        assert_eq!(rolls, [1, 3, 1, 5, 3, 6, 5, 5, 5, 2]);
    }

    // US-106 D-2 (sections 9.3, 11.3, 11.4): the edge cases draw nothing or
    // fail without drawing.
    #[test]
    fn edge_cases() {
        let start = Rng::rules(3);
        let mut r = start;
        let mut empty: [u8; 0] = [];
        r.shuffle(&mut empty);
        let mut one = [9_u8];
        r.shuffle(&mut one);
        assert_eq!(r, start, "a shuffle of 0 or 1 items draws nothing");
        assert_eq!(r.roll(2, 1), None);
        assert_eq!(r.roll(i64::MIN, i64::MAX), None);
        assert_eq!(r.uniform(0), None);
        assert_eq!(r, start, "failed rolls draw nothing");
        assert_eq!(r.roll(5, 5), Some(5));
        assert_ne!(r, start, "uniform(1) still draws one number");
        let mut r = start;
        assert!(r.roll(i64::MIN, i64::MAX - 1).is_some());
        assert!(r.roll(i64::MIN + 1, i64::MAX).is_some());
        assert_eq!(Rng::from_state([0; 4]), None);
        assert_eq!(Rng::from_state(start.state()), Some(start));
    }
}
