//! Make a move for the computer (`compmove.c`).
//!
//! For each move the user wants us to make, we do the following:
//!
//! 1. Handle city production;
//! 2. Move computer's pieces;
//! 3. Check to see if the game is over.

use crate::data::*;
use crate::state::{Game, World};
use crate::types::*;

/// Scratch memory of the computer player (the file-scope statics of
/// `compmove.c`, plus the big local arrays that the C code kept on the stack).
pub struct CompAi {
    /// Pruned explore map.
    pub emap: Grid<ViewCell>,
    /// Temp view map.
    pub amap: Grid<ViewCell>,
    pub path_map: Grid<PathCell>,
    /// Second path map (`path_map2` in `army_move`).
    pub path_map2: Grid<PathCell>,
    pub owncont_map: Grid<i32>,
    pub tcont_map: Grid<i32>,
    /// Scratch continent map for `comp_prod` and `lake`.
    pub cont_map: Grid<i32>,
    /// The production ratio table in use (`ratio` in the C code).
    ratio: [i32; NUM_OBJECTS],
}

impl CompAi {
    pub fn new(size: usize) -> CompAi {
        CompAi {
            emap: Grid::new(size, ViewCell::default()),
            amap: Grid::new(size, ViewCell::default()),
            path_map: Grid::new(size, PathCell::default()),
            path_map2: Grid::new(size, PathCell::default()),
            owncont_map: Grid::new(size, 0),
            tcont_map: Grid::new(size, 0),
            cont_map: Grid::new(size, 0),
            ratio: RATIO1,
        }
    }
}

/// Define ratios for numbers of cities we want producing each object.
///
/// Early in the game, we want to produce armies and transports for rapid
/// expansion.  After a while, we add fighters and pt boats for exploration.
/// Later, we add ships of all kinds for control of the sea.
//                                A    F    P    S    D    T    C    B   Z
const RATIO1: [i32; NUM_OBJECTS] = [60, 0, 10, 0, 0, 20, 0, 0, 0];
const RATIO2: [i32; NUM_OBJECTS] = [90, 10, 10, 10, 10, 40, 0, 0, 0];
const RATIO3: [i32; NUM_OBJECTS] = [120, 20, 20, 10, 10, 60, 10, 10, 0];
const RATIO4: [i32; NUM_OBJECTS] = [150, 30, 30, 20, 20, 70, 10, 10, 0];

/// The C `int` value of a city's production (`NOPIECE` is -1).
fn prod_int(p: Option<PieceType>) -> i32 {
    p.map_or(-1, |t| t.idx() as i32)
}

impl World {
    /// Return the first location we find adjacent to the current location of
    /// the correct terrain.
    fn move_away(&self, vmap: &Grid<ViewCell>, loc: Loc, terrain: &str) -> Loc {
        for i in 0..8 {
            let new_loc = self.wrap_map_loc(loc + self.dir_offset[i]);
            if self.real_map[new_loc].on_board
                && chr_index(terrain.as_bytes(), vmap[new_loc].contents).is_some()
            {
                return new_loc;
            }
        }
        loc
    }

    /// Look to see if there is an adjacent object to attack.  We are passed
    /// a location and a list of items we attack sorted in order of most
    /// valuable first.  We look at each surrounding on board location.  If
    /// there is an object we can attack, we return the location of the best
    /// of these.
    fn find_attack(&self, loc: Loc, obj_list: &str, terrain: &str) -> Loc {
        let mut best_loc = loc; // nothing found yet
        let mut best_val = INFINITY as i64;
        for i in 0..8 {
            let new_loc = self.wrap_map_loc(loc + self.dir_offset[i]);

            if self.real_map[new_loc].on_board // can we move here?
                && chr_index(terrain.as_bytes(), self.real_map[new_loc].contents).is_some()
            {
                if let Some(p) = chr_index(obj_list.as_bytes(), self.comp_map[new_loc].contents) {
                    if (p as i64) < best_val {
                        best_val = p as i64;
                        best_loc = new_loc;
                    }
                }
            }
        }
        best_loc
    }

    /// Return true if an army is considered near a location for loading.
    fn nearby_load(&self, obj: usize, loc: Loc) -> bool {
        let o = &self.object[obj];
        o.func == 1 && self.dist(o.loc, loc) <= 2
    }

    /// Return number of nearby armies.
    fn nearby_count(&self, loc: Loc) -> i32 {
        let mut count = 0;
        for obj in self.iter_list(self.comp_obj[ARMY], LinkKind::Piece) {
            if self.nearby_load(obj, loc) {
                count += 1;
            }
        }
        count
    }

    /// Look for the most full, non-full transport at a location.  Prefer
    /// switching to staying.  If we switch, we force one of the ships to
    /// become more full.
    fn find_best_tt(&self, mut best: Option<usize>, loc: Loc, owner: Owner) -> Option<usize> {
        for p in self.iter_list(self.real_map[loc].obj, LinkKind::Loc) {
            let o = &self.object[p];
            if o.ptype == PieceType::Transport && o.owner == owner && self.obj_capacity(p) > o.count
            {
                match best {
                    None => best = Some(p),
                    Some(b) => {
                        if o.count >= self.object[b].count {
                            best = Some(p);
                        }
                    }
                }
            }
        }
        best
    }
}

impl Game {
    /// `pdebug` of the C code: the `loc_disp` argument is evaluated (with its
    /// cursor side effect) whether or not debugging is on.
    fn pdebug_at(&mut self, loc: Loc, f: impl FnOnce(i64) -> String) {
        let d = self.ldisp(loc);
        if self.w.print_debug {
            self.ui.pdebug(&f(d));
        }
    }

    pub fn comp_move(&mut self, nmoves: i64) {
        // Update our view of the world.
        for i in 0..NUM_OBJECTS {
            let locs: Vec<Loc> = self
                .w
                .iter_list(self.w.comp_obj[i], LinkKind::Piece)
                .map(|o| self.w.object[o].loc)
                .collect();
            for loc in locs {
                self.scan(Owner::Comp, loc); // refresh comp's view of world
            }
        }

        for _ in 1..=nmoves {
            // for each move we get...
            self.ui.comment("Thinking...");

            self.ai.emap.copy_from_slice(&self.w.comp_map);
            self.w
                .vmap_prune_explore_locs(&mut self.ui, &mut self.ai.emap);

            self.do_cities(); // handle city production
            self.do_pieces(); // move pieces

            if self.w.save_movie {
                self.save_movie_screen();
            }
            self.check_endgame(); // see if game is over

            self.ui.topini();
            self.ui.redisplay();
        }
    }

    /// Handle city production.  First, we set production for new cities.
    /// Then we produce new pieces.  After producing a piece, we will see if
    /// we should change our production.
    ///
    /// Our goals for city production are first, not to change production
    /// while something is in the process of being built.  Second, we attempt
    /// to have enough city producing armies on a continent to counter any
    /// threat on the continent, and to adequately explore and control the
    /// continent.  Third, we attempt to always have at least one transport
    /// producer.  Fourth, we attempt to maintain a good ratio between the
    /// number of producers we have of each type of piece.  Fifth, we never
    /// build carriers, as we don't have a good strategy for moving these.
    fn do_cities(&mut self) {
        for i in 0..self.w.num_city {
            // new production
            if self.w.city[i].owner == Owner::Comp {
                let loc = self.w.city[i].loc;
                self.scan(Owner::Comp, loc);

                if self.w.city[i].prod.is_none() {
                    let is_lake = self.lake(loc);
                    self.comp_prod(i, is_lake);
                }
            }
        }
        for i in 0..self.w.num_city {
            // produce and change
            if self.w.city[i].owner == Owner::Comp {
                let loc = self.w.city[i].loc;
                let is_lake = self.lake(loc);

                let prod = self.w.city[i]
                    .prod
                    .expect("computer city without production");
                let work = self.w.city[i].work;
                self.w.city[i].work += 1;
                if work >= PIECE_ATTR[prod.idx()].build_time as i64 {
                    self.produce(i);
                    self.comp_prod(i, is_lake);
                }
                // don't produce ships in lakes
                else if prod.idx() > FIGHTER && prod != PieceType::Satellite && is_lake {
                    self.comp_prod(i, is_lake);
                }
            }
        }
    }

    /// Set city production if necessary.
    ///
    /// The algorithm below contains three parts:
    ///
    /// 1. Defend continents we own.
    /// 2. Produce a TT and a Satellite.
    /// 3. Meet the ratio requirements given above.
    fn comp_prod(&mut self, city: usize, is_lake: bool) {
        let cityp_loc = self.w.city[city].loc;

        // Make sure we have army producers for current continent.

        // map out city's continent
        self.w
            .vmap_cont(&mut self.ai.cont_map, &self.w.comp_map, cityp_loc, MAP_SEA);

        // count items of interest on the continent
        let counts = self.w.vmap_cont_scan(&self.ai.cont_map, &self.w.comp_map);
        let mut comp_ac = 0; // no army producing computer cities

        for i in 0..self.w.map_size {
            if self.ai.cont_map[i] != 0 {
                // for each cell of continent
                if self.w.comp_map[i].contents == b'X' {
                    let p = self.w.find_city(i).expect("X cell without city");
                    assert!(self.w.city[p].owner == Owner::Comp);
                    if self.w.city[p].prod == Some(PieceType::Army) {
                        comp_ac += 1;
                    }
                }
            }
        }
        // see if anything of interest is on continent
        let mut interest = counts.unexplored != 0
            || counts.user_cities != 0
            || counts.user_objects[ARMY] != 0
            || counts.unowned_cities != 0;

        // we want one more army producer than enemy has cities
        // and one more if anything of interest on cont
        let mut need_count = counts.user_cities - comp_ac + interest as i32;
        if counts.user_cities != 0 {
            need_count += 1;
        }

        if need_count > 0 {
            // need an army producer?
            self.comp_set_prod(city, PieceType::Army);
            return;
        }

        // Produce armies in new cities if there is a city to attack.
        if counts.user_cities != 0 && self.w.city[city].prod.is_none() {
            self.comp_set_prod(city, PieceType::Army);
            return;
        }

        // Produce a TT and SAT if we don't have one.

        // count # of cities producing each piece
        let mut city_count = [0i32; NUM_OBJECTS];
        let mut total_cities = 0;

        for c in &self.w.city {
            if c.owner == Owner::Comp {
                if let Some(p) = c.prod {
                    city_count[p.idx()] += 1;
                    total_cities += 1;
                }
            }
        }
        self.ai.ratio = if total_cities <= 10 {
            RATIO1
        } else if total_cities <= 20 {
            RATIO2
        } else if total_cities <= 30 {
            RATIO3
        } else {
            RATIO4
        };

        let prod = self.w.city[city].prod;

        // if we have one army producer, and this is it, return
        if city_count[ARMY] == 1 && prod == Some(PieceType::Army) {
            return;
        }

        // first available non-lake becomes a tt producer
        if city_count[TRANSPORT] == 0 {
            if !is_lake {
                self.comp_set_prod(city, PieceType::Transport);
                return;
            }
            // if we have one army producer that is not on a lake,
            // produce armies here instead
            if city_count[ARMY] == 1 {
                let found = self
                    .w
                    .city
                    .iter()
                    .position(|c| c.owner == Owner::Comp && c.prod == Some(PieceType::Army));

                if let Some(i) = found {
                    let loc = self.w.city[i].loc;
                    if !self.lake(loc) {
                        self.comp_set_prod(city, PieceType::Army);
                        return;
                    }
                }
            }
        }

        // (The C code has a disabled block here that would build a satellite.)

        // don't change prod from armies if something on continent
        if prod == Some(PieceType::Army) && interest {
            return;
        }

        // Produce armies in new cities if there is a city to attack.
        if counts.unowned_cities != 0 && prod.is_none() {
            self.comp_set_prod(city, PieceType::Army);
            return;
        }

        // Set production to item most needed.  Continents with one city and
        // nothing interesting may not produce armies.  We set production for
        // unset cities, and change production for cities that produce
        // objects for which we have many city producers.  Ship producers on
        // lakes also get there production changed.

        interest = counts.comp_cities != 1 || interest;

        if prod.is_none()
            || (prod == Some(PieceType::Army) && counts.comp_cities == 1)
            || self.overproduced(city, &city_count)
            || (prod.is_some_and(|p| p.idx() > FIGHTER) && is_lake)
        {
            self.comp_set_needed(city, &mut city_count, interest, is_lake);
        }
    }

    /// Set production for a computer city to a given type.  Don't reset
    /// production if it is already correct.
    fn comp_set_prod(&mut self, city: usize, ty: PieceType) {
        if self.w.city[city].prod == Some(ty) {
            return;
        }

        let loc = self.w.city[city].loc;
        let from = prod_int(self.w.city[city].prod);
        self.pdebug_at(loc, |d| {
            format!(
                "Changing city prod at {} from {} to {}\n",
                d,
                from,
                ty.idx()
            )
        });
        let c = &mut self.w.city[city];
        c.prod = Some(ty);
        c.work = -((PIECE_ATTR[ty.idx()].build_time / 5) as i64);
    }

    /// See if a city is producing an object which is being overproduced.
    fn overproduced(&self, city: usize, city_count: &[i32; NUM_OBJECTS]) -> bool {
        let prod = prod_int(self.w.city[city].prod);
        let ratio = &self.ai.ratio;

        for i in 0..NUM_OBJECTS {
            // return true if changing production would improve balance
            if i as i32 != prod
                && ((city_count[prod as usize] - 1) as i64 * ratio[i] as i64
                    > (city_count[i] + 1) as i64 * ratio[prod as usize] as i64)
            {
                return true;
            }
        }
        false
    }

    /// See if one type of production is needed more than another type.
    /// Return the most-needed type of production.
    fn need_more(&self, city_count: &[i32; NUM_OBJECTS], prod1: usize, prod2: usize) -> usize {
        let ratio = &self.ai.ratio;
        if city_count[prod1] as i64 * ratio[prod2] as i64
            <= city_count[prod2] as i64 * ratio[prod1] as i64
        {
            prod1
        } else {
            prod2
        }
    }

    /// Figure out the most needed type of production.  We are passed a flag
    /// telling us if armies are ok to produce.
    fn comp_set_needed(
        &mut self,
        city: usize,
        city_count: &mut [i32; NUM_OBJECTS],
        army_ok: bool,
        is_lake: bool,
    ) {
        if !army_ok {
            city_count[ARMY] = INFINITY;
        }

        if is_lake {
            // choose fighter or army
            let t = self.need_more(city_count, ARMY, FIGHTER);
            self.comp_set_prod(city, PieceType::from_index(t).unwrap());
            return;
        }
        // don't choose fighter
        city_count[FIGHTER] = INFINITY;

        let mut best_prod = ARMY; // default
        for prod in 0..NUM_OBJECTS {
            best_prod = self.need_more(city_count, best_prod, prod);
        }
        self.comp_set_prod(city, PieceType::from_index(best_prod).unwrap());
    }

    /// See if a city is on a lake.  We define a lake to be a body of water
    /// (where cities are considered to be water) that does not touch either
    /// an attackable city or unexplored territory.
    ///
    /// Be careful, because we use the `emap`.  This predicts whether
    /// unexplored territory will be land or water.  The prediction should be
    /// helpful, because small bodies of water that enclose unexplored
    /// territory will appear as solid water.  Big bodies of water should have
    /// unexplored territory on the edges.
    fn lake(&mut self, loc: Loc) -> bool {
        self.w
            .vmap_cont(&mut self.ai.cont_map, &self.ai.emap, loc, MAP_LAND); // real_map lake
        let counts = self.w.vmap_cont_scan(&self.ai.cont_map, &self.ai.emap);

        !(counts.unowned_cities != 0 || counts.user_cities != 0 || counts.unexplored != 0)
    }

    /// Move all computer pieces.
    fn do_pieces(&mut self) {
        for i in 0..NUM_OBJECTS {
            // loop through obj lists
            let mut obj = self.w.comp_obj[MOVE_ORDER[i]];
            while let Some(o) = obj {
                // loop through objs in list
                let next_obj = self.w.object[o].piece_link.next;
                self.cpiece_move(o); // yup; move the object
                obj = next_obj;
            }
        }
    }

    /// Move a piece.  We loop until all the moves of a piece are made.
    /// Within the loop, we find a direction to move that will take us closer
    /// to an objective.
    fn cpiece_move(&mut self, obj: usize) {
        if self.w.object[obj].ptype == PieceType::Satellite {
            self.move_sat(obj);
            return;
        }

        let ptype = self.w.object[obj].ptype;
        self.w.object[obj].moved = 0; // not moved yet
        let mut changed_loc = false; // not changed yet
        let max_hits = PIECE_ATTR[ptype.idx()].max_hits;

        if ptype == PieceType::Fighter {
            // init fighter range
            let loc = self.w.object[obj].loc;
            if self.w.find_city(loc).is_some() {
                self.w.object[obj].range = PIECE_ATTR[FIGHTER].range as i16;
            }
        }

        while self.w.object[obj].moved < self.w.obj_moves(obj) {
            let saved_loc = self.w.object[obj].loc; // remember starting location
            self.move1(obj);
            if saved_loc != self.w.object[obj].loc {
                changed_loc = true;
            }

            if ptype == PieceType::Fighter && self.w.object[obj].hits > 0 {
                let loc = self.w.object[obj].loc;
                if self.w.comp_map[loc].contents == b'X' {
                    self.w.object[obj].moved = PIECE_ATTR[FIGHTER].speed;
                } else if self.w.object[obj].range <= 0 {
                    self.pdebug_at(loc, |d| format!("Fighter at {} crashed and burned\n", d));
                    let d = self.ldisp(loc);
                    self.ui
                        .ksend(&format!("Fighter at {} crashed and burned\n", d));
                    self.kill_obj(obj, loc); // crash & burn
                }
            }
        }
        // if a boat is in port, damaged, and never moved, fix some damage
        let o = &self.w.object[obj];
        if o.hits > 0 // live piece?
            && !changed_loc // object never changed location?
            && ptype != PieceType::Army && ptype != PieceType::Fighter // it is a boat?
            && o.hits != max_hits // it is damaged?
            && self.w.comp_map[o.loc].contents == b'X'
        // it is in port?
        {
            self.w.object[obj].hits += 1; // fix some damage
        }
    }

    /// Move a piece one square.
    fn move1(&mut self, obj: usize) {
        match self.w.object[obj].ptype {
            PieceType::Army => self.army_move(obj),
            PieceType::Transport => self.transport_move(obj),
            PieceType::Fighter => self.fighter_move(obj),
            _ => self.ship_move(obj),
        }
    }

    /// Move an army.
    ///
    /// This is a multi-step algorithm:
    ///
    /// 1. See if there is an object we can attack immediately.  If so,
    ///    attack it.
    /// 2. Look for the nearest land objective.
    /// 3. If we find an objective reachable by land, figure out how far away
    ///    that objective is.  Based on the found objective, also figure out
    ///    how close a loadable tt must be to be of interest.  If the
    ///    objective is closer than the tt must be, head towards the
    ///    objective.
    /// 4. Otherwise, look for the nearest loading tt (or tt producing city).
    ///    If the nearest loading tt is farther than our land objective, head
    ///    towards the land objective.
    /// 5. Otherwise, head for the tt.
    /// 6. If we still have no destination and we are in a city, attempt to
    ///    leave the city.
    /// 7. Once we have a destination, find the best move toward that
    ///    destination.  (If there is no destination, sit around and wait.)
    fn army_move(&mut self, obj: usize) {
        let cross_cost: i32; // cost to enter water

        self.w.object[obj].func = 0; // army doesn't want a tt
        let loc = self.w.object[obj].loc;
        if self.w.vmap_at_sea(&self.w.comp_map, loc) {
            // army can't move?
            let _ = self.load_army(obj);
            self.w.object[obj].moved = PIECE_ATTR[ARMY].speed;
            if self.w.object[obj].ship.is_none() {
                self.w.object[obj].func = 1; // load army on ship
            }
            return;
        }
        let mut new_loc = if self.w.object[obj].ship.is_some() {
            self.w.find_attack(loc, ARMY_ATTACK, "+*")
        } else {
            self.w.find_attack(loc, ARMY_ATTACK, ".+*")
        };

        if new_loc != loc {
            // something to attack?
            self.attack(obj, new_loc); // attack it
            if self.w.real_map[new_loc].contents == MAP_SEA // moved to ocean?
                && self.w.object[obj].hits > 0
            {
                // object still alive?
                self.kill_obj(obj, new_loc);
                self.scan(Owner::User, new_loc); // rescan for user
            }
            return;
        }
        if let Some(ship) = self.w.object[obj].ship {
            if self.w.object[ship].func == 0 {
                if !self.load_army(obj) {
                    panic!("aborting"); // load army on best ship
                }
                return; // armies stay on a loading ship
            }
            self.make_unload_map();
            new_loc = self.pf.vmap_find_wlobj(
                &self.w,
                &mut self.ui,
                &mut self.ai.path_map,
                &self.ai.amap,
                loc,
                &TT_UNLOAD,
            );
            self.move_objective(obj, false, new_loc, " ");
            return;
        }

        new_loc = self.pf.vmap_find_lobj(
            &self.w,
            &mut self.ui,
            &mut self.ai.path_map,
            &self.w.comp_map,
            loc,
            &ARMY_FIGHT,
        );

        if new_loc != loc {
            // something interesting on land?
            let base = match self.w.comp_map[new_loc].contents {
                b'A' | b'O' => 60, // high cost if enemy present
                MAP_CITY => 30,    // medium cost for attackable city
                b' ' => 14,        // low cost for exploring
                _ => panic!("aborting"),
            };
            cross_cost = self.ai.path_map[new_loc].cost * 2 - base;
        } else {
            cross_cost = INFINITY;
        }

        if new_loc == loc || cross_cost > 0 {
            // see if there is something interesting to load
            self.make_army_load_map(obj);
            let new_loc2 = self.pf.vmap_find_lwobj(
                &self.w,
                &mut self.ui,
                &mut self.ai.path_map2,
                &self.ai.amap,
                loc,
                &ARMY_LOAD,
                cross_cost,
            );

            if new_loc2 != loc {
                // found something?
                self.board_ship(obj, new_loc2);
                return;
            }
        }

        self.move_objective(obj, false, new_loc, " ");
    }

    /// Remove pruned explore locs from the temp view map.
    fn unmark_explore_locs(&mut self) {
        for i in 0..self.w.map_size {
            if self.w.real_map[i].on_board && self.ai.amap[i].contents == b' ' {
                self.ai.amap[i].contents = self.ai.emap[i].contents;
            }
        }
    }

    /// Make a load map.  We copy the view map and mark each loading
    /// transport and tt producing city with a `'$'`.
    fn make_army_load_map(&mut self, obj: usize) {
        self.ai.amap.copy_from_slice(&self.w.comp_map);

        // mark loading transports or cities building transports
        for p in self
            .w
            .iter_list(self.w.comp_obj[TRANSPORT], LinkKind::Piece)
        {
            if self.w.object[p].func == 0 {
                // loading tt?
                self.ai.amap[self.w.object[p].loc].contents = b'$';
            }
        }

        for i in 0..self.w.num_city {
            let c = &self.w.city[i];
            if c.owner == Owner::Comp && c.prod == Some(PieceType::Transport) {
                if self.w.nearby_load(obj, c.loc) {
                    self.ai.amap[c.loc].contents = b'x'; // army is nearby so it can load
                } else if self.w.nearby_count(c.loc) < PIECE_ATTR[TRANSPORT].capacity {
                    self.ai.amap[c.loc].contents = b'x'; // city needs armies
                }
            }
        }

        if self.w.print_vmap == b'A' {
            self.ui.print_xzoom(&self.w, &self.ai.amap);
        }
    }

    /// Make load map for a ship.
    fn make_tt_load_map(&mut self) {
        self.ai.amap.copy_from_slice(&self.w.comp_map);

        // mark loading armies
        for p in self.w.iter_list(self.w.comp_obj[ARMY], LinkKind::Piece) {
            if self.w.object[p].func == 1 {
                // loading army?
                self.ai.amap[self.w.object[p].loc].contents = b'$';
            }
        }

        if self.w.print_vmap == b'L' {
            self.ui.print_xzoom(&self.w, &self.ai.amap);
        }
    }

    /// Make an unload map.  We copy the view map.  We then create a
    /// continent map.  For each of our cities, we mark out the continent
    /// that city is on.  Then, for each city that we don't own and which
    /// doesn't appear on our continent map, we set that square to a digit.
    ///
    /// We want to assign weights to each attackable city.  Cities are more
    /// valuable if they are on a continent which has lots of cities.  Cities
    /// are also valuable if either it will be easy for us to take over the
    /// continent, or if we need to defend that continent from an enemy.
    ///
    /// To implement the above, we assign numbers to each city as follows:
    ///
    /// a. if unowned_cities > user_cities && comp_cities == 0:
    ///    set number to min (total_cities, 9)
    /// b. if comp_cities != 0 && user_cities != 0:
    ///    set number to min (total_cities, 9)
    /// c. if enemy_cities == 1 && total_cities == 1, set number to 2.
    ///    (taking the sole enemy city on a continent is as good as getting a
    ///    two city continent)
    /// d. Any other attackable city is marked with a '0'.
    fn make_unload_map(&mut self) {
        self.ai.amap.copy_from_slice(&self.w.comp_map);
        self.unmark_explore_locs();

        self.ai.owncont_map.iter_mut().for_each(|c| *c = 0); // nothing marked

        for i in 0..self.w.num_city {
            if self.w.city[i].owner == Owner::Comp {
                let loc = self.w.city[i].loc;
                self.w
                    .vmap_mark_up_cont(&mut self.ai.owncont_map, &self.ai.amap, loc, MAP_SEA);
            }
        }

        for i in 0..self.w.map_size {
            if chr_index(b"O*", self.w.comp_map[i].contents).is_some() {
                self.w
                    .vmap_cont(&mut self.ai.tcont_map, &self.ai.amap, i, MAP_SEA); // real_map continent
                let counts = self.w.vmap_cont_scan(&self.ai.tcont_map, &self.ai.amap);

                let mut total_cities =
                    counts.unowned_cities + counts.user_cities + counts.comp_cities;

                if total_cities > 9 {
                    total_cities = 0;
                }

                self.ai.amap[i].contents = if counts.user_cities != 0 && counts.comp_cities != 0 {
                    b'0' + total_cities as u8
                } else if counts.unowned_cities > counts.user_cities && counts.comp_cities == 0 {
                    b'0' + total_cities as u8
                } else if counts.user_cities == 1 && counts.comp_cities == 0 {
                    b'2'
                } else {
                    b'0'
                };
            }
        }
        if self.w.print_vmap == b'U' {
            self.ui.print_xzoom(&self.w, &self.ai.amap);
        }
    }

    /// Load an army onto a ship.  First look for an adjacent ship.  If that
    /// doesn't work, move to the objective, trying to be close to the ocean.
    fn board_ship(&mut self, obj: usize, dest: Loc) {
        if !self.load_army(obj) {
            self.w.object[obj].func = 1; // loading
            self.move_objective(obj, true, dest, "t.");
        }
    }

    /// Load an army onto the most full non-full ship.
    fn load_army(&mut self, obj: usize) -> bool {
        let (oloc, oowner, oship) = {
            let o = &self.w.object[obj];
            (o.loc, o.owner, o.ship)
        };
        let mut p = self.w.find_best_tt(oship, oloc, oowner); // look here first

        for i in 0..8 {
            // try surrounding squares
            let x_loc = self.w.wrap_map_loc(oloc + self.w.dir_offset[i]);
            if self.w.real_map[x_loc].on_board {
                p = self.w.find_best_tt(p, x_loc, oowner);
            }
        }
        let p = match p {
            None => return false, // no tt to be found
            Some(p) => p,
        };

        if self.w.object[p].loc == oloc {
            // stay in same place
            self.w.object[obj].moved = PIECE_ATTR[ARMY].speed;
        } else {
            let ploc = self.w.object[p].loc;
            self.move_obj(obj, ploc); // move to square with ship
        }

        if Some(p) != self.w.object[obj].ship {
            // reload army to new ship
            self.w.disembark(obj);
            self.w.embark(p, obj);
        }
        true
    }

    /// Move a transport.
    ///
    /// There are two kinds of transports: loading and unloading.
    ///
    /// Loading transports move toward loading armies.  Unloading transports
    /// move toward attackable cities on unowned continents.
    ///
    /// An empty transport is willing to attack adjacent enemy transports.
    /// Transports become 'loading' when empty, and 'unloading' when full.
    fn transport_move(&mut self, obj: usize) {
        let loc = self.w.object[obj].loc;

        // empty transports can attack
        if self.w.object[obj].count == 0 {
            // empty?
            self.w.object[obj].func = 0; // transport is loading
            let new_loc = self.w.find_attack(loc, TT_ATTACK, ".");
            if new_loc != loc {
                // something to attack?
                self.attack(obj, new_loc); // attack it
                return;
            }
        }

        if self.w.object[obj].count == self.w.obj_capacity(obj) {
            // full?
            self.w.object[obj].func = 1; // unloading
        }

        if self.w.object[obj].func == 0 {
            // loading?
            self.make_tt_load_map();
            let mut new_loc = self.pf.vmap_find_wlobj(
                &self.w,
                &mut self.ui,
                &mut self.ai.path_map,
                &self.ai.amap,
                loc,
                &TT_LOAD,
            );

            if new_loc == loc {
                // nothing to load?
                self.ai.amap.copy_from_slice(&self.w.comp_map);
                self.unmark_explore_locs();
                if self.w.print_vmap == b'S' {
                    self.ui.print_xzoom(&self.w, &self.ai.amap);
                }
                new_loc = self.pf.vmap_find_wobj(
                    &self.w,
                    &mut self.ui,
                    &mut self.ai.path_map,
                    &self.ai.amap,
                    loc,
                    &TT_EXPLORE,
                );
            }

            self.move_objective(obj, false, new_loc, "a ");
        } else {
            self.make_unload_map();
            let new_loc = self.pf.vmap_find_wlobj(
                &self.w,
                &mut self.ui,
                &mut self.ai.path_map,
                &self.ai.amap,
                loc,
                &TT_UNLOAD,
            );
            self.move_objective(obj, false, new_loc, " ");
        }
    }

    /// Move a fighter.
    ///
    /// 1. See if there is an object we can attack immediately.  If so,
    ///    attack it.
    /// 2. Otherwise, if fighter is low on fuel, move toward nearest city if
    ///    there is one in range.
    /// 3. Otherwise, look for an objective.
    fn fighter_move(&mut self, obj: usize) {
        let loc = self.w.object[obj].loc;

        let mut new_loc = self.w.find_attack(loc, FIGHTER_ATTACK, ".+");
        if new_loc != loc {
            // something to attack?
            self.attack(obj, new_loc); // attack it
            return;
        }
        // return to base if low on fuel
        let (d, city_loc) = self.w.find_nearest_city(loc, Owner::Comp);
        new_loc = city_loc;
        if self.w.object[obj].range as i32 <= d + 2 {
            if new_loc != loc {
                new_loc = self.pf.vmap_find_dest(
                    &self.w,
                    &mut self.ui,
                    &mut self.ai.path_map,
                    &self.w.comp_map,
                    loc,
                    new_loc,
                    Owner::Comp,
                    T_AIR,
                );
            }
        } else {
            new_loc = loc;
        }

        if new_loc == loc {
            // no nearby city?
            new_loc = self.pf.vmap_find_aobj(
                &self.w,
                &mut self.ui,
                &mut self.ai.path_map,
                &self.w.comp_map,
                loc,
                &FIGHTER_FIGHT,
            );
        }
        self.move_objective(obj, false, new_loc, " ");
    }

    /// Move a ship.
    ///
    /// Attack anything adjacent.  If nothing adjacent, explore or look for
    /// something to attack.
    fn ship_move(&mut self, obj: usize) {
        let loc = self.w.object[obj].loc;
        let ptype = self.w.object[obj].ptype;
        let new_loc;
        let adj_list: &str;

        if self.w.object[obj].hits < PIECE_ATTR[ptype.idx()].max_hits {
            // head to port
            if self.w.comp_map[loc].contents == b'X' {
                // stay in port
                self.w.object[obj].moved = PIECE_ATTR[ptype.idx()].speed;
                return;
            }
            new_loc = self.pf.vmap_find_wobj(
                &self.w,
                &mut self.ui,
                &mut self.ai.path_map,
                &self.w.comp_map,
                loc,
                &SHIP_REPAIR,
            );
            adj_list = ".";
        } else {
            let attack_loc = self.w.find_attack(loc, SHIP_ATTACK, ".");
            if attack_loc != loc {
                // something to attack?
                self.attack(obj, attack_loc); // attack it
                return;
            }
            // look for an objective
            self.ai.amap.copy_from_slice(&self.w.comp_map);
            self.unmark_explore_locs();
            if self.w.print_vmap == b'S' {
                self.ui.print_xzoom(&self.w, &self.ai.amap);
            }

            new_loc = self.pf.vmap_find_wobj(
                &self.w,
                &mut self.ui,
                &mut self.ai.path_map,
                &self.ai.amap,
                loc,
                &SHIP_FIGHT,
            );
            adj_list = SHIP_FIGHT.objectives;
        }

        self.move_objective(obj, false, new_loc, adj_list);
    }

    /// Move to an objective.  `second` selects which of the two path maps
    /// (`path_map` or `path_map2`) holds the path to follow.
    fn move_objective(&mut self, obj: usize, second: bool, new_loc: Loc, adj_list: &str) {
        let mut pathmap = std::mem::take(if second {
            &mut self.ai.path_map2
        } else {
            &mut self.ai.path_map
        });
        self.move_objective_pm(obj, &mut pathmap, new_loc, adj_list);
        *(if second {
            &mut self.ai.path_map2
        } else {
            &mut self.ai.path_map
        }) = pathmap;
    }

    fn move_objective_pm(
        &mut self,
        obj: usize,
        pathmap: &mut Grid<PathCell>,
        new_loc: Loc,
        adj_list: &str,
    ) {
        let (oloc, ptype) = {
            let o = &self.w.object[obj];
            (o.loc, o.ptype)
        };

        if new_loc == oloc {
            let o = &mut self.w.object[obj];
            o.moved = PIECE_ATTR[ptype.idx()].speed;
            o.range = o.range.wrapping_sub(1);
            let func = o.func;
            self.pdebug_at(oloc, |d| {
                format!(
                    "No destination found for {} at {}; func={}\n",
                    ptype.idx(),
                    d,
                    func
                )
            });
            return;
        }
        let old_loc = oloc; // remember where we are
        let old_dest = new_loc; // and where we're going

        let d = self.w.dist(new_loc, oloc);
        let mut reuse = true; // try to reuse unless we learn otherwise

        if self.w.comp_map[new_loc].contents == b' ' && d == 2 {
            // are we exploring?
            self.w.vmap_mark_adjacent(pathmap, oloc);
            reuse = false;
        } else {
            self.w.vmap_mark_path(pathmap, new_loc); // find routes to destination
        }

        // path terrain and move terrain may differ
        let terrain = match ptype {
            PieceType::Army => "+",
            PieceType::Fighter => "+.X",
            _ => ".X",
        };

        let mut new_loc = self.w.vmap_find_dir(
            &mut self.ui,
            pathmap,
            &self.w.comp_map,
            oloc,
            terrain,
            adj_list,
        );

        if new_loc == oloc // path is blocked?
            && (ptype != PieceType::Army || self.w.object[obj].ship.is_none())
        {
            // don't unblock armies on a ship
            self.w.vmap_mark_near_path(pathmap, oloc);
            reuse = false;
            new_loc = self.w.vmap_find_dir(
                &mut self.ui,
                pathmap,
                &self.w.comp_map,
                oloc,
                terrain,
                adj_list,
            );
        }

        // encourage army to leave city
        if new_loc == oloc && self.w.real_map[oloc].city.is_some() && ptype == PieceType::Army {
            new_loc = self.w.move_away(&self.w.comp_map, oloc, "+");
            reuse = false;
        }
        if new_loc == oloc {
            self.w.object[obj].moved = PIECE_ATTR[ptype.idx()].speed;

            if ptype == PieceType::Army && self.w.object[obj].ship.is_some() {
                // nothing
            } else {
                let func = self.w.object[obj].func;
                self.pdebug_at(oloc, |d| {
                    format!(
                        "Cannot move {} at {} toward objective; func={}\n",
                        ptype.idx(),
                        d,
                        func
                    )
                });
            }
        } else {
            self.move_obj(obj, new_loc);
        }

        // Try to make more moves using same path map.
        let o = &self.w.object[obj];
        if reuse && o.moved < self.w.obj_moves(obj) && o.loc != old_dest {
            let attack_list: &str;
            let terrain: &str;
            // check for immediate attack
            match ptype {
                PieceType::Fighter => {
                    if self.w.comp_map[old_dest].contents != b'X' // watch fuel
                        && o.range as i64 <= PIECE_ATTR[FIGHTER].range / 2
                    {
                        return;
                    }
                    attack_list = FIGHTER_ATTACK;
                    terrain = "+.";
                }
                PieceType::Army => {
                    attack_list = ARMY_ATTACK;
                    terrain = if o.ship.is_some() { "+*" } else { "+.*" };
                }
                PieceType::Transport => {
                    terrain = ".*";
                    attack_list = if o.cargo.is_some() { TT_ATTACK } else { "*O" };
                    // causes tt to wake up
                }
                _ => {
                    attack_list = SHIP_ATTACK;
                    terrain = ".";
                }
            }
            if self.w.find_attack(o.loc, attack_list, terrain) != o.loc {
                return;
            }

            // clear old path
            pathmap[old_loc].terrain = T_UNKNOWN;
            for d in 0..8 {
                let nl = self.w.wrap_map_loc(old_loc + self.w.dir_offset[d]);
                pathmap[nl].terrain = T_UNKNOWN;
            }
            // pathmap is already marked, but this should work
            self.move_objective_pm(obj, pathmap, old_dest, adj_list);
        }
    }

    /// Check to see if the game is over.  We count the number of cities
    /// owned by each side.  If either side has no cities and no armies, then
    /// the game is over.  If the computer has less than half as many cities
    /// and armies as the user, then the computer will give up.
    fn check_endgame(&mut self) {
        self.w.date += 1; // one more turn has passed
        if self.w.win != 0 {
            return; // we already know game is over
        }

        let nuser_city = self
            .w
            .city
            .iter()
            .filter(|c| c.owner == Owner::User)
            .count() as i32;
        let ncomp_city = self
            .w
            .city
            .iter()
            .filter(|c| c.owner == Owner::Comp)
            .count() as i32;
        let nuser_army = self
            .w
            .iter_list(self.w.user_obj[ARMY], LinkKind::Piece)
            .count() as i32;
        let ncomp_army = self
            .w
            .iter_list(self.w.comp_obj[ARMY], LinkKind::Piece)
            .count() as i32;

        if ncomp_city < nuser_city / 3 && ncomp_army < nuser_army / 3 {
            self.ui.clear_screen();
            self.ui.prompt("The computer acknowledges defeat. Do");
            self.ui.ksend("The computer acknowledges defeat.");
            self.ui.error("you wish to smash the rest of the enemy?");

            if self.ui.get_chx() != b'Y' {
                self.empend();
            }
            self.ui
                .announce("\nThe enemy inadvertantly revealed its code used for");
            self.ui
                .announce("\nreceiving battle information. You can display what");
            self.ui
                .announce("\nthey've learned with the ''E'' command.");
            self.w.resigned = true;
            self.w.win = RATIO_WIN;
            self.w.automove = false;
        } else if ncomp_city == 0 && ncomp_army == 0 {
            self.ui.clear_screen();
            self.ui
                .announce("The enemy is incapable of defeating you.\n");
            self.ui
                .announce("You are free to rape the empire as you wish.\n");
            self.ui
                .announce("There may be, however, remnants of the enemy fleet\n");
            self.ui.announce("to be routed out and destroyed.\n");
            self.w.win = WIPEOUT_WIN;
            self.w.automove = false;
        } else if nuser_city == 0 && nuser_army == 0 {
            self.ui.clear_screen();
            self.ui.announce("You have been rendered incapable of\n");
            self.ui
                .announce("defeating the rampaging enemy fascists! The\n");
            self.ui
                .announce("empire is lost. If you have any ships left, you\n");
            self.ui.announce("may attempt to harass enemy shipping.");
            self.w.win = 1;
            self.w.automove = false;
        }
    }
}
