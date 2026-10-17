//! Routines to initialize, save, and restore a game (`game.c`).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};

use crate::data::*;
use crate::state::{Game, World};
use crate::types::*;

const MAX_HEIGHT: usize = 999; // highest height

/// Most continents we will allow.
const MAX_CONT: usize = 10;

/// A continent.
#[derive(Clone, Default)]
struct Cont {
    /// Value of continent.
    value: i64,
    /// Number of cities.
    ncity: usize,
    /// Cities on the continent.
    cityp: Vec<usize>,
}

#[derive(Clone, Copy, Default)]
struct Pair {
    /// Value of pair for user.
    value: i64,
    /// Index to user continent.
    user_cont: usize,
    /// Index to computer continent.
    comp_cont: usize,
}

/// State of the continent search done by `select_cities` (file-scope statics
/// in `game.c`).
struct ContSearch {
    ncont: usize,
    cont_tab: Vec<Cont>,
    rank_tab: [usize; MAX_CONT],
    pair_tab: Vec<Pair>,
    marked: Vec<bool>,
    land: Vec<Loc>,
    ncity: i64,
    nland: i64,
    nshore: i64,
}

// Save-file format identifiers.
const SAVE_MAGIC: &[u8; 11] = b"EMPIRE-SAVE";
const SAVE_VERSION: u32 = 3;
const SAVE_FLAG_TORUS: u32 = 0x0000_0001;
const SAVE_KNOWN_FLAGS: u32 = SAVE_FLAG_TORUS;

// ---------------------------------------------------------------------------
// Little-endian helpers.

struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.u32(v as u32);
    }
    fn i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
}

/// Reader over a byte slice.  `None` means "Saved file is too short".
struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        if self.data.len() - self.pos < n {
            eprintln!("Saved file is too short.");
            return None;
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn i32(&mut self) -> Option<i32> {
        self.u32().map(|v| v as i32)
    }
    fn i64(&mut self) -> Option<i64> {
        self.take(8)
            .map(|b| i64::from_le_bytes(b.try_into().unwrap()))
    }
}

/// A piece as read from a save file, before validation.
#[derive(Clone, Copy, Default)]
struct RawObj {
    owner: i32,
    ty: i32,
    loc: i32,
    func: i64,
    hits: i32,
    moved: i32,
    count: i32,
    range: i32,
}

/// A city as read from a save file, before validation.
#[derive(Clone, Copy, Default)]
struct RawCity {
    loc: i32,
    owner: u8,
    work: i64,
    prod: u8,
    func: [i64; NUM_OBJECTS],
}

/// The staging copy of a game (`gamestate_t` in `restore_game`).
struct Staged {
    date: i64,
    automove: bool,
    resigned: bool,
    debug: bool,
    win: i32,
    save_movie: bool,
    user_score: i32,
    comp_score: i32,
    tflag: bool,
    real_contents: Vec<u8>,
    real_on_board: Vec<u8>,
    comp_map: Vec<ViewCell>,
    user_map: Vec<ViewCell>,
    city: Vec<RawCity>,
    object: Vec<RawObj>,
}

// ---------------------------------------------------------------------------

impl Game {
    /// Initialize a new game.  Here we generate a new random map, put cities
    /// on the map, select cities for each opponent, and zero out the lists of
    /// pieces on the board.
    pub fn init_game(&mut self) {
        self.ui.kill_display(); // nothing on screen
        let w = &mut self.w;
        w.automove = false;
        w.resigned = false;
        w.debug = false;
        w.print_debug = false;
        w.print_vmap = 0;
        w.trace_pmap = false;
        w.save_movie = false;
        w.win = NO_WIN;
        w.date = 0; // no date yet
        w.user_score = 0;
        w.comp_score = 0;

        for i in 0..w.map_size {
            w.user_map[i] = ViewCell {
                contents: b' ',
                seen: 0,
            }; // nothing seen yet
            w.comp_map[i] = ViewCell {
                contents: b' ',
                seen: 0,
            };
        }
        w.user_obj = [None; NUM_OBJECTS];
        w.comp_obj = [None; NUM_OBJECTS];
        w.free_list = None; // nothing free yet
        for i in 0..LIST_SIZE {
            // for each object
            w.object[i].hits = 0; // mark object as dead
            w.object[i].owner = Owner::Unowned;
            w.link(ListHead::Free, i, LinkKind::Piece);
        }

        self.make_map(); // make land and water

        loop {
            for i in 0..self.w.map_size {
                // remove cities
                let c = &mut self.w.real_map[i];
                if c.contents == MAP_CITY {
                    c.contents = MAP_LAND; // land
                }
                // The C original leaves a stale city pointer behind here;
                // clearing it is not observable but keeps the map honest.
                c.city = None;
            }
            self.place_cities(); // place cities on real_map
            if self.select_cities() {
                break; // choose a city for each player
            }
        }
    }

    /// Create a map.  To do this, we first randomly assign heights to each
    /// map location.  Then we smooth these heights.  The more we smooth, the
    /// better the land and water will clump together.  Then we decide how
    /// high the land will be.  We attempt to choose enough land to meet some
    /// required percentage.
    ///
    /// There are two parameters to this algorithm: the amount we will smooth,
    /// and the ratio of land to water.  The user can provide these numbers at
    /// program start up.
    fn make_map(&mut self) {
        let size = self.w.map_size;
        let n = size as usize;
        let mut height: [Vec<i64>; 2] = [vec![0; n], vec![0; n]];

        for i in 0..n {
            // fill real_map with random sand
            height[0][i] = self.irand(MAX_HEIGHT as i64);
        }

        let w = &mut self.w;
        let mut from = 0;
        let mut to = 1;
        for _ in 0..w.smooth {
            // smooth the real_map
            for j in 0..size {
                let mut sum = height[from][j as usize];
                for k in 0..8 {
                    let mut loc = j + w.dir_offset[k];

                    // edges get smoothed in a wierd fashion
                    if loc < 0 || loc >= size {
                        loc = j;
                    }
                    sum += height[from][loc as usize];
                }
                height[to][j as usize] = sum / 9;
            }
            std::mem::swap(&mut to, &mut from); // swap to and from
        }

        // Count playable cells at each height.
        let mut height_count = vec![0i64; MAX_HEIGHT + 1];
        let mut playable: i64 = 0;
        for i in 0..size {
            let j = w.loc_col(i);
            let k = w.loc_row(i);
            let on = !(j == 0 || j == w.map_width - 1 || k == 0 || k == w.map_height - 1);
            w.real_map[i].on_board = on;
            if on {
                height_count[height[from][i as usize] as usize] += 1;
                playable += 1;
            }
        }

        // Find the water line, leaving enough playable land for every city.
        let mut target_water = playable * w.water_ratio as i64 / 100;
        if target_water > playable - w.num_city as i64 {
            target_water = playable - w.num_city as i64;
        }
        let mut water_line = MAX_HEIGHT as i64;
        let mut sum: i64 = 0;
        for (i, &cnt) in height_count.iter().enumerate() {
            if sum + cnt >= target_water {
                water_line = i as i64;
                break;
            }
            sum += cnt;
        }
        let water_at_line = target_water - sum;

        // Mark cells below the water line and collect cells tied at the line.
        let mut land: Vec<Loc> = Vec::new();
        for i in 0..size {
            let h = height[from][i as usize];
            if !w.real_map[i].on_board || h < water_line {
                w.real_map[i].contents = MAP_SEA;
            } else {
                w.real_map[i].contents = MAP_LAND;
                if h == water_line {
                    land.push(i);
                }
            }

            w.real_map[i].obj = None; // nothing in cell yet
            w.real_map[i].city = None;
        }
        let sum = land.len() as i64;

        // Randomly split equal-height cells to hit the requested ratio exactly.
        for i in 0..water_at_line {
            let choice = i + self.irand(sum - i);
            let selected = land[choice as usize];

            land[choice as usize] = land[i as usize];
            land[i as usize] = selected;
            self.w.real_map[selected].contents = MAP_SEA;
        }
    }

    /// Randomly place cities on the land.  There is a minimum distance that
    /// should exist between cities.  We maintain a list of acceptable land
    /// cells on which a city may be placed.  We randomly choose elements from
    /// this list until all the cities are placed.  After each choice of a
    /// land cell for a city, we remove land cells which are too close to the
    /// city.
    fn place_cities(&mut self) {
        let mut land: Vec<Loc> = Vec::new(); // nothing in land array yet
        let mut placed: usize = 0; // nothing placed yet
        while placed < self.w.num_city {
            while land.is_empty() {
                self.regen_land(&mut land, placed);
            }
            let i = self.irand(land.len() as i64); // select random piece of land
            let loc = land[i as usize];

            let c = &mut self.w.city[placed];
            c.loc = loc;
            c.owner = Owner::Unowned;
            c.work = 0;
            c.prod = None;
            c.func = [NOFUNC; NUM_OBJECTS]; // no function
            self.w.real_map[loc].contents = MAP_CITY;
            self.w.real_map[loc].city = Some(placed);
            placed += 1;

            // Now remove any land too close to selected land.
            self.w.remove_land(&mut land, loc);
        }
    }

    /// When we run out of available land, we recreate our land list.  We put
    /// all land in the list, decrement the `min_city_dist`, and then remove
    /// any land which is too close to a city.
    fn regen_land(&mut self, land: &mut Vec<Loc>, placed: usize) {
        land.clear();
        for i in 0..self.w.map_size {
            if self.w.real_map[i].on_board && self.w.real_map[i].contents == MAP_LAND {
                land.push(i); // remember piece of land
            }
        }
        if placed > 0 {
            // don't decrement 1st time
            self.w.min_city_dist -= 1;
            assert!(self.w.min_city_dist >= 0);
        }
        for i in 0..placed {
            // for each placed city
            let loc = self.w.city[i].loc;
            self.w.remove_land(land, loc);
        }
    }

    /// Here we select the cities for the user and the computer.  Our choice
    /// of cities will be heavily dependent on the difficulty level the user
    /// desires.
    ///
    /// Our algorithm will not guarantee that either player will eventually be
    /// able to move armies to any continent on the map.  There may be
    /// continents which are unreachable by sea.  Consider the case of an
    /// island in a lake.  If the lake has no shore cities, then there is no
    /// way for a boat to reach the island.  Our hope is that there will be
    /// enough water on the map, or enough land, and that there will be enough
    /// cities, to make this case extremely rare.
    ///
    /// First we make a list of continents which contain at least two cities,
    /// one or more of which is on the coast.  If there are no such
    /// continents, we return false, and our caller should decide again where
    /// cities should be placed on the map.  While making this list, we will
    /// rank the continents.  Our ranking is based on the thought that shore
    /// cities are better than inland cities, that any city is very
    /// important, and that the land area of a continent is mildly important.
    /// Usually, we expect every continent to have a different ranking.  It
    /// will be unusual to have two continents with the same land area, the
    /// same number of shore cities, and the same number of inland cities.
    /// When this is not the case, the first city encountered will be given
    /// the highest rank.
    ///
    /// We then rank pairs of continents.  We tell the user the number of
    /// different ranks, and ask the user what rank they want to use.  This is
    /// how the user specifies the difficulty level.  Using that pair, we have
    /// now decided on a continent for each player.  We now choose a random
    /// city on each continent, making sure the cities are not the same.
    fn select_cities(&mut self) -> bool {
        let mut cs = ContSearch {
            ncont: 0,
            cont_tab: vec![Cont::default(); MAX_CONT],
            rank_tab: [0; MAX_CONT],
            pair_tab: vec![Pair::default(); MAX_CONT * MAX_CONT],
            marked: vec![false; self.w.map_size as usize],
            land: vec![0; self.w.map_size as usize],
            ncity: 0,
            nland: 0,
            nshore: 0,
        };

        self.w.find_cont(&mut cs); // find and rank the continents
        if cs.ncont == 0 {
            return false; // there are no good continents
        }
        cs.make_pair(); // create list of ranked pairs

        let n = cs.ncont as i32;
        let pair = self.ui.get_range(
            &format!(
                "Choose a difficulty level where 0 is easy and {} is hard: ",
                n * n - 1
            ),
            0,
            n * n - 1,
        );
        let comp_cont = cs.pair_tab[pair as usize].comp_cont;
        let user_cont = cs.pair_tab[pair as usize].user_cont;

        let compi = self.irand(cs.cont_tab[comp_cont].ncity as i64);
        let compp = cs.cont_tab[comp_cont].cityp[compi as usize];

        let userp = loop {
            // select different user city
            let useri = self.irand(cs.cont_tab[user_cont].ncity as i64);
            let u = cs.cont_tab[user_cont].cityp[useri as usize];
            if u != compp {
                break u;
            }
        };

        let uloc = self.w.city[userp].loc;
        let d = self.ldisp(uloc);
        self.ui.topmsg(1, &format!("Your city is at {}.", d));
        self.ui.delay(); // let user see output before we set_prod

        // update city and map
        self.w.city[compp].owner = Owner::Comp;
        self.w.city[compp].prod = Some(PieceType::Army);
        self.w.city[compp].work = 0;
        let cloc = self.w.city[compp].loc;
        self.scan(Owner::Comp, cloc);

        self.w.city[userp].owner = Owner::User;
        self.w.city[userp].work = 0;
        self.scan(Owner::User, uloc);
        self.set_prod(userp);
        true
    }

    // -----------------------------------------------------------------------
    // Saving and restoring

    /// Save a game.  We save the game in the save file.  If we cannot save
    /// the game, we will tell the user why.
    pub fn save_game(&mut self) {
        let w = &self.w;
        let mut out = Writer {
            buf: Vec::with_capacity(64 + w.map_size as usize * 20 + LIST_SIZE * 36),
        };

        out.buf.extend_from_slice(SAVE_MAGIC);
        out.u32(SAVE_VERSION);
        out.u32(w.map_width as u32);
        out.u32(w.map_height as u32);
        out.u32(w.map_size as u32);
        out.u32(w.num_city as u32);
        out.u32(LIST_SIZE as u32);
        out.u32(NUM_OBJECTS as u32);
        out.u32(if w.tflag { SAVE_FLAG_TORUS } else { 0 });

        out.i64(w.date);
        out.u8(w.automove as u8);
        out.u8(w.resigned as u8);
        out.u8(w.debug as u8);
        out.i32(w.win);
        out.u8(w.save_movie as u8);
        out.i32(w.user_score);
        out.i32(w.comp_score);

        for i in 0..w.map_size {
            out.u8(w.real_map[i].contents);
            out.u8(w.real_map[i].on_board as u8);
        }

        for i in 0..w.map_size {
            out.u8(w.comp_map[i].contents);
            out.i64(w.comp_map[i].seen);
        }
        for i in 0..w.map_size {
            out.u8(w.user_map[i].contents);
            out.i64(w.user_map[i].seen);
        }

        for c in &w.city {
            out.i32(c.loc as i32);
            out.u8(c.owner as u8);
            out.i64(c.work);
            out.u8(c.prod.map_or(0xff, |p| p.idx() as u8));
            for j in 0..NUM_OBJECTS {
                out.i64(c.func[j]);
            }
        }

        for o in &w.object {
            out.i32(o.owner as i32);
            out.i32(o.ptype.idx() as i32);
            out.i32(o.loc as i32);
            out.i64(o.func);
            out.i32(o.hits);
            out.i32(o.moved);
            out.i32(o.count);
            out.i32(o.range as i32);
        }

        let ok = write_atomically(&w.savefile, &out.buf);
        if ok {
            self.ui.topmsg(3, "Game saved.");
        } else {
            self.ui.topmsg(3, "Save failed.");
        }
    }

    /// Recover a saved game from the save file.  The live game is not
    /// modified unless the entire save parses and validates.
    pub fn restore_game(&mut self) -> bool {
        let mut data = Vec::new();
        match File::open(&self.w.savefile).and_then(|mut f| f.read_to_end(&mut data)) {
            Ok(_) => {}
            Err(e) => {
                eprintln!("Cannot open saved game: {}", e);
                return false;
            }
        }

        let staged = match self.read_staged(&data) {
            Some(s) => s,
            None => return false,
        };
        if !self.validate_staged(&staged) {
            return false;
        }
        self.install_staged(&staged);
        self.ui.update_display_size(&self.w);
        self.ui.kill_display(); // what we had is no longer good
        self.ui.topmsg(3, "Game restored from save file.");
        true
    }

    fn read_staged(&self, data: &[u8]) -> Option<Staged> {
        let w = &self.w;
        let mut r = Reader { data, pos: 0 };

        let magic = r.take(SAVE_MAGIC.len())?;
        if magic != SAVE_MAGIC {
            eprintln!("Saved file has unknown format.");
            return None;
        }
        let version = r.u32()?;
        if version != SAVE_VERSION {
            eprintln!("Saved file version {} is not supported.", version);
            return None;
        }

        let map_width = r.u32()?;
        let map_height = r.u32()?;
        let map_size = r.u32()?;
        let num_city = r.u32()?;
        let list_size = r.u32()?;
        let num_objects = r.u32()?;
        let feature_flags = r.u32()?;

        if feature_flags & !SAVE_KNOWN_FLAGS != 0 {
            eprintln!("Saved file uses unsupported feature flags.");
            return None;
        }

        if map_width as i64 != w.map_width
            || map_height as i64 != w.map_height
            || map_size as i64 != w.map_size
        {
            eprintln!(
                "Saved file map is {}x{} (size {}); current geometry is {}x{} (size {}).",
                map_width, map_height, map_size, w.map_width, w.map_height, w.map_size
            );
            return None;
        }
        if num_city as usize != w.num_city
            || list_size as usize != LIST_SIZE
            || num_objects as usize != NUM_OBJECTS
        {
            eprintln!(
                "Saved file uses different limits (cities {}, objects {}, list {}).",
                num_city, num_objects, list_size
            );
            return None;
        }

        let n = w.map_size as usize;
        let mut s = Staged {
            date: 0,
            automove: false,
            resigned: false,
            debug: false,
            win: 0,
            save_movie: false,
            user_score: 0,
            comp_score: 0,
            tflag: feature_flags & SAVE_FLAG_TORUS != 0,
            real_contents: vec![0; n],
            real_on_board: vec![0; n],
            comp_map: vec![ViewCell::default(); n],
            user_map: vec![ViewCell::default(); n],
            city: vec![RawCity::default(); w.num_city],
            object: vec![RawObj::default(); LIST_SIZE],
        };

        s.date = r.i64()?;
        s.automove = r.u8()? != 0;
        s.resigned = r.u8()? != 0;
        s.debug = r.u8()? != 0;
        s.win = r.i32()?;
        s.save_movie = r.u8()? != 0;
        s.user_score = r.i32()?;
        s.comp_score = r.i32()?;

        for i in 0..n {
            s.real_contents[i] = r.u8()?;
            s.real_on_board[i] = r.u8()?;
        }
        for i in 0..n {
            s.comp_map[i].contents = r.u8()?;
            s.comp_map[i].seen = r.i64()?;
        }
        for i in 0..n {
            s.user_map[i].contents = r.u8()?;
            s.user_map[i].seen = r.i64()?;
        }

        for c in s.city.iter_mut() {
            c.loc = r.i32()?;
            c.owner = r.u8()?;
            c.work = r.i64()?;
            c.prod = r.u8()?;
            for j in 0..NUM_OBJECTS {
                c.func[j] = r.i64()?;
            }
        }

        for o in s.object.iter_mut() {
            o.owner = r.i32()?;
            o.ty = r.i32()?;
            o.loc = r.i32()?;
            o.func = r.i64()?;
            o.hits = r.i32()?;
            o.moved = r.i32()?;
            o.count = r.i32()?;
            o.range = r.i32()?;
        }
        Some(s)
    }

    fn validate_staged(&self, s: &Staged) -> bool {
        let w = &self.w;
        let n = w.map_size as usize;
        let mut city_seen = vec![false; n];
        let mut cargo_balance = vec![0i32; n * 4];

        for i in 0..w.map_size {
            let row = w.loc_row(i);
            let col = w.loc_col(i);
            let expected_on_board =
                row > 0 && row < w.map_height - 1 && col > 0 && col < w.map_width - 1;
            let u = i as usize;

            if (s.real_on_board[u] != 0) != expected_on_board
                || s.real_on_board[u] > 1 && false
                || !matches!(s.real_contents[u], MAP_LAND | MAP_SEA | MAP_CITY)
            {
                eprintln!("Saved file has invalid map data.");
                return false;
            }
        }

        for c in &s.city {
            let prod = c.prod;
            if c.loc < 0
                || c.loc as i64 >= w.map_size
                || s.real_on_board[c.loc as usize] == 0
                || city_seen[c.loc as usize]
                || s.real_contents[c.loc as usize] != MAP_CITY
                || c.owner > 2
                || (prod != 0xff && prod as usize >= NUM_OBJECTS)
            {
                eprintln!("Saved file has invalid city data.");
                return false;
            }
            city_seen[c.loc as usize] = true;
        }

        for i in 0..n {
            if (s.real_contents[i] == MAP_CITY) != city_seen[i] {
                eprintln!("Saved file has inconsistent city data.");
                return false;
            }
        }

        for o in &s.object {
            if !(0..=2).contains(&o.owner) {
                eprintln!("Saved file has invalid object owner.");
                return false;
            }
            if o.hits < 0 || o.count < 0 || (o.owner == 0 && o.hits != 0) {
                eprintln!("Saved file has invalid object data.");
                return false;
            }
            if o.hits == 0 {
                continue;
            }
            if o.ty < 0
                || o.ty as usize >= NUM_OBJECTS
                || o.loc < 0
                || o.loc as i64 >= w.map_size
                || s.real_on_board[o.loc as usize] == 0
            {
                eprintln!("Saved file has invalid object data.");
                return false;
            }
            let ty = o.ty as usize;
            if ty == SATELLITE && !crate::object::valid_satellite_func(o.func) {
                eprintln!("Saved file has invalid satellite movement.");
                return false;
            }
            let cargo_kind: Option<usize> = if ty == TRANSPORT {
                Some(0)
            } else if ty == CARRIER {
                Some(1)
            } else if o.count != 0 {
                eprintln!("Saved file has invalid cargo data.");
                return false;
            } else {
                None
            };
            let loc = o.loc as usize;
            if let Some(kind) = cargo_kind {
                let pt = PieceType::from_index(ty).unwrap();
                if o.count > crate::object::obj_capacity_for(pt, o.hits) {
                    eprintln!("Saved file has invalid cargo data.");
                    return false;
                }
                let slot = (o.owner as usize - 1) * 2 + kind;
                cargo_balance[slot * n + loc] -= o.count;
            } else if ty == ARMY || ty == FIGHTER {
                let kind = if ty == ARMY { 0 } else { 1 };
                let slot = (o.owner as usize - 1) * 2 + kind;
                cargo_balance[slot * n + loc] += 1;
            }
        }

        if cargo_balance.iter().any(|&b| b < 0) {
            eprintln!("Saved file has inconsistent cargo data.");
            return false;
        }
        true
    }

    fn install_staged(&mut self, s: &Staged) {
        let w = &mut self.w;

        w.date = s.date;
        w.automove = s.automove;
        w.resigned = s.resigned;
        w.debug = s.debug;
        w.win = s.win;
        w.save_movie = s.save_movie;
        w.user_score = s.user_score;
        w.comp_score = s.comp_score;
        w.tflag = s.tflag;

        for i in 0..w.map_size {
            let u = i as usize;
            let c = &mut w.real_map[i];
            c.contents = s.real_contents[u];
            c.on_board = s.real_on_board[u] != 0;
            c.city = None;
            c.obj = None;
        }
        w.comp_map.copy_from_slice(&s.comp_map);
        w.user_map.copy_from_slice(&s.user_map);
        for (dst, src) in w.city.iter_mut().zip(&s.city) {
            dst.loc = src.loc as Loc;
            dst.owner = Owner::from_i32(src.owner as i32).unwrap_or_default();
            dst.work = src.work;
            dst.prod = if src.prod == 0xff {
                None
            } else {
                PieceType::from_index(src.prod as usize)
            };
            dst.func = src.func;
        }

        w.free_list = None;
        w.comp_obj = [None; NUM_OBJECTS];
        w.user_obj = [None; NUM_OBJECTS];
        for (dst, src) in w.object.iter_mut().zip(&s.object) {
            dst.owner = Owner::from_i32(src.owner).unwrap_or_default();
            dst.ptype = PieceType::from_i32(src.ty).unwrap_or_default();
            dst.loc = src.loc as Loc;
            dst.func = src.func;
            dst.hits = src.hits;
            dst.moved = src.moved;
            dst.count = src.count;
            dst.range = src.range as i16;
            dst.loc_link = Link::default();
            dst.cargo_link = Link::default();
            dst.piece_link = Link::default();
            dst.ship = None;
            dst.cargo = None;
        }

        for i in 0..w.num_city {
            let loc = w.city[i].loc;
            w.real_map[loc].city = Some(i);
        }
        for i in 0..LIST_SIZE {
            let (owner, hits, ptype, loc) = {
                let o = &w.object[i];
                (o.owner, o.hits, o.ptype, o.loc)
            };
            if owner == Owner::Unowned || hits == 0 {
                w.link(ListHead::Free, i, LinkKind::Piece);
            } else {
                w.link(ListHead::Obj(owner, ptype), i, LinkKind::Piece);
                w.link(ListHead::Loc(loc), i, LinkKind::Loc);
            }
        }
        for (owner, ship_t, cargo_t) in [
            (Owner::User, PieceType::Transport, PieceType::Army),
            (Owner::User, PieceType::Carrier, PieceType::Fighter),
            (Owner::Comp, PieceType::Transport, PieceType::Army),
            (Owner::Comp, PieceType::Carrier, PieceType::Fighter),
        ] {
            assert!(w.read_embark(w.list_head(owner, ship_t), cargo_t));
        }
    }

    // -----------------------------------------------------------------------
    // Movies

    /// Save a movie screen.  For each cell on the board, we write out the
    /// character that would appear on either the user's or the computer's
    /// screen.  This information is appended to `empmovie.dat`.
    pub fn save_movie_screen(&mut self) {
        let w = &self.w;
        let mut mapbuf = vec![0u8; w.map_size as usize];

        for i in 0..w.map_size {
            mapbuf[i as usize] = if let Some(c) = w.real_map[i].city {
                CITY_CHAR[w.city[c].owner as usize]
            } else {
                match w.find_obj_at_loc(i) {
                    None => w.real_map[i].contents,
                    Some(p) => {
                        let p = &w.object[p];
                        let ch = PIECE_ATTR[p.ptype.idx()].sname;
                        if p.owner == Owner::User {
                            ch
                        } else {
                            ch.to_ascii_lowercase()
                        }
                    }
                }
            };
        }

        let mut f = match OpenOptions::new()
            .create(true)
            .append(true)
            .open("empmovie.dat")
        {
            Ok(f) => f,
            Err(e) => {
                eprintln!("Cannot open empmovie.dat: {}", e);
                return;
            }
        };
        if let Err(e) = f.write_all(&mapbuf) {
            eprintln!("Write to save file failed: {}", e);
        }
    }

    /// Replay a movie.  We read each buffer from the file and print it using
    /// a zoomed display.
    pub fn replay_movie(&mut self) {
        let mut f = match File::open("empmovie.dat") {
            Ok(f) => f,
            Err(e) => {
                eprintln!("Cannot open empmovie.dat: {}", e);
                return;
            }
        };
        let size = self.w.map_size as usize;
        let mut mapbuf = vec![0u8; size];
        let mut round = 0;
        self.ui.clear_screen();
        loop {
            let bytes = match read_full(&mut f, &mut mapbuf) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("Cannot read empmovie.dat: {}", e);
                    break;
                }
            };
            if bytes != size {
                if bytes != 0 {
                    eprintln!("Ignoring incomplete final movie frame.");
                }
                break;
            }
            round += 1;

            self.stat_display(&mapbuf, round);

            let w = &self.w;
            let row_inc = (w.map_height + self.ui.lines - NUMTOPS - 1) / (self.ui.lines - NUMTOPS);
            let col_inc = (w.map_width + self.ui.cols - 1) / (self.ui.cols - 1);

            let mut r = 0;
            while r < w.map_height {
                let mut c = 0;
                while c < w.map_width {
                    self.ui.print_movie_cell(w, &mapbuf, r, c, row_inc, col_inc);
                    c += col_inc;
                }
                r += row_inc;
            }

            self.ui.redisplay();
            self.ui.delay();
        }
    }

    /// Display statistics about the game.  At the top of the screen we print:
    ///
    /// ```text
    /// nn O  nn A  nn F  nn P  nn D  nn S  nn T  nn C  nn B  nn Z  xxxxx
    /// nn X  nn a  nn f  nn p  nn d  nn s  nn t  nn c  nn b  nn z  xxxxx
    /// ```
    ///
    /// There may be objects in cities and boats that aren't displayed.  The
    /// "xxxxx" field is the cumulative cost of building the hardware.
    fn stat_display(&mut self, mbuf: &[u8], round: i64) {
        // in declared order, with city first
        const PIECES: &[u8] = b"OAFPDSTCBZXafpdstcbz";
        let mut counts = [0i32; 2 * NUM_OBJECTS + 2];

        for &b in mbuf {
            if let Some(p) = chr_index(PIECES, b) {
                if p < PIECES.len() {
                    counts[p] += 1;
                }
            }
        }
        let mut user_cost = 0;
        for i in 1..=NUM_OBJECTS {
            user_cost += counts[i] * PIECE_ATTR[i - 1].build_time;
        }

        let mut comp_cost = 0;
        for i in NUM_OBJECTS + 2..=2 * NUM_OBJECTS + 1 {
            comp_cost += counts[i] * PIECE_ATTR[i - NUM_OBJECTS - 2].build_time;
        }

        for i in 0..=NUM_OBJECTS {
            self.ui.pos_str(
                1,
                i as i64 * 6,
                &format!("{:2} {}  ", counts[i], PIECES[i] as char),
            );
            self.ui.pos_str(
                2,
                i as i64 * 6,
                &format!(
                    "{:2} {}  ",
                    counts[i + NUM_OBJECTS + 1],
                    PIECES[i + NUM_OBJECTS + 1] as char
                ),
            );
        }
        let i = NUM_OBJECTS as i64 + 1;

        self.ui.pos_str(1, i * 6, &format!("{:5}", user_cost));
        self.ui.pos_str(2, i * 6, &format!("{:5}", comp_cost));
        self.ui
            .pos_str(0, 0, &format!("Round {:3}", (round + 1) / 2));
    }
}

// ---------------------------------------------------------------------------
// World helpers used while generating a game and restoring one.

impl World {
    /// Remove land that is too close to a city.
    fn remove_land(&self, land: &mut Vec<Loc>, loc: Loc) {
        land.retain(|&l| self.dist(loc, l) >= self.min_city_dist);
    }

    /// Find all continents with 2 cities or more, one of which must be a
    /// shore city.  We rank the continents.
    fn find_cont(&self, cs: &mut ContSearch) {
        cs.marked.iter_mut().for_each(|m| *m = false); // nothing marked yet
        cs.ncont = 0; // no continents found yet
        let mut mapi: Loc = 0;

        while cs.ncont < MAX_CONT {
            if !self.find_next(cs, &mut mapi) {
                return; // all found
            }
        }
    }

    /// Find the next continent and insert it in the rank table.  If there
    /// are no more continents, we return false.
    fn find_next(&self, cs: &mut ContSearch, mapi: &mut Loc) -> bool {
        loop {
            if *mapi >= self.map_size {
                return false;
            }

            if !self.real_map[*mapi].on_board
                || cs.marked[*mapi as usize]
                || self.real_map[*mapi].contents == MAP_SEA
            {
                *mapi += 1;
            } else if self.good_cont(cs, *mapi) {
                let n = cs.ncont;
                cs.rank_tab[n] = n; // insert cont in rank tab
                let val = cs.cont_tab[n].value;

                let mut i = n;
                while i > 0 {
                    // bubble up new rank
                    if val > cs.cont_tab[cs.rank_tab[i - 1]].value {
                        cs.rank_tab[i] = cs.rank_tab[i - 1];
                        cs.rank_tab[i - 1] = n;
                    } else {
                        break;
                    }
                    i -= 1;
                }
                cs.ncont += 1; // count continents
                return true;
            }
        }
    }

    /// Map out the current continent.  We mark every piece of land on the
    /// continent, count the cities, shore cities, and land area of the
    /// continent.  If the continent contains 2 cities and a shore city, we
    /// set the value of the continent and return true.  Otherwise we return
    /// false.
    fn good_cont(&self, cs: &mut ContSearch, mapi: Loc) -> bool {
        cs.ncity = 0; // nothing seen yet
        cs.nland = 0;
        cs.nshore = 0;
        let n = cs.ncont;
        cs.cont_tab[n].cityp.clear();

        self.mark_cont(cs, mapi);

        if cs.nshore < 1 || cs.ncity < 2 {
            return false;
        }

        // The first two cities, one of which must be a shore city, don't
        // contribute to the value.  Otherwise shore cities are worth 3/2 an
        // inland city.  A city is worth 1000 times as much as land area.
        let mut val = if cs.ncity == cs.nshore {
            (cs.nshore - 2) * 3
        } else {
            (cs.nshore - 1) * 3 + (cs.ncity - cs.nshore - 1) * 2
        };

        val *= 1000; // cities are worth a lot
        val += cs.nland;
        cs.cont_tab[n].value = val;
        cs.cont_tab[n].ncity = cs.ncity as usize;
        true
    }

    /// Mark a continent.  This algorithm marks the current square and counts
    /// it if it is land or city.  If it is city, we also check to see if it
    /// is a shore city, and we install it in the list of cities for the
    /// continent.  We then examine each surrounding cell.
    fn mark_cont(&self, cs: &mut ContSearch, mapi: Loc) {
        if cs.marked[mapi as usize]
            || self.real_map[mapi].contents == MAP_SEA
            || !self.real_map[mapi].on_board
        {
            return;
        }

        let mut pending: usize = 1;
        cs.land[0] = mapi;
        cs.marked[mapi as usize] = true;

        while pending > 0 {
            pending -= 1;
            let mapi = cs.land[pending];
            cs.nland += 1;

            if self.real_map[mapi].contents == MAP_CITY {
                let n = cs.ncont;
                cs.cont_tab[n]
                    .cityp
                    .push(self.real_map[mapi].city.expect("city cell without city"));
                cs.ncity += 1;
                if self.rmap_shore(mapi) {
                    cs.nshore += 1;
                }
            }

            for i in 0..8 {
                let adjacent = self.wrap_map_loc(mapi + self.dir_offset[i]);
                if !cs.marked[adjacent as usize]
                    && self.real_map[adjacent].on_board
                    && self.real_map[adjacent].contents != MAP_SEA
                {
                    cs.marked[adjacent as usize] = true;
                    cs.land[pending] = adjacent;
                    pending += 1;
                }
            }
        }
    }

    /// Embark cargo on a ship.  We loop through the list of ships.  We then
    /// loop through the pieces at the ship's location until the ship has the
    /// same amount of cargo it previously had.
    fn read_embark(&mut self, list: Option<usize>, piece_type: PieceType) -> bool {
        let ships: Vec<usize> = self.iter_list(list, LinkKind::Piece).collect();
        for ship in ships {
            let mut count = self.object[ship].count; // get # of pieces we need
            if count < 0 {
                return false;
            }
            self.object[ship].count = 0; // nothing on board yet
            let (sloc, sowner) = (self.object[ship].loc, self.object[ship].owner);
            let here: Vec<usize> = self
                .iter_list(self.real_map[sloc].obj, LinkKind::Loc)
                .collect();
            for obj in here {
                if count == 0 {
                    break;
                }
                let o = &self.object[obj];
                if o.ship.is_none() && o.ptype == piece_type && o.owner == sowner {
                    self.embark(ship, obj);
                    count -= 1;
                }
            }
            if count != 0 {
                return false;
            }
        }
        true
    }
}

impl ContSearch {
    /// Create a list of pairs of continents in a ranked order.  The first
    /// element in the list is the pair which is easiest for the user to win
    /// with.  Our ranking is simply based on the difference in value between
    /// the user's continent and the computer's continent.
    fn make_pair(&mut self) {
        let mut npair = 0;

        for i in 0..self.ncont {
            for j in 0..self.ncont {
                // loop through all continents
                let val = self.cont_tab[i].value - self.cont_tab[j].value;

                self.pair_tab[npair] = Pair {
                    value: val,
                    user_cont: i,
                    comp_cont: j,
                };

                let mut k = npair;
                while k > 0 {
                    // bubble up new rank
                    if val > self.pair_tab[k - 1].value {
                        self.pair_tab[k] = self.pair_tab[k - 1];
                        self.pair_tab[k - 1] = Pair {
                            value: val,
                            user_cont: i,
                            comp_cont: j,
                        };
                    } else {
                        break;
                    }
                    k -= 1;
                }
                npair += 1; // count pairs
            }
        }
    }
}

// ---------------------------------------------------------------------------

/// Read until `buf` is full or end of file; returns the byte count.
fn read_full(f: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut got = 0;
    while got < buf.len() {
        match f.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(got)
}

/// Write `data` to a temporary file next to `path`, sync it, and rename it
/// over `path`.  Errors are reported on stderr like the C `perror` calls.
fn write_atomically(path: &str, data: &[u8]) -> bool {
    let temp = format!("{}.tmp.{}", path, std::process::id());
    let result = (|| -> Result<(), (&'static str, io::Error)> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|e| ("Cannot create temporary save file", e))?;
        f.write_all(data)
            .map_err(|e| ("Write to save file failed", e))?;
        f.flush()
            .map_err(|e| ("Cannot flush temporary save file", e))?;
        f.sync_all()
            .map_err(|e| ("Cannot sync temporary save file", e))?;
        drop(f);
        fs::rename(&temp, path).map_err(|e| ("Cannot replace saved game", e))?;
        Ok(())
    })();
    match result {
        Ok(()) => true,
        Err((what, e)) => {
            eprintln!("{}: {}", what, e);
            let _ = fs::remove_file(&temp);
            false
        }
    }
}
