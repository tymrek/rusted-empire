# vms-empire (Rust port)

Port of vms-empire 1.23 (C23, GPL-2.0+, Chuck Simmons / ESR et al.) to safe Rust.

    cargo build --release
    target/release/vms-empire [-w water] [-s smooth] [-d delay] [-S saveinterval]
                              [-f savefile] [-g WIDTHxHEIGHT] [-t] [-r seed]

`-r seed` is new: it fixes the RNG seed (the C game seeds from the clock).
The RNG is a bit-exact glibc `rand()`, so a seed gives the same game as the C
original built on glibc.

## Layout
One Rust module per C file (see `src/lib.rs`). Pieces live in an arena indexed
by `usize`; the C intrusive linked lists are kept as index lists because list
order is observable (it decides move order and the bytes of save files).
There is no `unsafe` in the game logic. The terminal is crossterm behind a
`Backend` trait with a virtual screen, so the whole game runs headless in tests.

## Verification
* `cargo test` (unit tests, headless full-game smoke test, save/restore round trip).
* `cargo test --features debug-checks -- --include-ignored` also runs the
  database consistency checker (`World::check`) on every scan, plus a soak game.
* RNG output checked against a real glibc `rand()`.
* Differential test against the C original (`tools/`): the C source is built
  with `srand()` taken from `$EMPSEED`, both games are driven through a pty
  with the same keystrokes, and the resulting `empire.sav` files are compared
  byte for byte. 40+ seeds (40x30 and 100x60 maps, with and without `-t`,
  up to ~12,000 computer piece moves each) produced identical saves. This
  caught one real porting bug (an inverted attack check in `move_objective`).

## Known deviations
* crossterm instead of ncurses: key handling and colours can differ slightly;
  the line editor for typed input is hand written (Backspace / Ctrl-U / Enter).
* `ASSERT`/`ABORT` panic instead of calling `eassert`.
* When `init_game` retries city placement, stale city pointers on map cells are
  cleared (the C code leaves them behind; not observable in play).
* Save files are written to `<name>.tmp.<pid>` and renamed, like the C code
  but without `mkstemp`.
* Not covered by the differential test: edit mode, the movie commands, the
  `-S` autosave interval, and exact screen output.
