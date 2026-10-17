//! Let the user move her troops (`usermove.c`).

use crate::data::*;
use crate::state::Game;
use crate::types::*;

impl Game {
    pub fn user_move(&mut self) {
        // First we loop through objects to update the user's view of the
        // world and perform any other necessary processing.  We would like
        // to have the world view up to date before asking the user any
        // questions.  This means that we should also scan through all cities
        // before possibly asking the user what to produce in each city.

        for i in 0..NUM_OBJECTS {
            let list: Vec<usize> = self
                .w
                .iter_list(self.w.user_obj[i], LinkKind::Piece)
                .collect();
            for obj in list {
                self.w.object[obj].moved = 0; // nothing moved yet
                let loc = self.w.object[obj].loc;
                self.scan(Owner::User, loc); // refresh user's view of world
            }
        }

        // produce new hardware
        for i in 0..self.w.num_city {
            if self.w.city[i].owner == Owner::User {
                let loc = self.w.city[i].loc;
                self.scan(Owner::User, loc);
                let prod = self.w.city[i].prod;

                match prod {
                    None => {
                        // need production?
                        self.set_prod(i); // ask user what to produce
                    }
                    Some(prod) => {
                        let work = self.w.city[i].work;
                        self.w.city[i].work += 1;
                        if work >= PIECE_ATTR[prod.idx()].build_time as i64 {
                            let article = PIECE_ATTR[prod.idx()].article;
                            let d = self.ldisp(loc);
                            self.ui
                                .ksend(&format!("{} has been completed at city {}.\n", article, d));
                            let d = self.ldisp(loc);
                            self.ui.comment(&format!(
                                "{} has been completed at city {}.\n",
                                article, d
                            ));

                            self.produce(i);
                            // produce should set object.moved to 0
                        }
                    }
                }
            }
        }

        // move all satellites
        let mut p = self.w.user_obj[SATELLITE];
        while let Some(obj) = p {
            let next_obj = self.w.object[obj].piece_link.next;
            self.move_sat(obj);
            p = next_obj;
        }

        let mut sec_start = self.ui.cur_sector(); // get currently displayed sector
        if sec_start == -1 {
            sec_start = 0;
        }

        // loop through sectors, moving every piece in the sector
        for i in sec_start..sec_start + NUM_SECTORS {
            let sec = i % NUM_SECTORS;
            self.ui.sector_change(); // allow screen to be redrawn

            for j in 0..NUM_OBJECTS {
                // loop through obj lists
                let t = PieceType::from_index(MOVE_ORDER[j]).unwrap();
                let mut p = self.w.list_head(Owner::User, t);
                while let Some(obj) = p {
                    // loop through objs in list
                    let next_obj = self.w.object[obj].piece_link.next;

                    if self.w.object[obj].moved == 0 {
                        // object not moved yet?
                        if self.w.loc_sector(self.w.object[obj].loc) == sec {
                            // object in sector?
                            self.piece_move(obj); // yup; move the object
                        }
                    }
                    p = next_obj;
                }
            }
            if self.ui.cur_sector() == sec {
                // is sector displayed?
                self.ui.print_sector(&self.w, Owner::User, sec); // make screen up-to-date
                self.ui.redisplay(); // show it to the user
            }
        }
        if self.w.save_movie {
            self.save_movie_screen();
        }
    }

    /// Move a piece.  We loop until all the moves of a piece are made.
    /// Within the loop, we first awaken the piece if it is adjacent to an
    /// enemy piece.  Then we attempt to handle any preprogrammed function for
    /// the piece.  If the piece has not moved after this, we ask the user
    /// what to do.
    fn piece_move(&mut self, obj: usize) {
        let ptype = self.w.object[obj].ptype;

        // set func for piece if on city
        if let Some(c) = self.w.find_city(self.w.object[obj].loc) {
            let f = self.w.city[c].func[ptype.idx()];
            if f != NOFUNC {
                self.w.object[obj].func = f;
            }
        }

        let mut changed_loc = false; // not changed yet
        let speed = PIECE_ATTR[ptype.idx()].speed;
        let max_hits = PIECE_ATTR[ptype.idx()].max_hits;
        let mut need_input = false; // don't require user input yet

        while self.w.object[obj].moved < self.w.obj_moves(obj) {
            let saved_moves = self.w.object[obj].moved; // save moves made
            let saved_loc = self.w.object[obj].loc; // remember starting location

            if self.awake(obj) || need_input {
                // need user input?
                self.ask_user(obj);
                self.ui.topini(); // clear info lines
                let l = self.w.object[obj].loc;
                self.ui.display_loc(&self.w, Owner::User, l); // let user see result
                self.ui.redisplay();
                need_input = false; // we got it
            }

            if self.w.object[obj].moved == saved_moves {
                // user set function?
                match self.w.object[obj].func {
                    // handle preprogrammed function
                    NOFUNC => {}
                    RANDOM => self.move_random(obj),
                    SENTRY => self.w.object[obj].moved = speed,
                    FILL => self.move_fill(obj),
                    LAND => self.move_land(obj),
                    EXPLORE => self.move_explore(obj),
                    ARMYLOAD => self.move_armyload(obj),
                    ARMYATTACK => self.move_armyattack(obj),
                    TTLOAD => self.move_ttload(obj),
                    REPAIR => self.move_repair(obj),
                    WFTRANSPORT => self.move_transport(obj),
                    MOVE_NW..=MOVE_N => self.move_dir_func(obj),
                    _ => self.move_path(obj),
                }
            }

            if self.w.object[obj].moved == saved_moves {
                need_input = true;
            }

            // handle fighters specially.  If in a city or carrier, turn is
            // over and reset range to max.  Otherwise, if range = 0, fighter
            // crashes and burns and turn is over.

            if ptype == PieceType::Fighter && self.w.object[obj].hits > 0 {
                let loc = self.w.object[obj].loc;
                let c = self.w.user_map[loc].contents;
                if (c == b'O' || c == b'C') && self.w.object[obj].moved > 0 {
                    let o = &mut self.w.object[obj];
                    o.range = PIECE_ATTR[FIGHTER].range as i16;
                    o.moved = speed;
                    o.func = NOFUNC;
                    self.ui.comment("Landing confirmed.");
                }
                // range can be less than zero if fighter survives many
                // attacks. It loses 1 unit of range on every attack it
                // survives.
                else if self.w.object[obj].range <= 0 {
                    let d = self.ldisp(loc);
                    self.ui
                        .comment(&format!("Fighter at {} crashed and burned.", d));
                    self.kill_obj(obj, loc);
                }
            }

            if saved_loc != self.w.object[obj].loc {
                changed_loc = true;
            }
        }
        // if a boat is in port, damaged, and never moved, fix some damage
        let o = &self.w.object[obj];
        if o.hits > 0 // still alive?
            && !changed_loc // object never changed location?
            && ptype != PieceType::Army && ptype != PieceType::Fighter // it is a boat?
            && o.hits < max_hits // it is damaged?
            && self.w.user_map[o.loc].contents == b'O'
        // it is in port?
        {
            self.w.object[obj].hits += 1; // fix some damage
        }
    }

    /// Move a piece at random.  We create a list of empty squares to which
    /// the piece can move.  If there are none, we do nothing, otherwise we
    /// move the piece to a random adjacent square.
    fn move_random(&mut self, obj: usize) {
        let mut loc_list: Vec<Loc> = Vec::with_capacity(8);
        let oloc = self.w.object[obj].loc;

        for i in 0..8 {
            let loc = self.w.wrap_map_loc(oloc + self.w.dir_offset[i]);
            if self.w.good_loc(obj, loc) {
                loc_list.push(loc); // remember this location
            }
        }
        if loc_list.is_empty() {
            return; // no legal move
        }
        let i = self.irand(loc_list.len() as i64); // choose random direction
        self.move_obj(obj, loc_list[i as usize]); // move the piece
    }

    /// Have a piece explore.  We look for the nearest unexplored territory
    /// which the piece can reach and have to piece move toward the territory.
    fn move_explore(&mut self, obj: usize) {
        let (oloc, ptype) = (self.w.object[obj].loc, self.w.object[obj].ptype);
        let (mut loc, terrain) = match ptype {
            PieceType::Army => (
                self.pf.vmap_find_lobj(
                    &self.w,
                    &mut self.ui,
                    &mut self.um_path,
                    &self.w.user_map,
                    oloc,
                    &USER_ARMY,
                ),
                "+",
            ),
            PieceType::Fighter => (
                self.pf.vmap_find_aobj(
                    &self.w,
                    &mut self.ui,
                    &mut self.um_path,
                    &self.w.user_map,
                    oloc,
                    &USER_FIGHTER,
                ),
                "+.O",
            ),
            _ => (
                self.pf.vmap_find_wobj(
                    &self.w,
                    &mut self.ui,
                    &mut self.um_path,
                    &self.w.user_map,
                    oloc,
                    &USER_SHIP,
                ),
                ".O",
            ),
        };

        if loc == oloc {
            return; // nothing to explore
        }
        if self.w.user_map[loc].contents == b' ' && self.um_path[loc].cost == 2 {
            self.w.vmap_mark_adjacent(&mut self.um_path, oloc);
        } else {
            self.w.vmap_mark_path(&mut self.um_path, loc);
        }

        loc = self.w.vmap_find_dir(
            &mut self.ui,
            &self.um_path,
            &self.w.user_map,
            oloc,
            terrain,
            " ",
        );
        if loc != oloc {
            self.move_obj(obj, loc);
        }
    }

    /// Move an army onto a transport when it arrives.  We scan around the
    /// army to find a non-full transport.  If one is present, we move the
    /// army to the transport and waken the army.
    fn move_transport(&mut self, obj: usize) {
        // look for an adjacent transport
        let oloc = self.w.object[obj].loc;
        let loc = self.w.find_transport(Owner::User, oloc);

        if loc != oloc {
            self.move_obj(obj, loc);
            self.w.object[obj].func = NOFUNC;
        } else {
            self.w.object[obj].moved = PIECE_ATTR[self.w.object[obj].ptype.idx()].speed;
        }
    }

    /// Move an army toward the nearest loading transport.  If there is an
    /// adjacent transport, move the army onto the transport, and awaken the
    /// army.
    ///
    /// (The C original begins this function with `ABORT`: it is unreachable
    /// because nothing ever sets the `ARMYLOAD` function.)
    fn move_armyload(&mut self, _obj: usize) {
        panic!("aborting: move_armyload is not supported");
    }

    /// Move an army toward an attackable city or enemy army.
    fn move_armyattack(&mut self, obj: usize) {
        assert!(self.w.object[obj].ptype == PieceType::Army);
        let oloc = self.w.object[obj].loc;

        let mut loc = self.pf.vmap_find_lobj(
            &self.w,
            &mut self.ui,
            &mut self.um_path,
            &self.w.user_map,
            oloc,
            &USER_ARMY_ATTACK,
        );

        if loc == oloc {
            return; // nothing to attack
        }
        self.w.vmap_mark_path(&mut self.um_path, loc);

        loc = self.w.vmap_find_dir(
            &mut self.ui,
            &self.um_path,
            &self.w.user_map,
            oloc,
            "+",
            "X*a",
        );
        if loc != oloc {
            self.move_obj(obj, loc);
        }
    }

    fn move_ttload(&mut self, _obj: usize) {
        panic!("aborting: move_ttload is not supported");
    }

    /// Move a ship toward port.  If the ship is healthy, wake it up.
    fn move_repair(&mut self, obj: usize) {
        let (oloc, ptype) = (self.w.object[obj].loc, self.w.object[obj].ptype);
        assert!(ptype.idx() > FIGHTER);

        if self.w.object[obj].hits == PIECE_ATTR[ptype.idx()].max_hits {
            self.w.object[obj].func = NOFUNC;
            return;
        }

        if self.w.user_map[oloc].contents == b'O' {
            // it is in port?
            self.w.object[obj].moved += 1;
            return;
        }

        let mut loc = self.pf.vmap_find_wobj(
            &self.w,
            &mut self.ui,
            &mut self.um_path,
            &self.w.user_map,
            oloc,
            &USER_SHIP_REPAIR,
        );

        if loc == oloc {
            return; // no reachable city
        }
        self.w.vmap_mark_path(&mut self.um_path, loc);

        // try to be next to ocean to avoid enemy pieces
        loc = self.w.vmap_find_dir(
            &mut self.ui,
            &self.um_path,
            &self.w.user_map,
            oloc,
            ".O",
            ".",
        );
        if loc != oloc {
            self.move_obj(obj, loc);
        }
    }

    /// Here we have a transport or carrier waiting to be filled.  If the
    /// object is not full, we set the move count to its maximum value.
    /// Otherwise we awaken the object.
    fn move_fill(&mut self, obj: usize) {
        if self.w.object[obj].count == self.w.obj_capacity(obj) {
            // full?
            self.w.object[obj].func = NOFUNC; // awaken full boat
        } else {
            self.w.object[obj].moved = PIECE_ATTR[self.w.object[obj].ptype.idx()].speed;
        }
    }

    /// Here we have a piece that wants to land at the nearest carrier with
    /// room or owned city.  We scan through the lists of cities and carriers
    /// looking for the closest available one.  We then move toward that
    /// item's location.  The nearest landing field must be within the
    /// object's range.
    fn move_land(&mut self, obj: usize) {
        let oloc = self.w.object[obj].loc;
        let (d, mut best_loc) = self.w.find_nearest_city(oloc, Owner::User);
        let mut best_dist = d as i64;

        for p in self.w.iter_list(self.w.user_obj[CARRIER], LinkKind::Piece) {
            let ploc = self.w.object[p].loc;
            let new_dist = self.w.dist(oloc, ploc) as i64;
            if self.w.obj_capacity(p) > self.w.object[p].count && new_dist < best_dist {
                best_dist = new_dist;
                best_loc = ploc;
            }
        }
        if best_dist == 0 {
            self.w.object[obj].moved += 1; // fighter is on a city
        } else if best_dist <= self.w.object[obj].range as i64 {
            self.move_to_dest(obj, best_loc);
        } else {
            self.w.object[obj].func = NOFUNC; // can't reach city or carrier
        }
    }

    /// Move a piece in the specified direction if possible.  If the object is
    /// a fighter which has travelled for half its range, we wake it up.
    fn move_dir_func(&mut self, obj: usize) {
        let dir = move_dir(self.w.object[obj].func);
        let loc = self
            .w
            .wrap_map_loc(self.w.object[obj].loc + self.w.dir_offset[dir]);

        if self.w.good_loc(obj, loc) {
            self.move_obj(obj, loc);
        }
    }

    /// Move a piece toward a specified destination if possible.  For each
    /// direction, we see if moving in that direction would bring us closer to
    /// our destination, and if there is nothing in the way.  If so, we move
    /// in the first direction we find.
    fn move_path(&mut self, obj: usize) {
        if self.w.object[obj].loc == self.w.object[obj].func {
            self.w.object[obj].func = NOFUNC;
        } else {
            let dest = self.w.object[obj].func;
            self.move_to_dest(obj, dest);
        }
    }

    /// Move a piece toward a specific destination.  We first map out the
    /// paths to the destination, if we can't get there, we return.  Then we
    /// mark the paths to the destination.  Then we choose a move.
    fn move_to_dest(&mut self, obj: usize, dest: Loc) {
        let (oloc, ptype) = (self.w.object[obj].loc, self.w.object[obj].ptype);
        let (fterrain, mterrain) = match ptype {
            PieceType::Army => (T_LAND, "+"),
            PieceType::Fighter => (T_AIR, "+.O"),
            _ => (T_WATER, ".O"),
        };

        let mut new_loc = self.pf.vmap_find_dest(
            &self.w,
            &mut self.ui,
            &mut self.um_path,
            &self.w.user_map,
            oloc,
            dest,
            Owner::User,
            fterrain,
        );
        if new_loc == oloc {
            return; // can't get there
        }
        self.w.vmap_mark_path(&mut self.um_path, dest);
        new_loc = self.w.vmap_find_dir(
            &mut self.ui,
            &self.um_path,
            &self.w.user_map,
            oloc,
            mterrain,
            " .",
        );
        if new_loc == oloc {
            return; // can't move ahead
        }
        assert!(self.w.good_loc(obj, new_loc));
        self.move_obj(obj, new_loc); // everything looks good
    }

    /// Ask the user to move her piece.
    fn ask_user(&mut self, obj: usize) {
        loop {
            let loc = self.w.object[obj].loc;
            self.ui.display_loc(&self.w, Owner::User, loc); // display piece to move
            self.describe_obj(obj); // describe object to be moved
            self.ui.display_score(&self.w); // show current score
            self.ui.display_loc(&self.w, Owner::User, loc); // reposition cursor

            let c = self.ui.get_chx(); // get command from user (no echo)
            match c {
                b'Q' => return self.user_dir(obj, NORTHWEST),
                b'W' => return self.user_dir(obj, NORTH),
                b'E' => return self.user_dir(obj, NORTHEAST),
                b'D' => return self.user_dir(obj, EAST),
                b'C' => return self.user_dir(obj, SOUTHEAST),
                b'X' => return self.user_dir(obj, SOUTH),
                b'Z' => return self.user_dir(obj, SOUTHWEST),
                b'A' => return self.user_dir(obj, WEST),

                b'J' => {
                    self.edit(loc);
                    self.reset_func(obj);
                    return;
                }
                b'V' => {
                    self.user_set_city_func(obj);
                    self.reset_func(obj);
                    return;
                }

                b' ' => return self.user_skip(obj),
                b'F' => return self.user_fill(obj),
                b'I' => return self.user_set_dir(obj),
                b'R' => return self.w.object[obj].func = RANDOM,
                b'S' => return self.w.object[obj].func = SENTRY,
                b'L' => return self.user_land(obj),
                b'G' => return self.w.object[obj].func = EXPLORE,
                b'T' => return self.user_transport(obj),
                b'U' => return self.user_repair(obj),
                b'Y' => return self.user_armyattack(obj),

                b'B' => self.user_build(obj),
                b'H' => self.user_help(),
                b'K' => self.w.object[obj].func = NOFUNC,
                b'O' => self.user_cancel_auto(),
                0x0c | b'P' => self.ui.redraw(),
                b'?' => self.describe_obj(obj),

                _ => self.ui.complain(),
            }
        }
    }

    /// Here, if the passed object is on a city, we assign the city's function
    /// to the object.  However, we then awaken the object if necessary
    /// because the user only changed the city function, and did not tell us
    /// what to do with the object.
    fn reset_func(&mut self, obj: usize) {
        if let Some(c) = self.w.find_city(self.w.object[obj].loc) {
            let f = self.w.city[c].func[self.w.object[obj].ptype.idx()];
            if f != NOFUNC {
                self.w.object[obj].func = f;
                self.awake(obj);
            }
        }
    }

    /// Increment the number of moves a piece has used.  If the piece is an
    /// army and the army is in a city, move the army to the city.
    fn user_skip(&mut self, obj: usize) {
        let o = &self.w.object[obj];
        if o.ptype == PieceType::Army && self.w.user_map[o.loc].contents == b'O' {
            let loc = o.loc;
            self.move_army_to_city(obj, loc);
        } else {
            self.w.object[obj].moved += 1;
        }
    }

    /// Put an object in FILL mode.  The object must be either a transport or
    /// carrier.  If not, we beep at the user.
    fn user_fill(&mut self, obj: usize) {
        let t = self.w.object[obj].ptype;
        if t != PieceType::Transport && t != PieceType::Carrier {
            self.ui.complain();
        } else {
            self.w.object[obj].func = FILL;
        }
    }

    /// Print out help information.
    fn user_help(&mut self) {
        self.ui.help(&HELP_USER, USER_LINES);
        self.ui.prompt("Press any key to continue: ");
        self.ui.get_chx();
    }

    /// Set an object's function to move in a certain direction.
    fn user_set_dir(&mut self, obj: usize) {
        let c = self.ui.get_chx();
        let f = match c {
            b'Q' => MOVE_NW,
            b'W' => MOVE_N,
            b'E' => MOVE_NE,
            b'D' => MOVE_E,
            b'C' => MOVE_SE,
            b'X' => MOVE_S,
            b'Z' => MOVE_SW,
            b'A' => MOVE_W,
            _ => {
                self.ui.complain();
                return;
            }
        };
        self.w.object[obj].func = f;
    }

    /// Set a fighter's function to land at the nearest city.
    fn user_land(&mut self, obj: usize) {
        if self.w.object[obj].ptype != PieceType::Fighter {
            self.ui.complain();
        } else {
            self.w.object[obj].func = LAND;
        }
    }

    /// Set an army's function to WFTRANSPORT.
    fn user_transport(&mut self, obj: usize) {
        if self.w.object[obj].ptype != PieceType::Army {
            self.ui.complain();
        } else {
            self.w.object[obj].func = WFTRANSPORT;
        }
    }

    /// Set an army's function to ARMYATTACK.
    fn user_armyattack(&mut self, obj: usize) {
        if self.w.object[obj].ptype != PieceType::Army {
            self.ui.complain();
        } else {
            self.w.object[obj].func = ARMYATTACK;
        }
    }

    /// Set a ship's function to REPAIR.
    fn user_repair(&mut self, obj: usize) {
        let t = self.w.object[obj].ptype;
        if t == PieceType::Army || t == PieceType::Fighter {
            self.ui.complain();
        } else {
            self.w.object[obj].func = REPAIR;
        }
    }

    /// Set a city's function.
    fn user_set_city_func(&mut self, obj: usize) {
        let city = match self.w.find_city(self.w.object[obj].loc) {
            Some(c) if self.w.city[c].owner == Owner::User => c,
            _ => {
                self.ui.complain();
                return;
            }
        };

        let ty = match self.get_piece_name() {
            None => {
                self.ui.complain();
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
            b'R' => self.e_city_random(city, ty),  // make piece move randomly
            b'U' => self.e_city_repair(city, ty),  // repair ship
            b'Y' => self.e_city_attack(city, ty),  // set army func to attack
            _ => self.ui.complain(),               // bad command?
        }
    }

    /// Change a city's production.
    fn user_build(&mut self, obj: usize) {
        let loc = self.w.object[obj].loc;
        if self.w.user_map[loc].contents != b'O' {
            // no user city here?
            self.ui.complain();
            return;
        }
        let city = self.w.find_city(loc).expect("user city cell without city");
        self.set_prod(city);
    }

    /// Move a piece in the direction specified by the user.  This routine
    /// handles attacking objects.
    fn user_dir(&mut self, obj: usize, dir: usize) {
        let loc = self
            .w
            .wrap_map_loc(self.w.object[obj].loc + self.w.dir_offset[dir]);

        if self.w.good_loc(obj, loc) {
            self.move_obj(obj, loc);
            return;
        }
        if !self.w.real_map[loc].on_board {
            self.ui.error("You cannot move to the edge of the world.");
            self.ui.delay();
            return;
        }
        match self.w.object[obj].ptype {
            PieceType::Army => self.user_dir_army(obj, loc),
            PieceType::Fighter => self.user_dir_fighter(obj, loc),
            _ => self.user_dir_ship(obj, loc),
        }
    }

    /// We have an army that wants to attack something or move onto some
    /// unreasonable terrain.  We check for errors, question the user if
    /// necessary, and attack if necessary.
    fn user_dir_army(&mut self, obj: usize, loc: Loc) {
        let c = self.w.user_map[loc].contents;
        if c == b'O' {
            // attacking own city
            self.move_army_to_city(obj, loc);
        } else if c == b'T' {
            // transport full?
            self.fatal(
                obj,
                loc,
                "Sorry, sir.  There is no more room on the transport.  Do you insist? ",
                "Your army jumped into the briny and drowned.",
            );
        } else if self.w.real_map[loc].contents == MAP_SEA {
            // going for a swim?
            let mut enemy_killed = false;

            // thanks to Craig Hansen for this next message
            if !self
                .ui
                .getyn("Troops can't walk on water, sir.  Do you really want to go to sea? ")
            {
                return;
            }

            let oloc = self.w.object[obj].loc;
            if self.w.user_map[oloc].contents == b'T' {
                self.ui
                    .comment("Your army jumped into the briny and drowned.");
                self.ui
                    .ksend("Your army jumped into the briny and drowned.\n");
            } else if c == MAP_SEA {
                self.ui
                    .comment("Your army marched dutifully into the sea and drowned.");
                self.ui
                    .ksend("Your army marched dutifully into the sea and drowned.\n");
            } else {
                // attack something at sea
                enemy_killed = c.is_ascii_lowercase();
                self.attack(obj, loc);

                if self.w.object[obj].hits > 0 {
                    // ship won?
                    self.ui
                        .comment("Your army regretfully drowns after its successful assault.");
                    self.ui
                        .ksend("Your army regretfully drowns after its successful assault.");
                }
            }
            if self.w.object[obj].hits > 0 {
                self.kill_obj(obj, loc);
                if enemy_killed {
                    self.scan(Owner::Comp, loc);
                }
            }
        } else if c.is_ascii_uppercase() && c != b'X' {
            // attacking self
            if !self
                .ui
                .getyn("Sir, those are our men!  Do you really want to attack them? ")
            {
                return;
            }

            self.attack(obj, loc);
        } else {
            self.attack(obj, loc);
        }
    }

    /// Here we have a fighter wanting to attack something.  There are only
    /// three cases: attacking a city, attacking ourself, attacking the enemy.
    fn user_dir_fighter(&mut self, obj: usize, loc: Loc) {
        if self.w.real_map[loc].contents == MAP_CITY {
            self.fatal(
                obj,
                loc,
                "That's never worked before, sir.  Do you really want to try? ",
                "Your fighter was shot down.",
            );
        } else if self.w.user_map[loc].contents.is_ascii_uppercase() {
            if !self
                .ui
                .getyn("Sir, those are our men!  Do you really want to attack them? ")
            {
                return;
            }

            self.attack(obj, loc);
        } else {
            self.attack(obj, loc);
        }
    }

    /// Here we have a ship attacking something, or trying to move on shore.
    /// Our cases are: moving ashore (and subcases), attacking a city,
    /// attacking self, attacking enemy.
    fn user_dir_ship(&mut self, obj: usize, loc: Loc) {
        let name = PIECE_ATTR[self.w.object[obj].ptype.idx()].name;
        let c = self.w.user_map[loc].contents;

        if self.w.real_map[loc].contents == MAP_CITY {
            let msg = format!("Your {} broke up on shore.", name);

            self.fatal(
                obj,
                loc,
                "That's never worked before, sir.  Do you really want to try? ",
                &msg,
            );
        } else if self.w.real_map[loc].contents == MAP_LAND {
            // moving ashore?
            let mut enemy_killed = false;

            if !self
                .ui
                .getyn("Ships need sea to float, sir.  Do you really want to go ashore? ")
            {
                return;
            }

            if c == MAP_LAND {
                self.ui
                    .comment(&format!("Your {} broke up on shore.", name));
                self.ui.ksend(&format!("Your {} broke up on shore.", name));
            } else {
                // attack something on shore
                enemy_killed = c.is_ascii_lowercase();
                self.attack(obj, loc);

                if self.w.object[obj].hits > 0 {
                    // ship won?
                    self.ui.comment(&format!(
                        "Your {} breaks up after its successful assault.",
                        name
                    ));
                    self.ui.ksend(&format!(
                        "Your {} breaks up after its successful assault.",
                        name
                    ));
                }
            }
            if self.w.object[obj].hits > 0 {
                self.kill_obj(obj, loc);
                if enemy_killed {
                    self.scan(Owner::Comp, loc);
                }
            }
        } else if c.is_ascii_uppercase() {
            // attacking self
            if !self
                .ui
                .getyn("Sir, those are our men!  Do you really want to attack them? ")
            {
                return;
            }

            self.attack(obj, loc);
        } else {
            self.attack(obj, loc);
        }
    }

    /// Here a user wants to move an army to a city.  If the city contains a
    /// non-full transport, we make the move.  Otherwise we ask the user if
    /// she really wants to attack the city.
    fn move_army_to_city(&mut self, obj: usize, city_loc: Loc) {
        let owner = self.w.object[obj].owner;
        let tt = self.w.find_nfull(PieceType::Transport, city_loc, owner);

        if tt.is_some() {
            self.move_obj(obj, city_loc);
        } else {
            self.fatal(
                obj,
                city_loc,
                "That's our city, sir!  Do you really want to attack the garrison? ",
                "Your rebel army was liquidated.",
            );
        }
    }

    /// Cancel automove mode.
    fn user_cancel_auto(&mut self) {
        if !self.w.automove {
            self.ui.comment("Not in auto mode!");
        } else {
            self.w.automove = false;
            self.ui.comment("Auto mode cancelled.");
        }
    }

    /// Awaken an object if it needs to be.  Normally, objects are awakened
    /// when they are next to an enemy object or an unowned city.  Armies on
    /// troop transports are not awakened if they are surrounded by sea.  We
    /// return true if the object is now awake.  Objects are never completely
    /// awoken here if their function is a destination.  But we will return
    /// true if we want the user to have control.
    fn awake(&mut self, obj: usize) -> bool {
        let (oloc, ptype) = (self.w.object[obj].loc, self.w.object[obj].ptype);

        if ptype == PieceType::Army && self.w.vmap_at_sea(&self.w.user_map, oloc) {
            self.w.object[obj].moved = PIECE_ATTR[ARMY].range as i32;
            return false;
        }
        let func = self.w.object[obj].func;
        if func == NOFUNC {
            return true; // object is awake
        }
        if ptype == PieceType::Fighter // wake fighters
            && func != LAND // that aren't returning to base
            && func < 0 // and which don't have a path
            && self.w.object[obj].range as i32 <= self.w.find_nearest_city(oloc, Owner::User).0 + 2
        {
            self.w.object[obj].func = NOFUNC; // wake piece
            return true;
        }
        for i in 0..8 {
            // for each surrounding cell
            let loc = self.w.wrap_map_loc(oloc + self.w.dir_offset[i]);
            let c = self.w.user_map[loc].contents;
            let enemy = self.w.find_obj_at_loc(loc);

            if (c.is_ascii_lowercase()
                && enemy.map_or(true, |e| self.w.object[e].ptype != PieceType::Satellite))
                || c == MAP_CITY
                || c == b'X'
            {
                if self.w.object[obj].func < 0 {
                    self.w.object[obj].func = NOFUNC; // awaken
                }
                return true;
            }
        }
        false
    }

    /// Question the user about a fatal move.  If the user responds 'y',
    /// print out the response and kill the object.
    fn fatal(&mut self, obj: usize, loc: Loc, message: &str, response: &str) {
        if self.ui.getyn(message) {
            self.ui.comment(response);
            self.kill_obj(obj, loc);
        }
    }
}
