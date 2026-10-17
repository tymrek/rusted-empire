//! vms-empire: a Rust port of the classic Empire wargame.
//!
//! The module layout deliberately mirrors the C sources so that each Rust
//! module can be read side by side with its C ancestor:
//!
//! | C file       | Rust module  |
//! |--------------|--------------|
//! | `empire.h`   | [`types`]    |
//! | `data.c`     | [`data`]     |
//! | `math.c`     | [`math`]     |
//! | `util.c`     | [`util`]     |
//! | `term.c`     | [`term`]     |
//! | `display.c`  | [`display`]  |
//! | `game.c`     | [`game`]     |
//! | `object.c`   | [`object`]   |
//! | `attack.c`   | [`attack`]   |
//! | `map.c`      | [`map`]      |
//! | `compmove.c` | [`compmove`] |
//! | `usermove.c` | [`usermove`] |
//! | `edit.c`     | [`edit`]     |
//! | `empire.c`   | [`empire`]   |
//! | `main.c`     | `main.rs`    |

pub mod attack;
pub mod backend;
pub mod cli;
pub mod compmove;
pub mod data;
pub mod display;
pub mod edit;
pub mod empire;
pub mod game;
pub mod map;
pub mod math;
pub mod object;
pub mod rng;
pub mod state;
pub mod term;
pub mod types;
pub mod usermove;
pub mod util;

pub use state::{Config, Game, World};
