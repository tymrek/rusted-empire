//! Random numbers (`rand()` half of `math.c`).
//!
//! The C game calls `srand(time & 0xFFFF)` / `rand()`.  To make the port
//! reproducible against the original (same seed, same map, same game) this
//! module implements glibc's `random()` "TYPE_3" additive feedback generator
//! bit for bit.  It is also platform independent, unlike libc `rand()`.

/// glibc-compatible `srand`/`rand`.
#[derive(Clone, Debug)]
pub struct Rng {
    ring: [u32; 31],
    n: usize,
}

impl Rng {
    /// Equivalent of `srand(seed)`.
    pub fn new(seed: u32) -> Rng {
        let mut seed = seed as i32;
        if seed == 0 {
            seed = 1;
        }
        let mut r = [0i32; 344];
        r[0] = seed;
        for i in 1..31 {
            // r[i] = (16807 * r[i-1]) % 2147483647 computed without overflow
            let word = r[i - 1] as i64;
            let hi = word / 127_773;
            let lo = word % 127_773;
            let mut w = 16_807 * lo - 2_836 * hi;
            if w < 0 {
                w += 2_147_483_647;
            }
            r[i] = w as i32;
        }
        for i in 31..34 {
            r[i] = r[i - 31];
        }
        for i in 34..344 {
            r[i] = r[i - 31].wrapping_add(r[i - 3]);
        }
        let mut ring = [0u32; 31];
        for i in 313..344 {
            ring[i % 31] = r[i] as u32;
        }
        Rng { ring, n: 344 }
    }

    /// Equivalent of `rand()`: a value in `0..=2^31-1`.
    pub fn rand(&mut self) -> i64 {
        let n = self.n;
        let v = self.ring[n % 31].wrapping_add(self.ring[(n + 28) % 31]);
        self.ring[n % 31] = v;
        self.n += 1;
        (v >> 1) as i64
    }

    /// `irand(high)`: a random integer in `0..high-1` (0 when `high < 2`).
    pub fn irand(&mut self, high: i64) -> i64 {
        if high < 2 {
            return 0;
        }
        self.rand() % high
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_glibc_rand() {
        // Reference values produced by glibc 2.39 `srand(s); rand()`.
        let mut r = Rng::new(42);
        let got: Vec<i64> = (0..8).map(|_| r.rand()).collect();
        assert_eq!(
            got,
            vec![
                71876166, 708592740, 1483128881, 907283241, 442951012, 537146758, 1366999021,
                1854614940
            ]
        );
        let mut r = Rng::new(0);
        let got: Vec<i64> = (0..4).map(|_| r.rand()).collect();
        assert_eq!(got, vec![1804289383, 846930886, 1681692777, 1714636915]);
        let mut r = Rng::new(31337);
        let got: Vec<i64> = (0..4).map(|_| r.rand()).collect();
        assert_eq!(got, vec![53418360, 66988840, 1189565692, 1513560112]);
    }

    #[test]
    fn irand_small_range_is_zero() {
        let mut r = Rng::new(1);
        assert_eq!(r.irand(0), 0);
        assert_eq!(r.irand(1), 0);
    }
}
