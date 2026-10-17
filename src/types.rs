//! Type and constant declarations (`empire.h`).
//!
//! Pieces live in a fixed arena (`World::object`) and refer to each other by
//! index instead of by pointer.  The three intrusive doubly linked lists of
//! the C code (per-type list, per-location list, cargo list) are preserved,
//! because the *order* of those lists is observable in game behaviour (which
//! piece is displayed, which piece moves first, which object a new piece is
//! allocated from) and in the byte layout of save files.

use std::ops::{Deref, DerefMut, Index, IndexMut};

/// A board location in "4-digit form": `row * map_width + col`.
pub type Loc = i64;

// ---------------------------------------------------------------------------
// Directions

pub const NORTH: usize = 0;
pub const NORTHEAST: usize = 1;
pub const EAST: usize = 2;
pub const SOUTHEAST: usize = 3;
pub const SOUTH: usize = 4;
pub const SOUTHWEST: usize = 5;
pub const WEST: usize = 6;
pub const NORTHWEST: usize = 7;

/// Number of lines at the top of the screen for messages.
pub const NUMTOPS: i64 = 3;
/// Number of columns at the side of the screen.
pub const NUMSIDES: i64 = 6;
/// Size of the C string buffers; formatted messages are truncated to
/// `STRSIZE - 1` bytes just like the original's `vsnprintf` calls.
pub const STRSIZE: usize = 400;

// ---------------------------------------------------------------------------
// Owners and piece types

/// Who owns a city or a piece.  The numeric values are part of the save-file
/// format and are used to index [`crate::data::CITY_CHAR`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum Owner {
    #[default]
    Unowned = 0,
    User = 1,
    Comp = 2,
}

impl Owner {
    pub fn from_i32(v: i32) -> Option<Owner> {
        match v {
            0 => Some(Owner::Unowned),
            1 => Some(Owner::User),
            2 => Some(Owner::Comp),
            _ => None,
        }
    }
    /// `owner == USER ? COMP : USER`
    pub fn opponent(self) -> Owner {
        if self == Owner::User {
            Owner::Comp
        } else {
            Owner::User
        }
    }
}

pub const NUM_OBJECTS: usize = 9;

/// The nine kinds of piece, in declaration order (also the save-file order).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
#[repr(u8)]
pub enum PieceType {
    #[default]
    Army = 0,
    Fighter = 1,
    Patrol = 2,
    Destroyer = 3,
    Submarine = 4,
    Transport = 5,
    Carrier = 6,
    Battleship = 7,
    Satellite = 8,
}

pub const ARMY: usize = 0;
pub const FIGHTER: usize = 1;
pub const PATROL: usize = 2;
pub const DESTROYER: usize = 3;
pub const SUBMARINE: usize = 4;
pub const TRANSPORT: usize = 5;
pub const CARRIER: usize = 6;
pub const BATTLESHIP: usize = 7;
pub const SATELLITE: usize = 8;

impl PieceType {
    pub const ALL: [PieceType; NUM_OBJECTS] = [
        PieceType::Army,
        PieceType::Fighter,
        PieceType::Patrol,
        PieceType::Destroyer,
        PieceType::Submarine,
        PieceType::Transport,
        PieceType::Carrier,
        PieceType::Battleship,
        PieceType::Satellite,
    ];

    #[inline]
    pub fn idx(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Option<PieceType> {
        PieceType::ALL.get(i).copied()
    }

    pub fn from_i32(v: i32) -> Option<PieceType> {
        if v < 0 {
            None
        } else {
            PieceType::from_index(v as usize)
        }
    }
}

/// Max number of pieces on the board.
pub const LIST_SIZE: usize = 5000;

// ---------------------------------------------------------------------------
// Programmed movement ("func") codes.
//
// Negative numbers are special functions, non-negative numbers are a
// destination location.  The computer player additionally (ab)uses the values
// 0 and 1 as flags on its own pieces, so the numeric encoding is kept.

pub const NOFUNC: i64 = -1;
pub const RANDOM: i64 = -2;
pub const SENTRY: i64 = -3;
pub const FILL: i64 = -4;
pub const LAND: i64 = -5;
pub const EXPLORE: i64 = -6;
pub const ARMYLOAD: i64 = -7;
pub const ARMYATTACK: i64 = -8;
pub const TTLOAD: i64 = -9;
pub const REPAIR: i64 = -10;
pub const WFTRANSPORT: i64 = -11;
pub const MOVE_N: i64 = -12;
pub const MOVE_NE: i64 = -13;
pub const MOVE_E: i64 = -14;
pub const MOVE_SE: i64 = -15;
pub const MOVE_S: i64 = -16;
pub const MOVE_SW: i64 = -17;
pub const MOVE_W: i64 = -18;
pub const MOVE_NW: i64 = -19;

/// Index into the list of function names.
#[inline]
pub fn funci(x: i64) -> usize {
    (-x - 1) as usize
}

/// Convert a movement function into a direction (index into `dir_offset`).
#[inline]
pub fn move_dir(a: i64) -> usize {
    (-a + MOVE_N) as usize
}

// ---------------------------------------------------------------------------
// Cities and pieces

/// Information we maintain about cities.
#[derive(Clone, Debug, Default)]
pub struct City {
    pub loc: Loc,
    pub owner: Owner,
    /// Programmed function for each piece type produced here.
    pub func: [i64; NUM_OBJECTS],
    /// Units of work performed.
    pub work: i64,
    /// Item being produced (`None` is the C `NOPIECE`).
    pub prod: Option<PieceType>,
}

/// Pointers (as arena indices) for one doubly linked list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Link {
    pub next: Option<usize>,
    pub prev: Option<usize>,
}

/// Information we maintain about each piece.
#[derive(Clone, Debug, Default)]
pub struct Piece {
    /// Linked list of pieces of this type (or the free list).
    pub piece_link: Link,
    /// Linked list of pieces at a location.
    pub loc_link: Link,
    /// Linked list of cargo pieces.
    pub cargo_link: Link,
    pub owner: Owner,
    pub ptype: PieceType,
    pub loc: Loc,
    /// Programmed type of movement.
    pub func: i64,
    /// Hits left.
    pub hits: i32,
    /// Moves made.
    pub moved: i32,
    /// Containing ship.
    pub ship: Option<usize>,
    /// Head of the cargo list.
    pub cargo: Option<usize>,
    /// Count of items on board.
    pub count: i32,
    /// Current range (if applicable).  A C `short`: the 10,000,000 "infinite
    /// range" of ships truncates exactly as it does in C, and the value
    /// wraps instead of overflowing.
    pub range: i16,
}

/// Which of a piece's three links we are talking about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LinkKind {
    Piece,
    Loc,
    Cargo,
}

/// Where the head pointer of a list lives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ListHead {
    /// `game.free_list`
    Free,
    /// `game.user_obj[type]` / `game.comp_obj[type]`
    Obj(Owner, PieceType),
    /// `game.real_map[loc].objp`
    Loc(Loc),
    /// `ship->cargo`
    Cargo(usize),
}

/// Attributes of each kind of piece (constant data, see `data.rs`).
#[derive(Clone, Copy, Debug)]
pub struct PieceAttr {
    /// Character for printing the piece, e.g. `'C'`.
    pub sname: u8,
    pub name: &'static str,
    pub nickname: &'static str,
    pub article: &'static str,
    pub plural: &'static str,
    /// Terrain the piece can pass over, e.g. `".+"`.
    pub terrain: &'static str,
    pub build_time: i32,
    pub strength: i32,
    pub max_hits: i32,
    pub speed: i32,
    pub capacity: i32,
    pub range: i64,
}

/// A large number.
pub const INFINITY: i32 = 10_000_000;

// ---------------------------------------------------------------------------
// Maps

pub const DEFAULT_MAP_WIDTH: i64 = 100;
pub const DEFAULT_MAP_HEIGHT: i64 = 60;
pub const MAX_MAP_DIMENSION: i64 = 1000;
pub const MAX_MAP_SIZE: i64 = 100_000;
pub const MAX_NUM_CITY: i64 = 1000;

pub const MAP_LAND: u8 = b'+';
pub const MAP_SEA: u8 = b'.';
pub const MAP_CITY: u8 = b'*';

/// A cell of the actual map.
#[derive(Clone, Copy, Debug, Default)]
pub struct RealCell {
    /// `MAP_LAND`, `MAP_SEA` or `MAP_CITY`.
    pub contents: u8,
    /// True iff on the board.
    pub on_board: bool,
    /// Index of the city at this location.
    pub city: Option<usize>,
    /// Head of the list of objects at this location.
    pub obj: Option<usize>,
}

/// A cell of one player's world view.
#[derive(Clone, Copy, Debug, Default)]
pub struct ViewCell {
    /// `MAP_LAND`, `MAP_SEA`, `MAP_CITY`, `'A'`, `'a'`, etc.
    pub contents: u8,
    /// Date when last updated.
    pub seen: i64,
}

pub const T_UNKNOWN: i32 = 0;
pub const T_PATH: i32 = 1;
pub const T_LAND: i32 = 2;
pub const T_WATER: i32 = 4;
pub const T_AIR: i32 = T_LAND | T_WATER;

/// Information we maintain for a pathmap.
#[derive(Clone, Copy, Debug, Default)]
pub struct PathCell {
    /// Total cost to get here.
    pub cost: i32,
    /// Incremental cost to get here.
    pub inc_cost: i32,
    /// `T_LAND`, `T_WATER`, `T_UNKNOWN`, `T_PATH`.
    pub terrain: i32,
}

/// A record for counts we obtain when scanning a continent.
#[derive(Clone, Copy, Debug, Default)]
pub struct ScanCounts {
    pub user_cities: i32,
    pub user_objects: [i32; NUM_OBJECTS],
    pub comp_cities: i32,
    pub comp_objects: [i32; NUM_OBJECTS],
    pub size: i32,
    pub unowned_cities: i32,
    pub unexplored: i32,
}

pub const SECTOR_ROWS: i64 = 5;
pub const SECTOR_COLS: i64 = 2;
pub const NUM_SECTORS: i64 = SECTOR_ROWS * SECTOR_COLS;

/// Information we need for finding a path for moving a piece.
#[derive(Clone, Copy, Debug)]
pub struct MoveInfo {
    /// Owner whose cities count as "home".
    pub city_owner: Owner,
    /// List of objectives.
    pub objectives: &'static str,
    /// Weight of each objective.
    pub weights: [i32; 11],
}

/// Special weight: cost for a city building a transport.
pub const W_TT_BUILD: i32 = -1;

/// The `win` field values.
pub const NO_WIN: i32 = 0;
pub const WIPEOUT_WIN: i32 = 1;
pub const RATIO_WIN: i32 = 2;

// ---------------------------------------------------------------------------
// A map-sized array indexed by `Loc`.

/// A `Vec` that can be indexed directly with a [`Loc`].  An out-of-range
/// index (which in C would be undefined behaviour) panics.
#[derive(Clone, Debug, Default)]
pub struct Grid<T>(pub Vec<T>);

impl<T: Clone> Grid<T> {
    pub fn new(n: usize, fill: T) -> Self {
        Grid(vec![fill; n])
    }
}

impl<T> Index<Loc> for Grid<T> {
    type Output = T;
    #[inline]
    fn index(&self, i: Loc) -> &T {
        &self.0[i as usize]
    }
}

impl<T> IndexMut<Loc> for Grid<T> {
    #[inline]
    fn index_mut(&mut self, i: Loc) -> &mut T {
        &mut self.0[i as usize]
    }
}

impl<T> Deref for Grid<T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        &self.0
    }
}

impl<T> DerefMut for Grid<T> {
    fn deref_mut(&mut self) -> &mut [T] {
        &mut self.0
    }
}

/// `strchr(set, c)`: position of `c` in `set`.  Like C, searching for NUL
/// "finds" the terminator.
#[inline]
pub fn chr_index(set: &[u8], c: u8) -> Option<usize> {
    if c == 0 {
        return Some(set.len());
    }
    set.iter().position(|&x| x == c)
}
