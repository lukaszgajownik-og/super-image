# US-101 D-2 N-1: independent implementation of docs/dsl-spec.md section 11
# (SplitMix64 seeding, xoshiro256**, streams, uniform by rejection,
# Fisher-Yates shuffle, roll). Written from the spec text only.
# Standard library only; run with `python3 -I`.

MASK = (1 << 64) - 1
GOLDEN = 0x9E3779B97F4A7C15


def rotl(x, k):
    return ((x << k) | (x >> (64 - k))) & MASK


def mix64(z):
    z &= MASK
    z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & MASK
    z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & MASK
    return z ^ (z >> 31)


class SplitMix64:
    def __init__(self, seed):
        self.s = seed & MASK

    def next(self):
        self.s = (self.s + GOLDEN) & MASK
        return mix64(self.s)


class Xoshiro256StarStar:
    def __init__(self, words):
        if len(words) != 4 or all(w == 0 for w in words):
            raise ValueError("xoshiro256** needs four words, not all zero")
        self.s = [w & MASK for w in words]

    @classmethod
    def stream(cls, master_seed, k):
        # Section 11.2: stream k starts from S xor mix64(k); the four state
        # words are the first four SplitMix64 outputs from that seed.
        sm = SplitMix64((master_seed ^ mix64(k)) & MASK)
        return cls([sm.next() for _ in range(4)])

    def copy(self):
        return Xoshiro256StarStar(list(self.s))

    def next(self):
        s0, s1, s2, s3 = self.s
        result = (rotl((s1 * 5) & MASK, 7) * 9) & MASK
        t = (s1 << 17) & MASK
        s2 ^= s0
        s3 ^= s1
        s1 ^= s2
        s0 ^= s3
        s2 ^= t
        s3 = rotl(s3, 45)
        self.s = [s0, s1, s2, s3]
        return result

    def uniform(self, k):
        # Section 11.3, rejection: threshold = (2^64 - k) mod k.
        if not 1 <= k <= MASK:
            raise ValueError("uniform(k) needs 1 <= k <= 2^64 - 1")
        threshold = ((1 << 64) - k) % k
        while True:
            x = self.next()
            if x >= threshold:
                return x % k

    def roll(self, a, b):
        # Section 11.3 / 9.4. Returns None for the E3009 cases.
        if a > b:
            return None
        k = b - a + 1
        if k > MASK:
            return None
        return a + self.uniform(k)

    def shuffle(self, seq):
        # Section 11.4: Fisher-Yates from the bottom up, in place.
        n = len(seq)
        for i in range(n - 1, 0, -1):
            j = self.uniform(i + 1)
            seq[i], seq[j] = seq[j], seq[i]
        return seq


def rules_stream(seed):
    return Xoshiro256StarStar.stream(seed, 0)
