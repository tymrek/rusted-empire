//! Global game state (`gamestate_t` in `empire.h`, plus the file-scope
//! statics scattered over the C files).
//!
//! The C program keeps everything in one global `game` plus a number of
//! `static` variables.  Here the simulation data is [`World`], and [`Game`]
//! bundles it with the terminal ([`Ui`]), the path-finder scratch memory
//! ([`PathFinder`]) and the computer player's scratch memory ([`CompAi`]).
//! All the game logic is written as methods on [`Game`] (or, when no I/O is
//! involved, on [`World`]) spread over the modules that mirror the C files.
//! Keeping the pieces as separate fields lets the borrow checker see that,
//! say, the path finder can mutate its scratch lists while reading the maps.

use crate::backend::Backend;
use crate::compmove::CompAi;
use crate::map::PathFinder;
use crate::rng::Rng;
use crate::term::Ui;
use crate::types::*;

/// Everything chosen on the command line.
#[derive(Clone, Debug)]
pub struct Config {
    pub width: i64,
    pub height: i64,
    /// `-w`: percentage of the map that is water.
    pub water: i32,
    /// `-s`: number of times to smooth the map.
    pub smooth: i32,
    /// `-d`: milliseconds to delay between output.
    pub delay: i32,
    /// `-S`: turns between automatic saves (0 disables).
    pub save_interval: i32,
    /// `-f`: save file name.
    pub savefile: String,
    /// `-t`: the playable map wraps at its edges.
    pub tflag: bool,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            width: DEFAULT_MAP_WIDTH,
            height: DEFAULT_MAP_HEIGHT,
            water: 70,
            smooth: 5,
            delay: 2000,
            save_interval: 10,
            savefile: "empire.sav".to_string(),
            tflag: false,
        }
    }
}

/// The simulation state (the data part of `gamestate_t`).
#[derive(Clone, Debug)]
pub struct World {
    // map geometry
    pub map_width: i64,
    pub map_height: i64,
    pub map_size: i64,
    pub num_city: usize,
    pub dir_offset: [i64; 8],

    // user-supplied parameters
    /// Number of times to smooth map.
    pub smooth: i32,
    /// Percentage of map that is water.
    pub water_ratio: i32,
    /// Cities must be at least this far apart.
    pub min_city_dist: i32,
    /// Turns between autosaves; 0 disables them.
    pub save_interval: i32,
    /// True iff the -t feature is enabled.
    pub tflag: bool,

    // the world
    pub real_map: Grid<RealCell>,
    pub comp_map: Grid<ViewCell>,
    pub user_map: Grid<ViewCell>,
    pub city: Vec<City>,

    // miscellaneous
    /// Number of game turns played.
    pub date: i64,
    pub automove: bool,
    pub resigned: bool,
    pub debug: bool,
    pub print_debug: bool,
    /// The map-printing mode (a character, 0 for none).
    pub print_vmap: u8,
    pub trace_pmap: bool,
    /// Set when game is over - not a bool.
    pub win: i32,
    pub save_movie: bool,
    pub user_score: i32,
    pub comp_score: i32,
    pub savefile: String,
    pub showprod: bool,

    // There is one array to hold all allocated objects no matter who owns
    // them.  Objects are allocated from the array and placed on a list
    // corresponding to the type of object and its owner.
    /// Head of the free list.
    pub free_list: Option<usize>,
    pub user_obj: [Option<usize>; NUM_OBJECTS],
    pub comp_obj: [Option<usize>; NUM_OBJECTS],
    pub object: Vec<Piece>,
}

impl World {
    /// `configure_geometry()` plus zero-initialised everything else.
    pub fn new(cfg: &Config) -> World {
        let width = cfg.width;
        let height = cfg.height;
        let size = width * height;
        let num_city = ((100 * (width + height)) / 228) as usize;
        let n = size as usize;
        let dir_offset = [
            -width,
            -width + 1,
            1,
            width + 1,
            width,
            width - 1,
            -1,
            -width - 1,
        ];
        World {
            map_width: width,
            map_height: height,
            map_size: size,
            num_city,
            dir_offset,
            smooth: cfg.smooth,
            water_ratio: cfg.water,
            min_city_dist: 0,
            save_interval: cfg.save_interval,
            tflag: cfg.tflag,
            real_map: Grid::new(n, RealCell::default()),
            comp_map: Grid::new(n, ViewCell::default()),
            user_map: Grid::new(n, ViewCell::default()),
            city: vec![City::default(); num_city],
            date: 0,
            automove: false,
            resigned: false,
            debug: false,
            print_debug: false,
            print_vmap: 0,
            trace_pmap: false,
            win: NO_WIN,
            save_movie: false,
            user_score: 0,
            comp_score: 0,
            savefile: cfg.savefile.clone(),
            showprod: false,
            free_list: None,
            user_obj: [None; NUM_OBJECTS],
            comp_obj: [None; NUM_OBJECTS],
            object: vec![Piece::default(); LIST_SIZE],
        }
    }

    // `loc_row` & friends (extern.h macros)

    #[inline]
    pub fn loc_row(&self, loc: Loc) -> i64 {
        loc / self.map_width
    }
    #[inline]
    pub fn loc_col(&self, loc: Loc) -> i64 {
        loc % self.map_width
    }
    #[inline]
    pub fn row_col_loc(&self, row: i64, col: i64) -> Loc {
        row * self.map_width + col
    }

    /// `MAP(owner)`: the given player's view map.
    pub fn view(&self, owner: Owner) -> &Grid<ViewCell> {
        if owner == Owner::User {
            &self.user_map
        } else {
            &self.comp_map
        }
    }

    // --- intrusive list plumbing (the LINK / UNLINK macros) ---------------

    /// The list heads of an owner, `LIST(owner)`.
    pub fn list_head(&self, owner: Owner, t: PieceType) -> Option<usize> {
        if owner == Owner::User {
            self.user_obj[t.idx()]
        } else {
            self.comp_obj[t.idx()]
        }
    }

    pub fn head(&self, h: ListHead) -> Option<usize> {
        match h {
            ListHead::Free => self.free_list,
            ListHead::Obj(o, t) => self.list_head(o, t),
            ListHead::Loc(l) => self.real_map[l].obj,
            ListHead::Cargo(s) => self.object[s].cargo,
        }
    }

    pub fn set_head(&mut self, h: ListHead, v: Option<usize>) {
        match h {
            ListHead::Free => self.free_list = v,
            ListHead::Obj(o, t) => {
                if o == Owner::User {
                    self.user_obj[t.idx()] = v;
                } else {
                    self.comp_obj[t.idx()] = v;
                }
            }
            ListHead::Loc(l) => self.real_map[l].obj = v,
            ListHead::Cargo(s) => self.object[s].cargo = v,
        }
    }

    #[inline]
    pub fn link_of(&self, i: usize, k: LinkKind) -> Link {
        match k {
            LinkKind::Piece => self.object[i].piece_link,
            LinkKind::Loc => self.object[i].loc_link,
            LinkKind::Cargo => self.object[i].cargo_link,
        }
    }

    #[inline]
    pub fn link_mut(&mut self, i: usize, k: LinkKind) -> &mut Link {
        match k {
            LinkKind::Piece => &mut self.object[i].piece_link,
            LinkKind::Loc => &mut self.object[i].loc_link,
            LinkKind::Cargo => &mut self.object[i].cargo_link,
        }
    }

    /// `LINK(head, obj, list)`: push `obj` on the front of a list.
    pub fn link(&mut self, head: ListHead, obj: usize, k: LinkKind) {
        let old = self.head(head);
        {
            let l = self.link_mut(obj, k);
            l.prev = None;
            l.next = old;
        }
        if let Some(h) = old {
            self.link_mut(h, k).prev = Some(obj);
        }
        self.set_head(head, Some(obj));
    }

    /// `UNLINK(head, obj, list)`: remove `obj` from a list.
    pub fn unlink(&mut self, head: ListHead, obj: usize, k: LinkKind) {
        let Link { next, prev } = self.link_of(obj, k);
        if let Some(n) = next {
            self.link_mut(n, k).prev = prev;
        }
        match prev {
            Some(p) => self.link_mut(p, k).next = next,
            None => self.set_head(head, next),
        }
        // encourage mem faults in buggy code
        let l = self.link_mut(obj, k);
        l.next = None;
        l.prev = None;
    }

    /// Iterate a list starting at `start` following `kind` links.
    pub fn iter_list(&self, start: Option<usize>, kind: LinkKind) -> ListIter<'_> {
        ListIter {
            w: self,
            cur: start,
            kind,
        }
    }
}

/// Iterator over an intrusive list.  It captures `next` *before* yielding an
/// element's index, so callers may not mutate the list while iterating; code
/// that needs to (the C `next_obj` idiom) walks the list by hand.
pub struct ListIter<'a> {
    w: &'a World,
    cur: Option<usize>,
    kind: LinkKind,
}

impl Iterator for ListIter<'_> {
    type Item = usize;
    fn next(&mut self) -> Option<usize> {
        let c = self.cur?;
        self.cur = self.w.link_of(c, self.kind).next;
        Some(c)
    }
}

/// The whole program state.
pub struct Game {
    pub w: World,
    pub ui: Ui,
    pub pf: PathFinder,
    pub ai: CompAi,
    pub rng: Rng,
    /// Scratch path map for the user's piece movement (`usermove.c` keeps a
    /// local `path_map_t[MAP_SIZE]` in several functions).
    pub um_path: Grid<PathCell>,
}

impl Game {
    /// Create a game with the given configuration, terminal backend and RNG
    /// seed (the C program seeds with `time(0) & 0xFFFF`).
    pub fn new(cfg: &Config, backend: Box<dyn Backend>, seed: u32) -> Game {
        let w = World::new(cfg);
        let size = w.map_size as usize;
        let ui = Ui::new(backend, cfg.delay);
        Game {
            pf: PathFinder::new(size),
            ai: CompAi::new(size),
            um_path: Grid::new(size, PathCell::default()),
            w,
            ui,
            rng: Rng::new(seed),
        }
    }

    /// `irand`
    #[inline]
    pub fn irand(&mut self, high: i64) -> i64 {
        self.rng.irand(high)
    }
}
