//! vms-empire: command-line entry point (`main.c`).

use std::time::{SystemTime, UNIX_EPOCH};

use vms_empire::backend::CrosstermBackend;
use vms_empire::cli::parse_args;
use vms_empire::Game;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = match parse_args(&args) {
        Ok(o) => o,
        Err(msg) => {
            println!("{}", msg);
            std::process::exit(1);
        }
    };

    // The C program seeds with `time(0) & 0xFFFF`.
    let seed = opts.seed.unwrap_or_else(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as u32)
            & 0xFFFF
    });

    let backend = match CrosstermBackend::new() {
        Ok(b) => b,
        Err(e) => {
            eprintln!("empire: cannot initialise the terminal: {}", e);
            std::process::exit(1);
        }
    };

    let mut game = Game::new(&opts.cfg, Box::new(backend), seed);
    game.w.min_city_dist = opts.min_city_dist;
    game.empire();
}
