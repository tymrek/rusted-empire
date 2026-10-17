//! Mathematical routines (`math.c`).
//!
//! The random-number half of `math.c` lives in [`crate::rng`].

use crate::state::World;
use crate::types::*;

impl World {
    /// Return the distance between two locations.  This is the maximum of the
    /// absolute differences between their coordinates.  On a toroidal map, use
    /// the shorter distance across each seam.
    pub fn dist(&self, a: Loc, b: Loc) -> i32 {
        let ax = self.loc_row(a);
        let ay = self.loc_col(a);
        let bx = self.loc_row(b);
        let by = self.loc_col(b);

        let mut row_dist = (ax - bx).abs();
        let mut col_dist = (ay - by).abs();
        if self.tflag {
            row_dist = row_dist.min(self.map_height - 2 - row_dist);
            col_dist = col_dist.min(self.map_width - 2 - col_dist);
        }

        row_dist.max(col_dist) as i32
    }
}

/// Find the square root of an integer.  We actually return the floor of the
/// square root using Newton's method (five iterations, exactly as the
/// original does, so the results agree even where Newton has not converged).
pub fn isqrt(n: i32) -> i32 {
    assert!(n >= 0, "can't take sqrt of negative number");

    if n <= 1 {
        return n; // do easy cases and avoid div by zero
    }

    let mut guess: i32 = 2; // gotta start somewhere
    for _ in 0..5 {
        guess = (guess + n / guess) / 2;
    }

    if guess * guess > n {
        guess -= 1; // take floor
    }
    guess
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isqrt_small_values() {
        for n in 0..1075 {
            let r = isqrt(n);
            // Newton with a fixed number of steps is exact for these sizes.
            assert!(r * r <= n && (r + 1) * (r + 1) > n, "isqrt({}) = {}", n, r);
        }
    }

    /// Five Newton steps from 2 have not converged for larger arguments, so
    /// the C original (and therefore this port) returns values that are too
    /// large there.  Only huge maps with very few cities ever get this far.
    #[test]
    fn isqrt_matches_c_quirk() {
        assert_eq!(isqrt(1075), 33); // the true floor is 32
        assert_eq!(isqrt(5000), 97); // the true floor is 70
    }
}
