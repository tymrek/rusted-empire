//! Routines for manipulating objects (`object.c`).

use crate::data::*;
use crate::state::{Game, World};
use crate::types::*;

/// Directions of travel for a new satellite, indexed by `irand(4)`.
const SAT_DIR: [i64; 4] = [MOVE_NW, MOVE_SW, MOVE_NE, MOVE_SE];

/// The number of moves a piece with `hits` hits left gets, or the capacity of
/// such a piece: damaged objects move at a fraction of their normal speed.
fn scaled(base: i32, t: PieceType, hits: i32) -> i32 {
    let a = &PIECE_ATTR[t.idx()];
    (base * hits + a.max_hits - 1) // round up
        / a.max_hits
}

pub fn valid_satellite_func(func: i64) -> bool {
    func == MOVE_NE || func == MOVE_SE || func == MOVE_SW || func == MOVE_NW
}

pub fn obj_capacity_for(t: PieceType, hits: i32) -> i32 {
    scaled(PIECE_ATTR[t.idx()].capacity, t, hits)
}

impl World {
    /// Find the nearest city to a location.  Return the estimated cost to
    /// reach the city and its location.  Distances are computed as
    /// straight-line distances.
    pub fn find_nearest_city(&self, loc: Loc, owner: Owner) -> (i32, Loc) {
        let mut best_dist = INFINITY;
        let mut best_loc = loc;

        for c in &self.city {
            if c.owner == owner {
                let new_dist = self.dist(loc, c.loc);

                if new_dist < best_dist {
                    best_dist = new_dist;
                    best_loc = c.loc;
                }
            }
        }
        (best_dist, best_loc)
    }

    /// Given the location of a city, return the index of that city.
    pub fn find_city(&self, loc: Loc) -> Option<usize> {
        self.real_map[loc].city
    }

    /// Return the number of moves an object gets to make.  This amount is
    /// based on the damage the object has suffered and the number of moves it
    /// normally gets to make.  The object always gets to make at least one
    /// move, assuming it is not dead.  Damaged objects move at a fraction of
    /// their normal speed.  An object which has lost half of its hits moves
    /// at half-speed, for example.
    pub fn obj_moves(&self, obj: usize) -> i32 {
        let o = &self.object[obj];
        scaled(PIECE_ATTR[o.ptype.idx()].speed, o.ptype, o.hits)
    }

    /// Figure out the capacity for an object.
    pub fn obj_capacity(&self, obj: usize) -> i32 {
        let o = &self.object[obj];
        obj_capacity_for(o.ptype, o.hits)
    }

    /// Search for an object of a given type at a location.  We scan the list
    /// of objects at the given location for one of the given type.
    pub fn find_obj(&self, t: PieceType, loc: Loc) -> Option<usize> {
        self.iter_list(self.real_map[loc].obj, LinkKind::Loc)
            .find(|&p| self.object[p].ptype == t)
    }

    /// Find a non-full item of the appropriate type and owner at the given
    /// location.
    pub fn find_nfull(&self, t: PieceType, loc: Loc, owner: Owner) -> Option<usize> {
        self.iter_list(self.real_map[loc].obj, LinkKind::Loc)
            .find(|&p| {
                let o = &self.object[p];
                o.ptype == t && o.owner == owner && self.obj_capacity(p) > o.count
            })
    }

    /// Look around a location for an unfull transport.  Return the location
    /// of the transport if there is one.
    pub fn find_transport(&self, owner: Owner, loc: Loc) -> Loc {
        for i in 0..8 {
            // look around
            let new_loc = self.wrap_map_loc(loc + self.dir_offset[i]);
            if self
                .find_nfull(PieceType::Transport, new_loc, owner)
                .is_some()
            {
                return new_loc;
            }
        }
        loc // no tt found
    }

    /// Search a list of objects at a location for any kind of object.  We
    /// prefer transports and carriers to other objects.
    pub fn find_obj_at_loc(&self, loc: Loc) -> Option<usize> {
        let mut best = self.real_map[loc].obj?; // nothing here

        let mut p = self.object[best].loc_link.next;
        while let Some(i) = p {
            if self.object[i].ptype > self.object[best].ptype
                && self.object[i].ptype != PieceType::Satellite
            {
                best = i;
            }
            p = self.object[i].loc_link.next;
        }

        Some(best)
    }

    /// If an object is on a ship, remove it from that ship.
    pub fn disembark(&mut self, obj: usize) {
        if let Some(ship) = self.object[obj].ship {
            self.unlink(ListHead::Cargo(ship), obj, LinkKind::Cargo);
            self.object[ship].count -= 1;
            self.object[obj].ship = None;
        }
    }

    /// Move an object onto a ship.
    pub fn embark(&mut self, ship: usize, obj: usize) {
        assert!(self.object[ship].owner == self.object[obj].owner);
        self.object[obj].ship = Some(ship);
        self.link(ListHead::Cargo(ship), obj, LinkKind::Cargo);
        self.object[ship].count += 1;
    }

    /// Kill an object without scanning: unlink it from all lists and return
    /// it to the free list.
    pub fn kill_one(&mut self, obj: usize) {
        let (owner, t, loc) = {
            let o = &self.object[obj];
            (o.owner, o.ptype, o.loc)
        };
        self.unlink(ListHead::Obj(owner, t), obj, LinkKind::Piece);
        self.unlink(ListHead::Loc(loc), obj, LinkKind::Loc);
        self.disembark(obj);

        self.link(ListHead::Free, obj, LinkKind::Piece); // return object to free list
        self.object[obj].hits = 0; // let all know this object is dead
        self.object[obj].moved = PIECE_ATTR[t.idx()].speed; // object has moved
    }

    /// Return true if a piece can move to a specified location.  We are
    /// passed the object and the location.  The location must be on the
    /// board, and the player's view map must have an appropriate terrain type
    /// for the location.  Boats may move into port, armies may move onto
    /// transports, and fighters may move onto cities or carriers.
    pub fn good_loc(&self, obj: usize, loc: Loc) -> bool {
        if !self.real_map[loc].on_board {
            return false;
        }

        let o = &self.object[obj];
        let vmap = self.view(o.owner);

        if PIECE_ATTR[o.ptype.idx()]
            .terrain
            .as_bytes()
            .contains(&vmap[loc].contents)
        {
            return true;
        }

        // armies can move into unfull transports
        if o.ptype == PieceType::Army {
            return self
                .find_nfull(PieceType::Transport, loc, o.owner)
                .is_some();
        }

        // ships and fighters can move into cities
        if let Some(c) = self.real_map[loc].city {
            if self.city[c].owner == o.owner {
                return true;
            }
        }

        // fighters can move onto unfull carriers
        if o.ptype == PieceType::Fighter {
            return self.find_nfull(PieceType::Carrier, loc, o.owner).is_some();
        }

        false
    }
}

impl Game {
    /// `loc_disp` with the world filled in.
    #[inline]
    pub fn ldisp(&mut self, loc: Loc) -> i64 {
        self.ui.loc_disp(&self.w, loc)
    }

    /// Kill an object.  We scan around the piece and free it.  If there is
    /// anything in the object, it is killed as well.
    pub fn kill_obj(&mut self, obj: usize, loc: Loc) {
        let owner = self.w.object[obj].owner;

        while let Some(c) = self.w.object[obj].cargo {
            // kill contents
            self.w.kill_one(c);
        }

        self.w.kill_one(obj);
        self.scan(owner, loc); // scan around new location
    }

    /// Kill a city.  We kill off all objects in the city and set its type to
    /// unowned.  We scan around the city's location.
    pub fn kill_city(&mut self, city: usize) {
        let cloc = self.w.city[city].loc;

        // change ownership of hardware at this location; but not satellites
        let mut p = self.w.real_map[cloc].obj;
        while let Some(i) = p {
            let next_p = self.w.object[i].loc_link.next;
            let t = self.w.object[i].ptype;

            if t == PieceType::Army {
                self.kill_obj(i, cloc);
            } else if t != PieceType::Satellite {
                if t == PieceType::Transport {
                    while let Some(c) = self.w.object[i].cargo {
                        // kill contents
                        self.w.kill_one(c);
                    }
                }
                let owner = self.w.object[i].owner;
                self.w.unlink(ListHead::Obj(owner, t), i, LinkKind::Piece);
                let new_owner = owner.opponent();
                self.w.object[i].owner = new_owner;
                self.w.link(ListHead::Obj(new_owner, t), i, LinkKind::Piece);

                self.w.object[i].func = NOFUNC;
            }
            p = next_p;
        }

        let owner = self.w.city[city].owner;
        if owner != Owner::Unowned {
            let c = &mut self.w.city[city];
            c.owner = Owner::Unowned;
            c.work = 0;
            c.prod = None;
            c.func = [NOFUNC; NUM_OBJECTS];

            self.scan(owner, cloc);
        }
    }

    /// Produce an item for a city.
    pub fn produce(&mut self, city: usize) {
        let (owner, prod, loc) = {
            let c = &self.w.city[city];
            (c.owner, c.prod.expect("produce: no production"), c.loc)
        };
        let attr = &PIECE_ATTR[prod.idx()];

        self.w.city[city].work -= attr.build_time as i64;

        let new = self.w.free_list.expect("produce: out of objects"); // can we allocate?
        self.w.unlink(ListHead::Free, new, LinkKind::Piece);
        self.w
            .link(ListHead::Obj(owner, prod), new, LinkKind::Piece);
        self.w.link(ListHead::Loc(loc), new, LinkKind::Loc);
        self.w.object[new].cargo_link = Link::default();

        {
            let o = &mut self.w.object[new];
            o.loc = loc;
            o.func = NOFUNC;
            o.hits = attr.max_hits;
            o.owner = owner;
            o.ptype = prod;
            o.moved = 0;
            o.cargo = None;
            o.ship = None;
            o.count = 0;
            o.range = attr.range as i16;
        }

        if prod == PieceType::Satellite {
            // set random move direction
            let d = self.irand(4) as usize;
            self.w.object[new].func = SAT_DIR[d];
        }
    }

    /// Move an object to a location.  We mark the object moved, we move the
    /// object to the new square, and we scan around the object.  We also do
    /// lots of little maintenance like updating the range of an object,
    /// keeping track of the number of pieces on a boat, etc.
    pub fn move_obj(&mut self, obj: usize, new_loc: Loc) {
        assert!(self.w.object[obj].hits != 0);
        let owner = self.w.object[obj].owner;

        let old_loc = self.w.object[obj].loc; // save original location
        {
            let o = &mut self.w.object[obj];
            o.moved += 1;
            o.loc = new_loc;
            o.range = o.range.wrapping_sub(1);
        }

        self.w.disembark(obj); // remove object from any ship

        self.w.unlink(ListHead::Loc(old_loc), obj, LinkKind::Loc);
        self.w.link(ListHead::Loc(new_loc), obj, LinkKind::Loc);

        // move any objects contained in object
        let mut p = self.w.object[obj].cargo;
        while let Some(i) = p {
            self.w.object[i].loc = new_loc;
            self.w.unlink(ListHead::Loc(old_loc), i, LinkKind::Loc);
            self.w.link(ListHead::Loc(new_loc), i, LinkKind::Loc);
            p = self.w.object[i].cargo_link.next;
        }

        let t = self.w.object[obj].ptype;
        match t {
            // board new ship
            PieceType::Fighter => {
                if self.w.real_map[new_loc].city.is_none() {
                    // not in a city?
                    if let Some(p) = self.w.find_nfull(PieceType::Carrier, new_loc, owner) {
                        self.w.embark(p, obj);
                    }
                }
            }
            PieceType::Army => {
                if let Some(p) = self.w.find_nfull(PieceType::Transport, new_loc, owner) {
                    self.w.embark(p, obj);
                }
            }
            _ => {}
        }

        if t == PieceType::Satellite {
            self.scan_sat(owner, new_loc);
        }
        self.scan(owner, new_loc);
    }

    // Move a satellite.  It moves according to the preset direction.
    // Satellites bounce off the edge of the board.

    /// Return next direction for a satellite to travel.
    fn bounce(&self, loc: Loc, dir1: i64, dir2: i64, dir3: i64) -> i64 {
        let new_loc = loc + self.w.dir_offset[move_dir(dir1)];
        if self.w.real_map[new_loc].on_board {
            return dir1;
        }

        let new_loc = loc + self.w.dir_offset[move_dir(dir2)];
        if self.w.real_map[new_loc].on_board {
            return dir2;
        }

        dir3
    }

    /// Move a satellite one square.
    fn move_sat1(&mut self, obj: usize) {
        if !valid_satellite_func(self.w.object[obj].func) {
            let d = self.irand(4) as usize;
            self.w.object[obj].func = SAT_DIR[d];
        }
        let mut dir = move_dir(self.w.object[obj].func);
        let loc = self.w.object[obj].loc;
        let mut new_loc = loc + self.w.dir_offset[dir];

        if !self.w.real_map[new_loc].on_board {
            let f = match self.w.object[obj].func {
                MOVE_NE => self.bounce(loc, MOVE_NW, MOVE_SE, MOVE_SW),
                MOVE_NW => self.bounce(loc, MOVE_NE, MOVE_SW, MOVE_SE),
                MOVE_SE => self.bounce(loc, MOVE_SW, MOVE_NE, MOVE_NW),
                MOVE_SW => self.bounce(loc, MOVE_SE, MOVE_NW, MOVE_NE),
                _ => panic!("aborting: bad satellite direction"),
            };
            self.w.object[obj].func = f;
            dir = move_dir(f);
            new_loc = loc + self.w.dir_offset[dir];
        }
        self.move_obj(obj, new_loc);
    }

    /// Now move the satellite all of its squares.  Satellite burns iff its
    /// range reaches zero.
    pub fn move_sat(&mut self, obj: usize) {
        self.w.object[obj].moved = 0;

        while self.w.object[obj].moved < self.w.obj_moves(obj) {
            self.move_sat1(obj);
            if self.w.object[obj].range <= 0 {
                let loc = self.w.object[obj].loc;
                if self.w.object[obj].owner == Owner::User {
                    let d = self.ldisp(loc);
                    self.ui
                        .comment(&format!("Satellite at {} crashed and burned.", d));
                }
                let d = self.ldisp(loc);
                self.ui
                    .ksend(&format!("Satellite at {} crashed and burned.", d));
                self.kill_obj(obj, loc);
            }
        }
    }

    /// Describe a piece on the prompt line.
    pub fn describe_obj(&mut self, obj: usize) {
        let o = &self.w.object[obj];
        let (ptype, loc, func, hits, count, range, moved) =
            (o.ptype, o.loc, o.func, o.hits, o.count, o.range, o.moved);

        let func_s = if func >= 0 {
            format!("{}", self.ldisp(func))
        } else {
            FUNC_NAME[funci(func)].to_string()
        };

        let other = match ptype {
            // set other information
            PieceType::Fighter => format!("; range = {}", range),
            PieceType::Transport => format!("; armies = {}", count),
            PieceType::Carrier => format!("; fighters = {}", count),
            _ => String::new(),
        };

        let moves_left = self.w.obj_moves(obj) - moved;
        let d = self.ldisp(loc);
        self.ui.prompt(&format!(
            "{} at {}:  moves = {}; hits = {}; func = {}{}",
            PIECE_ATTR[ptype.idx()].name,
            d,
            moves_left,
            hits,
            func_s,
            other
        ));
    }

    /// Scan around a location to update a player's view of the world.  For
    /// each surrounding cell, we remember the date the cell was examined, and
    /// the contents of the cell.  Notice how we carefully update the cell to
    /// first reflect land, water, or city, then army or fighter, then boat,
    /// and finally city owner.  This guarantees that the object we want to
    /// display will appear on top.
    pub fn scan(&mut self, owner: Owner, loc: Loc) {
        #[cfg(feature = "debug-checks")]
        self.w.check(); // perform a consistency check

        assert!(self.w.real_map[loc].on_board); // passed loc must be on board

        for i in 0..8 {
            // for each surrounding cell
            let xloc = self.w.wrap_map_loc(loc + self.w.dir_offset[i]);
            self.update(owner, xloc);
        }
        self.update(owner, loc); // update current location as well
    }

    /// Scan a portion of the board for a satellite.
    fn scan_sat(&mut self, owner: Owner, loc: Loc) {
        const ROW_DELTA: [i64; 8] = [-2, -2, 0, 2, 2, 2, 0, -2];
        const COL_DELTA: [i64; 8] = [0, 2, 2, 2, 0, -2, -2, -2];

        assert!(self.w.real_map[loc].on_board);

        for i in 0..8 {
            // for each surrounding cell
            let mut row = self.w.loc_row(loc) + ROW_DELTA[i];
            let mut col = self.w.loc_col(loc) + COL_DELTA[i];

            if self.w.tflag {
                row = wrap_sat_coordinate(row, self.w.map_height);
                col = wrap_sat_coordinate(col, self.w.map_width);
            } else if row <= 0
                || row >= self.w.map_height - 1
                || col <= 0
                || col >= self.w.map_width - 1
            {
                continue;
            }
            let l = self.w.row_col_loc(row, col);
            self.scan(owner, l);
        }
        self.scan(owner, loc);
    }

    /// Update a location.  We set the date seen, the land type, object
    /// contents starting with armies, then fighters, then boats, and the city
    /// type.
    fn update(&mut self, owner: Owner, loc: Loc) {
        let contents = if let Some(c) = self.w.real_map[loc].city {
            // is there a city here?
            CITY_CHAR[self.w.city[c].owner as usize]
        } else {
            match self.w.find_obj_at_loc(loc) {
                None => self.w.real_map[loc].contents, // nothing here?
                Some(p) => {
                    let o = &self.w.object[p];
                    let sname = PIECE_ATTR[o.ptype.idx()].sname;
                    if o.owner == Owner::User {
                        sname
                    } else {
                        sname.to_ascii_lowercase()
                    }
                }
            }
        };

        let date = self.w.date;
        let vmap = if owner == Owner::User {
            &mut self.w.user_map
        } else {
            &mut self.w.comp_map
        };
        vmap[loc].seen = date;
        vmap[loc].contents = contents;

        self.ui.display_locx(&self.w, owner, loc);
    }

    /// Set the production for a city.  We make sure the city is displayed on
    /// the screen, and we ask the user for the new production.  We keep
    /// asking until we get a valid answer.
    pub fn set_prod(&mut self, city: usize) {
        let loc = self.w.city[city].loc;
        self.scan(Owner::User, loc);
        self.ui.display_loc(&self.w, Owner::User, loc);

        loop {
            let d = self.ldisp(loc);
            self.ui
                .prompt(&format!("What do you want the city at {} to produce? ", d));

            match self.get_piece_name() {
                None => self.ui.error("I don't know how to build those."),
                Some(t) => {
                    let c = &mut self.w.city[city];
                    c.prod = Some(t);
                    c.work = -((PIECE_ATTR[t.idx()].build_time / 5) as i64);
                    return;
                }
            }
        }
    }

    /// Get the name of a type of object.
    pub fn get_piece_name(&mut self) -> Option<PieceType> {
        let c = self.ui.get_chx(); // get the answer

        PIECE_ATTR
            .iter()
            .position(|a| a.sname == c)
            .and_then(PieceType::from_index)
    }
}

fn wrap_sat_coordinate(coordinate: i64, dimension: i64) -> i64 {
    let playable = dimension - 2;

    let mut c = (coordinate - 1) % playable;
    if c < 0 {
        c += playable;
    }
    c + 1
}
