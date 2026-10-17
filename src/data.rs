//! Static data (`data.c`).
//!
//! One of our hopes is that changing the types of pieces that exist in the
//! game is mostly a matter of modifying this file.  However, see also the
//! help routine, `types.rs`, and the man page.

use crate::types::*;

/// Piece attributes.  Notice that the Transport is allowed only one hit.
/// In the previous version of this game, the user could easily win simply by
/// building armies and troop transports.  We attempt to alleviate this
/// problem by making transports far more fragile.  We have also increased
/// the range of a fighter from 20 to 30 so that fighters will be somewhat
/// more useful.
///
/// For fighters, the range is set to an even multiple of the speed.  This
/// allows user to move fighter, say, two turns out and two turns back.
pub const PIECE_ATTR: [PieceAttr; NUM_OBJECTS] = [
    PieceAttr {
        sname: b'A',
        name: "army",
        nickname: "army",
        article: "an army",
        plural: "armies",
        terrain: "+",
        build_time: 5,
        strength: 1,
        max_hits: 1,
        speed: 1,
        capacity: 0,
        range: INFINITY as i64,
    },
    PieceAttr {
        sname: b'F',
        name: "fighter",
        nickname: "fighter",
        article: "a fighter",
        plural: "fighters",
        terrain: ".+",
        build_time: 10,
        strength: 1,
        max_hits: 1,
        speed: 8,
        capacity: 0,
        range: 32,
    },
    PieceAttr {
        sname: b'P',
        name: "patrol boat",
        nickname: "patrol",
        article: "a patrol boat",
        plural: "patrol boats",
        terrain: ".",
        build_time: 15,
        strength: 1,
        max_hits: 1,
        speed: 4,
        capacity: 0,
        range: INFINITY as i64,
    },
    PieceAttr {
        sname: b'D',
        name: "destroyer",
        nickname: "destroyer",
        article: "a destroyer",
        plural: "destroyers",
        terrain: ".",
        build_time: 20,
        strength: 1,
        max_hits: 3,
        speed: 2,
        capacity: 0,
        range: INFINITY as i64,
    },
    PieceAttr {
        sname: b'S',
        name: "submarine",
        nickname: "submarine",
        article: "a submarine",
        plural: "submarines",
        terrain: ".",
        build_time: 20,
        strength: 3,
        max_hits: 2,
        speed: 2,
        capacity: 0,
        range: INFINITY as i64,
    },
    PieceAttr {
        sname: b'T',
        name: "troop transport",
        nickname: "transport",
        article: "a troop transport",
        plural: "troop transports",
        terrain: ".",
        build_time: 30,
        strength: 1,
        max_hits: 1,
        speed: 2,
        capacity: 6,
        range: INFINITY as i64,
    },
    PieceAttr {
        sname: b'C',
        name: "aircraft carrier",
        nickname: "carrier",
        article: "an aircraft carrier",
        plural: "aircraft carriers",
        terrain: ".",
        build_time: 30,
        strength: 1,
        max_hits: 8,
        speed: 2,
        capacity: 8,
        range: INFINITY as i64,
    },
    PieceAttr {
        sname: b'B',
        name: "battleship",
        nickname: "battleship",
        article: "a battleship",
        plural: "battleships",
        terrain: ".",
        build_time: 40,
        strength: 2,
        max_hits: 10,
        speed: 2,
        capacity: 0,
        range: INFINITY as i64,
    },
    PieceAttr {
        sname: b'Z',
        name: "satellite",
        nickname: "satellite",
        article: "a satellite",
        plural: "satellites",
        terrain: ".+",
        build_time: 50,
        strength: 0,
        max_hits: 1,
        speed: 10,
        capacity: 0,
        range: 500,
    },
];

/// Names of movement functions, indexed by [`funci`].
pub const FUNC_NAME: [&str; 19] = [
    "none",
    "random",
    "sentry",
    "fill",
    "land",
    "explore",
    "load",
    "attack",
    "load",
    "repair",
    "transport",
    "W",
    "E",
    "D",
    "C",
    "X",
    "Z",
    "A",
    "Q",
];

/// The order in which pieces should be moved.
pub const MOVE_ORDER: [usize; NUM_OBJECTS] = [
    SATELLITE, TRANSPORT, CARRIER, BATTLESHIP, PATROL, SUBMARINE, DESTROYER, ARMY, FIGHTER,
];

/// Types of pieces, in declared order.
pub const TYPE_CHARS: &str = "AFPDSTCBZ";

// Lists of attackable objects if object is adjacent to moving piece.

pub const TT_ATTACK: &str = "T";
pub const ARMY_ATTACK: &str = "O*TACFBSDP";
pub const FIGHTER_ATTACK: &str = "TCFBSDPA";
pub const SHIP_ATTACK: &str = "TCBSDP";

const fn weights(w: &[i32]) -> [i32; 11] {
    let mut out = [0; 11];
    let mut i = 0;
    while i < w.len() {
        out[i] = w[i];
        i += 1;
    }
    out
}

// Define various types of objectives.

/// Water objectives.
pub const TT_EXPLORE: MoveInfo = MoveInfo {
    city_owner: Owner::Comp,
    objectives: " ",
    weights: weights(&[1]),
};
/// Land objectives.
pub const TT_LOAD: MoveInfo = MoveInfo {
    city_owner: Owner::Comp,
    objectives: "$",
    weights: weights(&[1]),
};

// Rationale for 'tt_unload':
//
//      Any continent with four or more cities is extremely attractive,
// and we should grab it quickly.  A continent with three cities is
// fairly attractive, but we are willing to go slightly out of our
// way to find a better continent.  Similarily for two cities on a
// continent.  At one city on a continent, things are looking fairly
// unattractive, and we are willing to go quite a bit out of our way
// to find a better continent.
//
//      Cities marked with a '0' are on continents where we already
// have cities, and these cities will likely fall to our armies anyway,
// so we don't need to dump armies on them unless everything else is
// real far away.  We would prefer to use unloading transports for
// taking cities instead of exploring, but we are willing to explore
// if interesting cities are too far away.
//
//      It has been suggested that continents containing one city
// are not interesting.  Unfortunately, most of the time what the
// computer sees is a single city on a continent next to lots of
// unexplored territory.  So it dumps an army on the continent to
// explore the continent and the army ends up attacking the city
// anyway.  So, we have decided we might as well send the tt to
// the city in the first place and increase the speed with which
// the computer unloads its tts.
pub const TT_UNLOAD: MoveInfo = MoveInfo {
    city_owner: Owner::Comp,
    objectives: "9876543210 ",
    weights: weights(&[1, 1, 1, 1, 1, 1, 11, 21, 41, 101, 61]),
};

// '$' represents loading tt must be first
// 'x' represents tt producing city
// '0' represnets explorable territory

/// Land objectives.
pub const ARMY_FIGHT: MoveInfo = MoveInfo {
    city_owner: Owner::Comp,
    objectives: "O*TA ",
    weights: weights(&[1, 1, 1, 1, 11]),
};
/// Water objectives.
pub const ARMY_LOAD: MoveInfo = MoveInfo {
    city_owner: Owner::Comp,
    objectives: "$x",
    weights: weights(&[1, W_TT_BUILD]),
};
pub const FIGHTER_FIGHT: MoveInfo = MoveInfo {
    city_owner: Owner::Comp,
    objectives: "TCFBSDPA ",
    weights: weights(&[1, 1, 5, 5, 5, 5, 5, 5, 9]),
};
pub const SHIP_FIGHT: MoveInfo = MoveInfo {
    city_owner: Owner::Comp,
    objectives: "TCBSDP ",
    weights: weights(&[1, 1, 3, 3, 3, 3, 21]),
};
pub const SHIP_REPAIR: MoveInfo = MoveInfo {
    city_owner: Owner::Comp,
    objectives: "X",
    weights: weights(&[1]),
};

pub const USER_ARMY: MoveInfo = MoveInfo {
    city_owner: Owner::User,
    objectives: " ",
    weights: weights(&[1]),
};
pub const USER_ARMY_ATTACK: MoveInfo = MoveInfo {
    city_owner: Owner::User,
    objectives: "*Xa ",
    weights: weights(&[1, 1, 1, 12]),
};
pub const USER_FIGHTER: MoveInfo = MoveInfo {
    city_owner: Owner::User,
    objectives: " ",
    weights: weights(&[1]),
};
pub const USER_SHIP: MoveInfo = MoveInfo {
    city_owner: Owner::User,
    objectives: " ",
    weights: weights(&[1]),
};
pub const USER_SHIP_REPAIR: MoveInfo = MoveInfo {
    city_owner: Owner::User,
    objectives: "O",
    weights: weights(&[1]),
};

// Various help texts.
//
// NOTE: as in the C original, the `*_LINES` counts are one smaller than the
// number of strings in `HELP_USER` and `HELP_EDIT`, so the final "?:" line of
// those two texts is never shown.  This is preserved.

pub const HELP_CMD: [&str; 19] = [
    "COMMAND MODE",
    "Auto:     enter automove mode",
    "City:     give city to computer",
    "Date:     print round",
    "Examine:  examine enemy map",
    "File:     print map to file",
    "Give:     give move to computer",
    "Help:     display this text",
    "J:        enter edit mode",
    "Move:     make a move",
    "N:        give N moves to computer",
    "Print:    print a sector",
    "Quit:     quit game",
    "Restore:  restore game",
    "Save:     save game",
    "Trace:    save movie in empmovie.dat",
    "Watch:    watch movie",
    "Zoom:     display compressed map",
    "<ctrl-L>: redraw screen",
];
pub const CMD_LINES: usize = 19;

pub const HELP_USER: [&str; 23] = [
    "USER MODE",
    "QWE",
    "A D       movement directions",
    "ZXC",
    "<space>:  sit",
    "Build:    change city production",
    "Fill:     set func to fill",
    "Grope:    set func to explore",
    "Help:     display this text",
    "I <dir>:  set func to dir",
    "J:        enter edit mode",
    "Kill:     set func to awake",
    "Land:     set func to land",
    "Out:      leave automove mode",
    "Print:    redraw screen",
    "Random:   set func to random",
    "Sentry:   set func to sentry",
    "Transport:set func to transport",
    "Upgrade:  set func to repair",
    "V <piece> <func>:  set city func",
    "Y:        set func to attack",
    "<ctrl-L>: redraw screen",
    "?:        describe piece",
];
pub const USER_LINES: usize = 22;

pub const HELP_EDIT: [&str; 23] = [
    "EDIT MODE",
    "QWE",
    "A D       movement directions",
    "ZXC",
    "Build:    change city production",
    "Fill:     set func to fill",
    "Grope:    set func to explore",
    "Help:     display this text",
    "I <dir>:  set func to dir",
    "J:        show all city's production",
    "Kill:     set func to awake",
    "Land:     set func to land",
    "Mark:     mark piece",
    "N:        set dest for marked piece",
    "Out:      exit edit mode",
    "Print:    print sector",
    "Random:   set func to random",
    "Sentry:   set func to sentry",
    "Upgrade:  set func to repair",
    "V <piece> <func>:  set city func",
    "Y:        set func to attack",
    "<ctrl-L>: redraw screen",
    "?:        describe piece",
];
pub const EDIT_LINES: usize = 22;

/// The character a city shows as on a view map, indexed by [`Owner`].
pub const CITY_CHAR: [u8; 3] = [MAP_CITY, b'O', b'X'];

/// Zoomed-map priority list: earlier characters win a compressed cell.
pub const ZOOM_LIST: &[u8] = b"XO*tcbsdpfaTCBSDPFAzZ+. ";
