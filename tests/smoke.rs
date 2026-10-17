//! Headless smoke tests: play whole games against the computer with scripted
//! keys and check that nothing panics and the data structures stay
//! consistent (build with `--features debug-checks` for the full check on
//! every scan).

use vms_empire::backend::HeadlessBackend;
use vms_empire::cli::parse_args;
use vms_empire::Game;

fn new_game(args: &[&str], seed: u32, keys: &str) -> (Game, HeadlessBackend) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let opts = parse_args(&args).unwrap();
    let be = HeadlessBackend::new(24, 80);
    be.push_str(keys);
    let mut g = Game::new(&opts.cfg, Box::new(be.clone()), seed);
    g.w.min_city_dist = opts.min_city_dist;
    (g, be)
}

/// Keep the terminal supplied with `S` (sentry / submarine) answers.
fn feed(be: &HeadlessBackend) {
    be.push_str(&"S".repeat(4000));
}

#[test]
fn play_some_turns_and_save_restore() {
    let dir = std::env::temp_dir().join(format!("vms-empire-smoke-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_current_dir(&dir).unwrap();

    for seed in [1u32, 2, 3] {
        let save = format!("smoke{}.sav", seed);
        let (mut g, be) = new_game(
            &["-g", "40x30", "-d", "0", "-S", "0", "-f", &save],
            seed,
            "0\nA",
        );
        feed(&be);
        g.init_game();
        g.w.check();
        let ncities_owned =
            g.w.city
                .iter()
                .filter(|c| c.owner != vms_empire::types::Owner::Unowned)
                .count();
        assert_eq!(ncities_owned, 2);

        for _ in 0..60 {
            g.do_command(b'M');
            feed(&be);
            g.w.check();
            if g.w.win != 0 {
                break;
            }
        }
        assert!(g.w.date >= 1);

        // The saved game must restore into an identical world.
        g.save_game();
        let before = (g.w.date, g.w.user_score, g.w.comp_score);
        let live: usize = g.w.object.iter().filter(|o| o.hits > 0).count();
        assert!(g.restore_game());
        g.w.check();
        assert_eq!(before, (g.w.date, g.w.user_score, g.w.comp_score));
        assert_eq!(live, g.w.object.iter().filter(|o| o.hits > 0).count());
    }
}

/// Long soak on the default map size; run with `cargo test --release --
/// --ignored`.
#[test]
#[ignore]
fn soak_default_map() {
    let dir = std::env::temp_dir().join(format!("vms-empire-soak-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_current_dir(&dir).unwrap();
    for seed in 10u32..16 {
        let (mut g, be) = new_game(&["-d", "0", "-S", "0", "-f", "soak.sav"], seed, "0\nA");
        feed(&be);
        g.init_game();
        for _ in 0..1500 {
            g.do_command(b'M');
            feed(&be);
            if g.w.win != 0 {
                break;
            }
        }
        g.w.check();
        let comp =
            g.w.object
                .iter()
                .filter(|o| o.hits > 0 && o.owner == vms_empire::types::Owner::Comp)
                .count();
        let cities =
            g.w.city
                .iter()
                .filter(|c| c.owner == vms_empire::types::Owner::Comp)
                .count();
        eprintln!(
            "seed {}: date {} win {} comp pieces {} comp cities {}",
            seed, g.w.date, g.w.win, comp, cities
        );
    }
}
