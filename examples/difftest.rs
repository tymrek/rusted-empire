//! Differential-testing driver.
//!
//! Plays the game headless with a fixed seed and the key script `0\nA`
//! followed by an endless supply of `S`, issuing the `M` (move) command until
//! the given date, and writes a save file after every turn
//! (`<base>.<date>`).  The same scenario can be run against the C original
//! built with a fake curses library; the two sets of save files must be
//! byte-identical.
//!
//! usage: difftest SEED MAXDATE BASE [options...]

use vms_empire::backend::HeadlessBackend;
use vms_empire::cli::parse_args;
use vms_empire::Game;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: u32 = a[1].parse().unwrap();
    let maxdate: i64 = a[2].parse().unwrap();
    let base = a[3].clone();
    let mut args = vec![
        "-d".to_string(),
        "0".to_string(),
        "-S".to_string(),
        "0".to_string(),
    ];
    args.extend(a[4..].iter().cloned()); // extra options, e.g. `-g 40x30 -t`
    let opts = parse_args(&args).unwrap();

    let be = HeadlessBackend::new(24, 80);
    be.push_str("0\nA");
    // The fill keys are `FILL` (default `S`) repeated cyclically.
    let fill = std::env::var("EMPIRE_FILL")
        .ok()
        .filter(|f| !f.is_empty())
        .unwrap_or_else(|| "S".into());
    let mut fpos = 0usize;
    let mut feed = |be: &HeadlessBackend| {
        let f = fill.as_bytes();
        let chunk: String = (0..10000)
            .map(|i| f[(fpos + i) % f.len()] as char)
            .collect();
        fpos += 10000;
        be.push_str(&chunk);
    };
    feed(&be);
    let mut g = Game::new(&opts.cfg, Box::new(be.clone()), seed);
    g.w.min_city_dist = opts.min_city_dist;
    g.init_game();

    let mut lastdate = -1;
    loop {
        if g.w.date != lastdate {
            lastdate = g.w.date;
            let real = std::mem::replace(&mut g.w.savefile, format!("{}.{}", base, g.w.date));
            g.save_game();
            g.w.savefile = real;
        }
        if g.w.date >= maxdate || g.w.win != 0 && false {
            break;
        }
        g.do_command(b'M');
        if be.pending() < 2000 {
            feed(&be);
        }
    }
}
