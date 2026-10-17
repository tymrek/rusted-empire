//! Routines to handle edit mode commands (`edit.c`).

use crate::backend::Key;
use crate::data::*;
use crate::object::valid_satellite_func;
use crate::state::Game;
use crate::term::direction;
use crate::types::*;

/// Characters that select a direction for "directional stasis" (the `dirs`
/// string of `edit.c`); the position gives the movement function.
const DIRS: &[u8] = b"WEDCXZAQ";

/// `MOVE_N - (p - dirs)` for a direction character, or `None`.
fn stasis_func(e: u8) -> Option<i64> {
    // `strchr` would also find the terminating NUL; no direction is NUL.
    DIRS.iter().position(|&c| c == e).map(|p| MOVE_N - p as i64)
}

impl Game {
    pub fn edit(&mut self, mut edit_cursor: Loc) {
        let mut path_start: Loc = -1; // not building a path yet
        let mut path_type: Option<PieceType> = None;

        self.w.showprod = false;
        self.ui.comment("Edit mode...");

        loop {
            // until user gives command to leave
            self.ui.display_loc(&self.w, Owner::User, edit_cursor); // position cursor
            let e = self.e_cursor(&mut edit_cursor); // handle cursor movement

            match e {
                b'B' => self.e_prod(edit_cursor), // change city production
                b'F' => self.e_fill(edit_cursor), // fill
                b'G' => self.e_set_func(edit_cursor, EXPLORE), // explore
                b'H' => self.e_help(),            // help
                b'I' => self.e_stasis(edit_cursor), // directional stasis
                b'J' => {
                    // Redraw map showing city production
                    self.w.showprod = true;
                    self.ui.sector_change(); // Force redraw
                }
                b'K' => self.e_wake(edit_cursor), // wake up anything and everything
                b'L' => self.e_land(edit_cursor), // land plane
                b'M' => {
                    // start move to location
                    path_type = None;
                    self.e_move(&mut path_start, edit_cursor);
                }
                b'N' => self.e_end(&mut path_start, edit_cursor, path_type), // end move to location
                b'O' => {
                    // leave edit mode
                    if self.w.showprod {
                        self.w.showprod = false;
                        self.ui.sector_change(); // Force redraw
                    }
                    self.ui.comment("Exiting edit mode.");
                    return;
                }
                b'P' => self.e_print(&mut edit_cursor), // print new sector
                b'R' => self.e_set_func(edit_cursor, RANDOM), // make piece move randomly
                b'S' => self.e_sleep(edit_cursor),      // sleep
                b'T' => self.e_transport(edit_cursor),  // transport army
                b'U' => self.e_repair(edit_cursor),     // repair ship
                b'V' => self.e_city_func(&mut path_start, edit_cursor, &mut path_type), // set city function
                b'Y' => self.e_attack(edit_cursor), // set army func to attack
                b'?' => self.e_info(edit_cursor),   // request info
                0x0c => self.ui.redraw(),           // control-L
                _ => self.ui.huh(),                 // bad command?
            }
        }
    }

    /// Get the next command.  We handle cursor movement here.  This routine
    /// is an attempt to make cursor movement reasonably fast.
    fn e_cursor(&mut self, edit_cursor: &mut Loc) -> u8 {
        self.ui.refresh();
        let mut e = self.ui.getch();
        self.ui.topini(); // clear any error messages

        loop {
            let p = direction(e);
            if p == -1 {
                break;
            }

            if !self
                .ui
                .move_cursor(&self.w, edit_cursor, self.w.dir_offset[p as usize])
            {
                self.ui.beep();
            }

            self.ui.refresh();
            e = self.ui.getch();
        }
        match e {
            Key::Char(b) => b.to_ascii_uppercase(),
            _ => 0,
        }
    }

    /// Print new sector.
    fn e_print(&mut self, edit_cursor: &mut Loc) {
        let sector = self.ui.get_range("New Sector? ", 0, NUM_SECTORS as i32 - 1);

        // position cursor at center of sector
        *edit_cursor = self.w.sector_loc(sector as i64);
        self.ui.sector_change(); // allow change of sector
    }

    /// Set the function of a piece.
    fn e_set_func(&mut self, loc: Loc, func: i64) {
        if let Some(obj) = self.w.find_obj_at_loc(loc) {
            if self.w.object[obj].owner == Owner::User {
                if self.w.object[obj].ptype == PieceType::Satellite && !valid_satellite_func(func) {
                    self.ui.huh();
                    return;
                }
                self.w.object[obj].func = func;
                return;
            }
        }
        self.ui.huh(); // no object here
    }

    /// Set the function of a city for some piece.
    fn e_set_city_func(&mut self, city: usize, ty: PieceType, func: i64) {
        self.w.city[city].func[ty.idx()] = func;
    }

    pub fn e_city_random(&mut self, city: usize, ty: PieceType) {
        self.e_set_city_func(city, ty, RANDOM);
    }

    /// Put a ship in fill mode.
    fn e_fill(&mut self, loc: Loc) {
        let c = self.w.user_map[loc].contents;
        if c == b'T' || c == b'C' {
            self.e_set_func(loc, FILL);
        } else {
            self.ui.huh();
        }
    }

    pub fn e_city_fill(&mut self, city: usize, ty: PieceType) {
        if ty == PieceType::Transport || ty == PieceType::Carrier {
            self.e_set_city_func(city, ty, FILL);
        } else {
            self.ui.huh();
        }
    }

    pub fn e_city_explore(&mut self, city: usize, ty: PieceType) {
        self.e_set_city_func(city, ty, EXPLORE);
    }

    /// Set a fighter to land.
    fn e_land(&mut self, loc: Loc) {
        if self.w.user_map[loc].contents == b'F' {
            self.e_set_func(loc, LAND);
        } else {
            self.ui.huh();
        }
    }

    /// Set an army's function to TRANSPORT.
    fn e_transport(&mut self, loc: Loc) {
        if self.w.user_map[loc].contents == b'A' {
            self.e_set_func(loc, WFTRANSPORT);
        } else {
            self.ui.huh();
        }
    }

    /// Set an army's function to ATTACK.
    fn e_attack(&mut self, loc: Loc) {
        if self.w.user_map[loc].contents == b'A' {
            self.e_set_func(loc, ARMYATTACK);
        } else {
            self.ui.huh();
        }
    }

    pub fn e_city_attack(&mut self, city: usize, ty: PieceType) {
        if ty == PieceType::Army {
            self.e_set_city_func(city, ty, ARMYATTACK);
        } else {
            self.ui.huh();
        }
    }

    /// Set a ship's function to REPAIR.
    fn e_repair(&mut self, loc: Loc) {
        if chr_index(b"PDSTBC", self.w.user_map[loc].contents).is_some() {
            self.e_set_func(loc, REPAIR);
        } else {
            self.ui.huh();
        }
    }

    pub fn e_city_repair(&mut self, city: usize, ty: PieceType) {
        if ty == PieceType::Army || ty == PieceType::Fighter || ty == PieceType::Satellite {
            self.ui.huh();
        } else {
            self.e_set_city_func(city, ty, REPAIR);
        }
    }

    /// Set object to move in a direction.
    fn e_stasis(&mut self, loc: Loc) {
        let c = self.w.user_map[loc].contents;
        if !c.is_ascii_uppercase() {
            self.ui.huh(); // no object here
        } else if c == b'X' {
            self.ui.huh();
        } else {
            let e = self.ui.get_chx(); // get a direction
            match stasis_func(e) {
                None => self.ui.huh(),
                Some(f) => self.e_set_func(loc, f),
            }
        }
    }

    pub fn e_city_stasis(&mut self, city: usize, ty: PieceType) {
        let e = self.ui.get_chx(); // get a direction
        match stasis_func(e) {
            None => self.ui.huh(),
            Some(f) => self.e_set_city_func(city, ty, f),
        }
    }

    /// Wake up anything and everything.
    fn e_wake(&mut self, loc: Loc) {
        if let Some(c) = self.w.find_city(loc) {
            self.w.city[c].func = [NOFUNC; NUM_OBJECTS];
        }
        let here: Vec<usize> = self
            .w
            .iter_list(self.w.real_map[loc].obj, LinkKind::Loc)
            .collect();
        for obj in here {
            if self.w.object[obj].ptype != PieceType::Satellite {
                self.w.object[obj].func = NOFUNC;
            }
        }
    }

    pub fn e_city_wake(&mut self, city: usize, ty: PieceType) {
        self.e_set_city_func(city, ty, NOFUNC);
    }

    /// Set a city's function.  We get the piece type to set, then the
    /// function itself.
    fn e_city_func(&mut self, path_start: &mut Loc, loc: Loc, path_type: &mut Option<PieceType>) {
        let city = match self.w.find_city(loc) {
            Some(c) if self.w.city[c].owner == Owner::User => c,
            _ => {
                self.ui.huh();
                return;
            }
        };

        let ty = match self.get_piece_name() {
            None => {
                self.ui.huh();
                return;
            }
            Some(t) => t,
        };

        let e = self.ui.get_chx();

        match e {
            b'F' => self.e_city_fill(city, ty),    // fill
            b'G' => self.e_city_explore(city, ty), // explore
            b'I' => self.e_city_stasis(city, ty),  // directional stasis
            b'K' => self.e_city_wake(city, ty),    // turn off function
            b'M' => {
                // start move to location
                *path_type = Some(ty);
                self.e_move(path_start, loc);
            }
            b'R' => self.e_city_random(city, ty), // make piece move randomly
            b'U' => self.e_city_repair(city, ty), // repair ship
            b'Y' => self.e_city_attack(city, ty), // set army func to attack
            _ => self.ui.huh(),                   // bad command?
        }
    }

    /// Beginning of move to location.
    fn e_move(&mut self, path_start: &mut Loc, loc: Loc) {
        let c = self.w.user_map[loc].contents;
        if !c.is_ascii_uppercase() {
            self.ui.huh(); // nothing there?
        } else if c == b'X' {
            self.ui.huh(); // enemy city?
        } else {
            *path_start = loc;
        }
    }

    /// End of move to location.
    fn e_end(&mut self, path_start: &mut Loc, loc: Loc, path_type: Option<PieceType>) {
        if *path_start == -1 {
            self.ui.huh(); // no path started?
        } else {
            match path_type {
                None => self.e_set_func(*path_start, loc),
                Some(t) => {
                    let city = self
                        .w
                        .find_city(*path_start)
                        .expect("e_end: path start is not a city");
                    self.e_set_city_func(city, t, loc);
                }
            }
        }

        *path_start = -1; // remember no path in progress
    }

    /// Put a piece to sleep.
    fn e_sleep(&mut self, loc: Loc) {
        if self.w.user_map[loc].contents == b'O' {
            self.ui.huh(); // can't sleep a city
        } else {
            self.e_set_func(loc, SENTRY);
        }
    }

    /// Print out information about a piece.
    fn e_info(&mut self, edit_cursor: Loc) {
        let ab = self.w.user_map[edit_cursor].contents;
        let debug = self.w.debug;

        if ab == b'O' {
            self.e_city_info(edit_cursor);
        } else if ab == b'X' && debug {
            self.e_city_info(edit_cursor);
        } else if (b'A'..=b'T').contains(&ab) {
            self.e_piece_info(edit_cursor, ab);
        } else if (b'a'..=b't').contains(&ab) && debug {
            self.e_piece_info(edit_cursor, ab);
        } else if debug && (ab == MAP_LAND || ab == MAP_CITY || ab == MAP_SEA) {
            let d = self.ldisp(edit_cursor);
            self.ui.info("", &format!(" Location: {}", d), "");
        } else {
            self.ui.huh();
        }
    }

    /// Print info about a piece.
    fn e_piece_info(&mut self, edit_cursor: Loc, ab: u8) {
        let ab = ab.to_ascii_uppercase();
        let type_idx = TYPE_CHARS
            .bytes()
            .position(|c| c == ab)
            .expect("e_piece_info: unknown piece character");

        let obj = self
            .w
            .find_obj(PieceType::from_index(type_idx).unwrap(), edit_cursor)
            .expect("e_piece_info: no such piece");
        self.describe_obj(obj);
    }

    /// Display info on a city.
    fn e_city_info(&mut self, edit_cursor: Loc) {
        self.ui.error(""); // clear line

        // no fighters counted yet / no ships counted yet
        let mut f = 0;
        let mut s = 0;
        for obj in self
            .w
            .iter_list(self.w.real_map[edit_cursor].obj, LinkKind::Loc)
        {
            let t = self.w.object[obj].ptype;
            if t == PieceType::Fighter {
                f += 1;
            }
            if t.idx() >= DESTROYER {
                s += 1;
            }
        }

        let jnk = if f == 1 && s == 1 {
            "1 fighter landed, 1 ship docked".to_string()
        } else if f == 1 {
            format!("1 fighter landed, {} ships docked", s)
        } else if s == 1 {
            format!("{} fighters landed, 1 ship docked", f)
        } else {
            format!("{} fighters landed, {} ships docked", f, s)
        };

        let city = self
            .w
            .find_city(edit_cursor)
            .expect("e_city_info: no city here");

        let mut func_buf = String::new(); // nothing in buffer
        for s in 0..NUM_OBJECTS {
            // for each piece
            let func = self.w.city[city].func[s];
            if func < 0 {
                func_buf.push_str(&format!(
                    "{}:{}; ",
                    PIECE_ATTR[s].sname as char,
                    FUNC_NAME[funci(func)]
                ));
            } else {
                let d = self.ldisp(func);
                func_buf.push_str(&format!("{}: {};", PIECE_ATTR[s].sname as char, d));
            }
        }

        let c = &self.w.city[city];
        let prod = c.prod.expect("e_city_info: city without production");
        let (cloc, work) = (c.loc, c.work);
        let d = self.ldisp(cloc);
        let junk2 = format!(
            "City at location {} will complete {} on round {}",
            d,
            PIECE_ATTR[prod.idx()].article,
            self.w.date + PIECE_ATTR[prod.idx()].build_time as i64 - work
        );

        self.ui.info(&junk2, &jnk, &func_buf);
    }

    /// Change city production.
    fn e_prod(&mut self, loc: Loc) {
        match self.w.find_city(loc) {
            None => self.ui.huh(), // no city?
            Some(c) => self.set_prod(c),
        }
    }

    /// Get help.
    fn e_help(&mut self) {
        self.ui.help(&HELP_EDIT, EDIT_LINES);
        self.ui.prompt("Press any key to continue: ");
        self.ui.get_chx();
    }
}
