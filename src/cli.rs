//! Command-line parsing (`main.c`).
//!
//! options:
//!
//! * `-w water`: percentage of map that is water.  Must be in the range
//!   10..90.  Default is 70.
//! * `-s smooth`: amount of smoothing performed to generate map.  Must be a
//!   nonnegative integer.  Default is 5.
//! * `-d delay`: number of milliseconds to delay between output.  Default is
//!   2000 (2 seconds).
//! * `-S saveinterval`: sets turn interval between automatic saves.  Zero
//!   disables autosaving.  Default is 10.
//! * `-g geometry`: map size as WIDTHxHEIGHT.  Default is 100x60.
//! * `-t`: make the playable map wrap at its top, bottom, left, and right
//!   edges.
//! * `-f savefile`: the save file name (default `empire.sav`).
//! * `-r seed`: (Rust port only) seed the random number generator, so a game
//!   can be reproduced.  The C original always seeds from the clock.

use crate::state::Config;
use crate::types::*;

/// Everything the command line decides.
#[derive(Clone, Debug)]
pub struct Options {
    pub cfg: Config,
    /// `-r`: explicit RNG seed.
    pub seed: Option<u32>,
    /// Minimum distance between cities (`game.MIN_CITY_DIST`).
    pub min_city_dist: i32,
}

const USAGE: &str = "empire: usage: empire [-w water] [-s smooth] [-d delay] [-S saveinterval] [-f savefile] [-g WIDTHxHEIGHT] [-t] [-r seed]";

/// `strtol(s, &end, 10)`: returns the value and the unparsed rest, or `None`
/// (with `end == s` in C) if no digits were found.
fn strtol(s: &str) -> Option<(i64, &str)> {
    let t = s.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let (neg, t) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let mut v: i64 = 0;
    for b in t.bytes().take(digits) {
        v = v.saturating_mul(10).saturating_add((b - b'0') as i64);
    }
    Some((if neg { -v } else { v }, &t[digits..]))
}

/// `atoi`
fn atoi(s: &str) -> i32 {
    strtol(s).map_or(0, |(v, _)| v.clamp(i32::MIN as i64, i32::MAX as i64) as i32)
}

fn parse_geometry(g: &str) -> Option<(i64, i64)> {
    let (w, rest) = strtol(g)?;
    let rest = rest.strip_prefix(['x', 'X'])?;
    let (h, rest) = strtol(rest).unwrap_or((0, rest));
    if !rest.is_empty() {
        return None;
    }
    if !(10..=MAX_MAP_DIMENSION).contains(&w)
        || !(10..=MAX_MAP_DIMENSION).contains(&h)
        || w * h > MAX_MAP_SIZE
        || (100 * (w + h)) / 228 > MAX_NUM_CITY
    {
        return None;
    }
    Some((w, h))
}

/// Parse the arguments (without the program name).  On failure the error is
/// the text the C program prints on stdout before exiting with status 1.
pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut cfg = Config::default();
    let mut seed: Option<u32> = None;
    let mut errflg = 0;

    let mut i = 0;
    let mut operands = 0;
    while i < args.len() {
        let a = &args[i];
        i += 1;
        if a == "--" {
            operands += args.len() - i;
            break;
        }
        if !a.starts_with('-') || a == "-" {
            // getopt (POSIX mode) stops at the first operand
            operands += args.len() - (i - 1);
            break;
        }
        let chars: Vec<char> = a.chars().skip(1).collect();
        let mut k = 0;
        while k < chars.len() {
            let c = chars[k];
            k += 1;
            if "wsdSfgr".contains(c) {
                // option with an argument: rest of this word, or next word
                let optarg: String = if k < chars.len() {
                    let s: String = chars[k..].iter().collect();
                    k = chars.len();
                    s
                } else if i < args.len() {
                    i += 1;
                    args[i - 1].clone()
                } else {
                    eprintln!("empire: option requires an argument -- '{}'", c);
                    errflg += 1;
                    continue;
                };
                match c {
                    'w' => cfg.water = atoi(&optarg),
                    's' => cfg.smooth = atoi(&optarg),
                    'd' => cfg.delay = atoi(&optarg),
                    'S' => cfg.save_interval = atoi(&optarg),
                    'f' => cfg.savefile = optarg,
                    'g' => match parse_geometry(&optarg) {
                        Some((w, h)) => {
                            cfg.width = w;
                            cfg.height = h;
                        }
                        None => errflg += 1,
                    },
                    'r' => match optarg.parse::<u32>() {
                        Ok(s) => seed = Some(s),
                        Err(_) => errflg += 1,
                    },
                    _ => unreachable!(),
                }
            } else if c == 't' {
                cfg.tflag = true;
            } else {
                eprintln!("empire: invalid option -- '{}'", c);
                errflg += 1; // illegal option?
            }
        }
    }
    if errflg != 0 || operands != 0 {
        return Err(USAGE.to_string());
    }

    let num_city = ((100 * (cfg.width + cfg.height)) / 228) as i64;

    if cfg.water < 10 || cfg.water > 90 {
        return Err("empire: -w argument must be in the range 10..90.".to_string());
    }
    let playable = (cfg.width - 2) * (cfg.height - 2);
    let mut land = playable - playable * cfg.water as i64 / 100;
    if land < num_city {
        return Err(format!(
            "empire: -g and -w leave only {} playable land cells for {} cities.",
            land, num_city
        ));
    }
    if cfg.smooth < 0 {
        return Err("empire: -s argument must be greater or equal to zero.".to_string());
    }

    if cfg.delay < 0 || cfg.delay > 30000 {
        return Err("empire: -d argument must be in the range 0..30000.".to_string());
    }
    if cfg.save_interval < 0 {
        return Err("empire: -S argument must be greater or equal to zero.".to_string());
    }

    // compute min distance between cities
    land /= num_city; // land per city
    let min_city_dist = crate::math::isqrt(land as i32); // distance between cities

    Ok(Options {
        cfg,
        seed,
        min_city_dist,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(a: &[&str]) -> Result<Options, String> {
        parse_args(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn defaults() {
        let o = p(&[]).unwrap();
        assert_eq!((o.cfg.width, o.cfg.height), (100, 60));
        assert_eq!(o.cfg.water, 70);
        assert_eq!(o.cfg.savefile, "empire.sav");
        assert!(o.min_city_dist > 0);
    }

    #[test]
    fn options() {
        let o = p(&[
            "-w", "50", "-s3", "-g", "40x30", "-t", "-f", "x.sav", "-r", "7",
        ])
        .unwrap();
        assert_eq!(o.cfg.water, 50);
        assert_eq!(o.cfg.smooth, 3);
        assert_eq!((o.cfg.width, o.cfg.height), (40, 30));
        assert!(o.cfg.tflag);
        assert_eq!(o.cfg.savefile, "x.sav");
        assert_eq!(o.seed, Some(7));
    }

    #[test]
    fn errors() {
        assert!(p(&["-w", "5"]).unwrap_err().contains("10..90"));
        assert!(p(&["-g", "5x5"]).unwrap_err().contains("usage"));
        assert!(p(&["-z"]).unwrap_err().contains("usage"));
        assert!(p(&["extra"]).unwrap_err().contains("usage"));
        assert!(p(&["-d", "40000"]).unwrap_err().contains("0..30000"));
    }
}
