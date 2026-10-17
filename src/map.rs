//! Routines for playing around with view maps, real maps, path maps, and
//! cont maps (`map.c`).

use crate::data::*;
use crate::state::World;
use crate::term::Ui;
use crate::types::*;

impl World {
    /// Return the corresponding playable square across a map seam.
    pub fn wrap_map_loc(&self, loc: Loc) -> Loc {
        if !self.tflag || loc < 0 || loc >= self.map_size {
            return loc;
        }

        let mut row = self.loc_row(loc);
        let mut col = self.loc_col(loc);
        if row > 0 && row < self.map_height - 1 && col > 0 && col < self.map_width - 1 {
            return loc;
        }

        if row == 0 {
            row = self.map_height - 2;
        } else if row == self.map_height - 1 {
            row = 1;
        }
        if col == 0 {
            col = self.map_width - 2;
        } else if col == self.map_width - 1 {
            col = 1;
        }

        let loc = self.row_col_loc(row, col);
        assert!(row > 0 && row < self.map_height - 1 && col > 0 && col < self.map_width - 1);
        loc
    }

    /// Map out a continent.  We are given a location on the continent.  We
    /// mark each square that is part of the continent and unexplored
    /// territory adjacent to the continent.  By adjusting the value of
    /// `bad_terrain`, this routine can map either continents of land, or
    /// lakes.
    pub fn vmap_cont(
        &self,
        cont_map: &mut Grid<i32>,
        vmap: &Grid<ViewCell>,
        loc: Loc,
        bad_terrain: u8,
    ) {
        cont_map.iter_mut().for_each(|c| *c = 0);
        self.vmap_mark_up_cont(cont_map, vmap, loc, bad_terrain);
    }

    /// Mark all squares of a continent and the squares that are adjacent to
    /// the continent which are on the board.  Our passed location is known to
    /// be either on the continent or adjacent to the continent.
    pub fn vmap_mark_up_cont(
        &self,
        cont_map: &mut Grid<i32>,
        vmap: &Grid<ViewCell>,
        loc: Loc,
        bad_terrain: u8,
    ) {
        let mut from: Vec<Loc> = vec![loc];
        let mut to: Vec<Loc> = Vec::new();
        cont_map[loc] = 1; // loc is on continent

        while !from.is_empty() {
            to.clear(); // nothing in new perimeter yet

            for &cur in &from {
                // expand perimeter
                for j in 0..8 {
                    let new_loc = self.wrap_map_loc(cur + self.dir_offset[j]);
                    if !self.real_map[new_loc].on_board {
                        continue;
                    }

                    if cont_map[new_loc] == 0 {
                        // mark, but don't expand, unexplored territory
                        if vmap[new_loc].contents == b' ' {
                            cont_map[new_loc] = 1;
                        } else {
                            let this_terrain = match vmap[new_loc].contents {
                                MAP_LAND => MAP_LAND,
                                MAP_SEA => MAP_SEA,
                                _ => self.real_map[new_loc].contents,
                            };

                            if this_terrain != bad_terrain {
                                // on continent?
                                cont_map[new_loc] = 1;
                                to.push(new_loc);
                            }
                        }
                    }
                }
            }
            std::mem::swap(&mut from, &mut to);
        }
    }

    /// Map out a continent.  We are given a location on the continent.  We
    /// mark each square that is part of the continent.  By adjusting the
    /// value of `bad_terrain`, this routine can map either continents of
    /// land, or lakes.
    pub fn rmap_cont(&self, cont_map: &mut Grid<i32>, loc: Loc, bad_terrain: u8) {
        cont_map.iter_mut().for_each(|c| *c = 0);
        if !self.real_map[loc].on_board || self.real_map[loc].contents == bad_terrain {
            return; // off board
        }

        let mut pending: Vec<Loc> = vec![loc];
        cont_map[loc] = 1;

        while let Some(loc) = pending.pop() {
            for i in 0..8 {
                let new_loc = self.wrap_map_loc(loc + self.dir_offset[i]);
                if self.real_map[new_loc].on_board
                    && cont_map[new_loc] == 0
                    && self.real_map[new_loc].contents != bad_terrain
                {
                    cont_map[new_loc] = 1;
                    pending.push(new_loc);
                }
            }
        }
    }

    /// Scan a continent recording items of interest on the continent.
    pub fn vmap_cont_scan(&self, cont_map: &Grid<i32>, vmap: &Grid<ViewCell>) -> ScanCounts {
        let mut counts = ScanCounts::default();

        for i in 0..self.map_size {
            if cont_map[i] != 0 {
                // cell on continent?
                counts.size += 1;

                match vmap[i].contents {
                    b' ' => counts.unexplored += 1,
                    b'O' => counts.user_cities += 1,
                    b'A' => counts.user_objects[ARMY] += 1,
                    b'F' => counts.user_objects[FIGHTER] += 1,
                    b'P' => counts.user_objects[PATROL] += 1,
                    b'D' => counts.user_objects[DESTROYER] += 1,
                    b'S' => counts.user_objects[SUBMARINE] += 1,
                    b'T' => counts.user_objects[TRANSPORT] += 1,
                    b'C' => counts.user_objects[CARRIER] += 1,
                    b'B' => counts.user_objects[BATTLESHIP] += 1,
                    b'X' => counts.comp_cities += 1,
                    b'a' => counts.comp_objects[ARMY] += 1,
                    b'f' => counts.comp_objects[FIGHTER] += 1,
                    b'p' => counts.comp_objects[PATROL] += 1,
                    b'd' => counts.comp_objects[DESTROYER] += 1,
                    b's' => counts.comp_objects[SUBMARINE] += 1,
                    b't' => counts.comp_objects[TRANSPORT] += 1,
                    b'c' => counts.comp_objects[CARRIER] += 1,
                    b'b' => counts.comp_objects[BATTLESHIP] += 1,
                    MAP_CITY => counts.unowned_cities += 1,
                    MAP_LAND => {}
                    MAP_SEA => {}
                    _ => {
                        // check for city underneath
                        if self.real_map[i].contents == MAP_CITY {
                            let c = self.real_map[i].city.expect("city cell without city");
                            match self.city[c].owner {
                                Owner::User => counts.user_cities += 1,
                                Owner::Comp => counts.comp_cities += 1,
                                Owner::Unowned => counts.unowned_cities += 1,
                            }
                        }
                    }
                }
            }
        }
        counts
    }

    /// Scan a real map as above.  Only the `size` and `unowned_cities` fields
    /// are valid.
    pub fn rmap_cont_scan(&self, cont_map: &Grid<i32>) -> ScanCounts {
        let mut counts = ScanCounts::default();

        for i in 0..self.map_size {
            if cont_map[i] != 0 {
                // cell on continent?
                counts.size += 1;
                if self.real_map[i].contents == MAP_CITY {
                    counts.unowned_cities += 1;
                }
            }
        }
        counts
    }

    /// Return true if a location is on the edge of a continent.
    pub fn map_cont_edge(&self, cont_map: &Grid<i32>, loc: Loc) -> bool {
        if cont_map[loc] == 0 {
            return false; // not on continent
        }
        for i in 0..8 {
            let j = self.wrap_map_loc(loc + self.dir_offset[i]);
            if cont_map[j] == 0 {
                return true; // edge of continent
            }
        }
        false
    }

    /// Prune unexplored territory.  We take a view map and we modify it so
    /// that unexplored territory that is adjacent to a lot of land or a lot
    /// of water is marked as being either that land or water.  So basically,
    /// we are making a prediction about what we expect for land and water.
    /// We iterate this algorithm until either the next iteration would remove
    /// all unexplored territory, or there is nothing more about which we can
    /// make an assumption.
    ///
    /// First, we use a pathmap to save the number of adjacent land and water
    /// cells for each unexplored cell.  Cells which have adjacent explored
    /// territory are placed in a perimeter list.  We also count the number of
    /// cells that are not unexplored.
    ///
    /// We now take this perimeter list and make high-probability predictions.
    ///
    /// Then we round things off by making one pass of medium probability
    /// predictions.
    ///
    /// Then we make multiple passes extending our predictions.
    ///
    /// We stop if at any point all remaining unexplored cells are in a
    /// perimeter list, or if no predictions were made during one of the final
    /// passes.
    ///
    /// Unlike other algorithms, here we deal with "off board" locations.  So
    /// be careful.
    pub fn vmap_prune_explore_locs(&self, ui: &mut Ui, vmap: &mut Grid<ViewCell>) {
        let size = self.map_size;
        let width = self.map_width;
        let mut pmap: Grid<PathCell> = Grid::new(size as usize, PathCell::default());
        let mut from: Vec<Loc> = Vec::new();
        let mut to: Vec<Loc> = Vec::new();
        let mut explored: i64 = 0;

        // build initial path map and perimeter list
        for loc in 0..size {
            if vmap[loc].contents != b' ' {
                explored += 1;
            } else {
                // add unexplored cell to perim
                for i in 0..8 {
                    let new_loc = loc + self.dir_offset[i];
                    if new_loc < 0 || new_loc >= size {
                        // ignore off map
                    } else {
                        let new_loc = self.wrap_map_loc(new_loc);
                        if vmap[new_loc].contents == b' ' {
                            // ignore adjacent unexplored
                        } else if self.real_map[new_loc].contents != MAP_SEA {
                            pmap[loc].cost += 1; // count land
                        } else {
                            pmap[loc].inc_cost += 1; // count water
                        }
                    }
                }
                if pmap[loc].cost != 0 || pmap[loc].inc_cost != 0 {
                    from.push(loc);
                }
            }
        }

        if self.print_vmap == b'I' {
            ui.print_xzoom(self, vmap);
        }

        loop {
            // do high probability predictions
            if from.len() as i64 + explored == size {
                return;
            }
            to.clear();
            let mut copied: usize = 0;

            for i in 0..from.len() {
                let loc = from[i];
                let (cost, inc) = (pmap[loc].cost, pmap[loc].inc_cost);
                let edge = loc < width || loc >= size - width;
                let corner = loc == 0 || loc == size - 1;
                if cost >= 5 {
                    self.expand_prune(vmap, &mut pmap, loc, T_LAND, &mut to, &mut explored);
                } else if inc >= 5 {
                    self.expand_prune(vmap, &mut pmap, loc, T_WATER, &mut to, &mut explored);
                } else if edge && cost >= 3 {
                    self.expand_prune(vmap, &mut pmap, loc, T_LAND, &mut to, &mut explored);
                } else if edge && inc >= 3 {
                    self.expand_prune(vmap, &mut pmap, loc, T_WATER, &mut to, &mut explored);
                } else if corner && cost >= 2 {
                    self.expand_prune(vmap, &mut pmap, loc, T_LAND, &mut to, &mut explored);
                } else if corner && inc >= 2 {
                    self.expand_prune(vmap, &mut pmap, loc, T_WATER, &mut to, &mut explored);
                } else {
                    // copy perimeter cell
                    to.push(loc);
                    copied += 1;
                }
            }
            if copied == from.len() {
                break; // nothing expanded
            }
            std::mem::swap(&mut from, &mut to);
        }

        if self.print_vmap == b'I' {
            ui.print_xzoom(self, vmap);
        }

        // one pass for medium probability predictions
        if from.len() as i64 + explored == size {
            return;
        }
        to.clear();

        for i in 0..from.len() {
            let loc = from[i];
            if pmap[loc].cost > pmap[loc].inc_cost {
                self.expand_prune(vmap, &mut pmap, loc, T_LAND, &mut to, &mut explored);
            } else if pmap[loc].cost < pmap[loc].inc_cost {
                self.expand_prune(vmap, &mut pmap, loc, T_WATER, &mut to, &mut explored);
            } else {
                // copy perimeter cell
                to.push(loc);
            }
        }
        std::mem::swap(&mut from, &mut to);

        if self.print_vmap == b'I' {
            ui.print_xzoom(self, vmap);
        }

        // multiple low probability passes
        loop {
            // return if very little left to explore
            if from.len() as i64 + explored >= size - self.map_height {
                if self.print_vmap == b'I' {
                    ui.print_xzoom(self, vmap);
                }
                return;
            }
            to.clear();
            let mut copied: usize = 0;

            for i in 0..from.len() {
                let loc = from[i];
                let (cost, inc) = (pmap[loc].cost, pmap[loc].inc_cost);
                let edge = loc < width || loc >= size - width;
                if cost >= 4 && inc < 4 {
                    self.expand_prune(vmap, &mut pmap, loc, T_LAND, &mut to, &mut explored);
                } else if inc >= 4 && cost < 4 {
                    self.expand_prune(vmap, &mut pmap, loc, T_WATER, &mut to, &mut explored);
                } else if edge && cost > inc {
                    self.expand_prune(vmap, &mut pmap, loc, T_LAND, &mut to, &mut explored);
                } else if edge && inc > cost {
                    self.expand_prune(vmap, &mut pmap, loc, T_WATER, &mut to, &mut explored);
                } else {
                    // copy perimeter cell
                    to.push(loc);
                    copied += 1;
                }
            }
            if copied == from.len() {
                break; // nothing expanded
            }
            std::mem::swap(&mut from, &mut to);
        }
        if self.print_vmap == b'I' {
            ui.print_xzoom(self, vmap);
        }
    }

    /// Expand an unexplored cell.  We increment the land or water count of
    /// each neighbor.  Any neighbor that acquires a non-zero count is added
    /// to the `to` perimeter list.  The count of explored territory is
    /// incremented.
    ///
    /// Careful: `loc` may be "off board".
    fn expand_prune(
        &self,
        vmap: &mut Grid<ViewCell>,
        pmap: &mut Grid<PathCell>,
        loc: Loc,
        ty: i32,
        to: &mut Vec<Loc>,
        explored: &mut i64,
    ) {
        *explored += 1;

        vmap[loc].contents = if ty == T_LAND { MAP_LAND } else { MAP_SEA };

        for i in 0..8 {
            let new_loc = loc + self.dir_offset[i];
            if new_loc < 0 || new_loc >= self.map_size {
                continue;
            }

            let new_loc = self.wrap_map_loc(new_loc);
            if vmap[new_loc].contents == b' ' {
                if pmap[new_loc].cost == 0 && pmap[new_loc].inc_cost == 0 {
                    to.push(new_loc);
                }
                if ty == T_LAND {
                    pmap[new_loc].cost += 1;
                } else {
                    pmap[new_loc].inc_cost += 1;
                }
            }
        }
    }

    /// Starting with the destination, we backtrack toward the source marking
    /// all cells which are on a shortest path between the start and the
    /// destination.  To do this, we know the distance from the destination to
    /// the start.  The destination is on a path.  We then find the cells
    /// adjacent to the destination and nearest to the source and place them
    /// on the path.
    ///
    /// If we know square P is on the path, then S is on the path if S is
    /// adjacent to P, the cost to reach S is less than the cost to reach P,
    /// and the cost to move from S to P is the difference in cost between S
    /// and P.
    pub fn vmap_mark_path(&self, path_map: &mut Grid<PathCell>, dest: Loc) {
        if path_map[dest].cost == 0 {
            return; // reached end of path
        }
        if path_map[dest].terrain == T_PATH {
            return; // already marked
        }
        path_map[dest].terrain = T_PATH; // this square is on path
        let mut pending: Vec<Loc> = vec![dest];

        while let Some(dest) = pending.pop() {
            for n in 0..8 {
                let new_dest = self.wrap_map_loc(dest + self.dir_offset[n]);
                if self.real_map[new_dest].on_board
                    && path_map[new_dest].cost != 0
                    && path_map[new_dest].terrain != T_PATH
                    && path_map[new_dest].cost == path_map[dest].cost - path_map[dest].inc_cost
                {
                    path_map[new_dest].terrain = T_PATH;
                    pending.push(new_dest);
                }
            }
        }
    }

    /// Create a marked path map.  We mark those squares adjacent to the
    /// starting location which are on the board.  `vmap_find_dir` must be
    /// invoked to decide which squares are actually valid.
    pub fn vmap_mark_adjacent(&self, path_map: &mut Grid<PathCell>, loc: Loc) {
        for i in 0..8 {
            let new_loc = self.wrap_map_loc(loc + self.dir_offset[i]);
            if self.real_map[new_loc].on_board {
                path_map[new_loc].terrain = T_PATH;
            }
        }
    }

    /// Modify a marked path map.  We mark those squares adjacent to the
    /// starting location which are on the board and which are adjacent to a
    /// location on the existing shortest path.
    pub fn vmap_mark_near_path(&self, path_map: &mut Grid<PathCell>, loc: Loc) {
        let mut hit_loc = [false; 8];
        let mut adjacent: [Loc; 8] = [0; 8];

        for i in 0..8 {
            let new_loc = self.wrap_map_loc(loc + self.dir_offset[i]);
            if !self.real_map[new_loc].on_board {
                continue;
            }

            adjacent[i] = new_loc;
            for j in 0..8 {
                let xloc = self.wrap_map_loc(new_loc + self.dir_offset[j]);
                if !self.real_map[xloc].on_board {
                    continue;
                }
                if xloc != loc && path_map[xloc].terrain == T_PATH {
                    hit_loc[i] = true;
                    break;
                }
            }
        }
        for i in 0..8 {
            if hit_loc[i] {
                path_map[adjacent[i]].terrain = T_PATH;
            }
        }
    }

    /// Look at each neighbor of `loc`.  Select the first marked cell which is
    /// on a short path to the desired destination, and which holds a valid
    /// terrain.  Note that while this terrain is matched against a `vmap`, it
    /// differs slightly from terrains used above.  This terrain is the
    /// terrain to which we can move immediately, and does not include terrain
    /// for which we would have to wait for another piece to move off of.
    ///
    /// We prefer diagonal moves, and we try to have as many squares as
    /// possible containing something in `adj_char`.
    ///
    /// For tie-breaking, we prefer moving to cells that are adjacent to as
    /// many other squares on the path.  This should have a few benefits:
    ///
    /// 1. Fighters are less likely to be blocked from reaching a city because
    ///    they stay in the center of the path and increase the number of
    ///    options for subsequent moves.
    /// 2. Transports will approach a city so that as many armies as possible
    ///    can hop off the tt on one turn to take a valid path toward the
    ///    city.
    /// 3. User pieces will move more intuitively by staying in the center of
    ///    the best path.
    pub fn vmap_find_dir(
        &self,
        ui: &mut Ui,
        path_map: &Grid<PathCell>,
        vmap: &Grid<ViewCell>,
        loc: Loc,
        terrain: &str,
        adj_char: &str,
    ) -> Loc {
        const ORDER: [usize; 8] = [
            NORTHWEST, NORTHEAST, SOUTHWEST, SOUTHEAST, WEST, EAST, NORTH, SOUTH,
        ];

        if self.trace_pmap {
            ui.print_pzoom(self, "Before vmap_find_dir:", path_map, vmap);
        }

        let mut bestcount: i32 = -INFINITY; // no best yet
        let mut bestpath: i32 = -1;
        let mut bestloc = loc;

        for &dir in &ORDER {
            // for each adjacent square
            let new_loc = self.wrap_map_loc(loc + self.dir_offset[dir]);
            if path_map[new_loc].terrain == T_PATH {
                // which is on path
                if chr_index(terrain.as_bytes(), vmap[new_loc].contents).is_some() {
                    // desirable square?
                    let count = self.vmap_count_adjacent(vmap, new_loc, adj_char);
                    let path_count = self.vmap_count_path(path_map, new_loc);

                    // remember best location
                    if count > bestcount || (count == bestcount && path_count > bestpath) {
                        bestcount = count;
                        bestpath = path_count;
                        bestloc = new_loc;
                    }
                }
            }
        }
        bestloc
    }

    /// Count the number of adjacent squares of interest.  Squares are
    /// weighted so that the first in the list is the most interesting.
    fn vmap_count_adjacent(&self, vmap: &Grid<ViewCell>, loc: Loc, adj_char: &str) -> i32 {
        let adj = adj_char.as_bytes();
        let len = adj.len() as i32;
        let mut count = 0;

        for i in 0..8 {
            let new_loc = self.wrap_map_loc(loc + self.dir_offset[i]);
            if !self.real_map[new_loc].on_board {
                continue;
            }

            if let Some(p) = chr_index(adj, vmap[new_loc].contents) {
                count += 8 * (len - p as i32);
            }
        }
        count
    }

    /// Count the number of adjacent cells that are on the path.
    fn vmap_count_path(&self, pmap: &Grid<PathCell>, loc: Loc) -> i32 {
        let mut count = 0;

        for i in 0..8 {
            let new_loc = self.wrap_map_loc(loc + self.dir_offset[i]);
            if self.real_map[new_loc].on_board && pmap[new_loc].terrain == T_PATH {
                count += 1;
            }
        }

        count
    }

    /// See if a location is on the shore.  We return true if a surrounding
    /// cell contains water and is on the board.
    pub fn rmap_shore(&self, loc: Loc) -> bool {
        for i in 0..8 {
            let j = self.wrap_map_loc(loc + self.dir_offset[i]);
            if self.real_map[j].on_board && self.real_map[j].contents == MAP_SEA {
                return true;
            }
        }

        false
    }

    pub fn vmap_shore(&self, vmap: &Grid<ViewCell>, loc: Loc) -> bool {
        for i in 0..8 {
            let j = self.wrap_map_loc(loc + self.dir_offset[i]);
            if self.real_map[j].on_board
                && vmap[j].contents != b' '
                && vmap[j].contents != MAP_LAND
                && self.real_map[j].contents == MAP_SEA
            {
                return true;
            }
        }

        false
    }

    /// Return true if a location is surrounded by ocean.  Off board
    /// locations which cannot be moved to are treated as ocean.
    pub fn vmap_at_sea(&self, vmap: &Grid<ViewCell>, loc: Loc) -> bool {
        if self.real_map[loc].contents != MAP_SEA {
            return false;
        }
        for i in 0..8 {
            let j = self.wrap_map_loc(loc + self.dir_offset[i]);
            if self.real_map[j].on_board
                && (vmap[j].contents == b' '
                    || vmap[j].contents == MAP_LAND
                    || self.real_map[j].contents != MAP_SEA)
            {
                return false;
            }
        }

        true
    }

    pub fn rmap_at_sea(&self, loc: Loc) -> bool {
        if self.real_map[loc].contents != MAP_SEA {
            return false;
        }
        for i in 0..8 {
            let j = self.wrap_map_loc(loc + self.dir_offset[i]);
            if self.real_map[j].on_board && self.real_map[j].contents != MAP_SEA {
                return false;
            }
        }
        true
    }
}

// ---------------------------------------------------------------------------
// The path finder
//
// Find the nearest objective for a piece.  This routine actually does some
// real work.  This code represents my fourth rewrite of the algorithm.  This
// algorithm is central to the strategy used by the computer.
//
// Given a view_map, we create a path_map.  On the path_map, we record the
// distance from a location to the nearest objective.  We are given
// information about what the interesting objectives are, and how interesting
// each objective is.
//
// We use a breadth first search to find the nearest objective.  We maintain
// something called a "perimeter list".  This list initially contains a list
// of squares that we can reach in 'n' moves.  On each pass through our loop,
// we add all squares that are adjacent to the perimeter list and which lie
// outside the perimeter to our list.  (The loop is only slightly more
// complicated for armies and transports.)
//
// When our perimeter list becomes empty, or when the distance to the current
// perimeter is at least as large as the weighted distance to the best
// objective, we return the location of the best objective found.
//
// The 'cost' field in a path_map must be INFINITY if the cell lies outside of
// the current perimeter.  The cost for cells that lie on or within the
// current perimeter doesn't matter, except that the information must be
// consistent with the needs of `vmap_mark_path`.

/// Scratch memory for the search: the four perimeter lists (`p1`..`p4` in the
/// C code), the best objective found so far, and the pre-initialised path map
/// that is copied into the caller's path map at the start of every search.
pub struct PathFinder {
    lists: [Vec<Loc>; 4],
    best_cost: i32,
    best_loc: Loc,
    /// `vmap_find_dest` marks its destination by temporarily putting a `'%'`
    /// into the view map.  We cannot modify the (shared) view map, so the
    /// marked location is remembered here and substituted on reads.
    magic: Option<Loc>,
    init: Vec<PathCell>,
}

/// Which perimeter lists `expand_perimeter` reads and writes (indices into
/// [`PathFinder::lists`]) and with which costs.
struct Expand {
    /// Perimeter to expand.
    cur: usize,
    /// Type of terrain to expand.
    ty: i32,
    /// Cost to reach cells on perimeter.
    cur_cost: i32,
    /// Cost to enter new water cells.
    inc_wcost: i32,
    /// Cost to enter new land cells.
    inc_lcost: i32,
    /// New water perimeter.
    waterp: Option<usize>,
    /// New land perimeter.
    landp: Option<usize>,
}

impl PathFinder {
    pub fn new(map_size: usize) -> PathFinder {
        PathFinder {
            lists: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            best_cost: INFINITY,
            best_loc: 0,
            magic: None,
            // everything lies outside perim
            init: vec![
                PathCell {
                    cost: INFINITY,
                    inc_cost: 0,
                    terrain: T_UNKNOWN
                };
                map_size
            ],
        }
    }

    /// Contents of a view map location, with the `'%'` objective overlaid.
    #[inline]
    fn vc(&self, vmap: &Grid<ViewCell>, loc: Loc) -> u8 {
        if self.magic == Some(loc) {
            b'%'
        } else {
            vmap[loc].contents
        }
    }

    /// Initialize the perimeter searching.
    fn start_perimeter(&mut self, pmap: &mut Grid<PathCell>, perim: usize, loc: Loc, terrain: i32) {
        // zap the path map
        pmap.copy_from_slice(&self.init);

        // put first location in perimeter
        pmap[loc].cost = 0;
        pmap[loc].inc_cost = 0;
        pmap[loc].terrain = terrain;

        self.lists[perim].clear();
        self.lists[perim].push(loc);

        self.best_cost = INFINITY; // no best yet
        self.best_loc = loc; // if nothing found, result is current loc
    }

    /// Find an objective over a single type of terrain.
    #[allow(clippy::too_many_arguments)]
    fn find_xobj(
        &mut self,
        w: &World,
        ui: &mut Ui,
        pmap: &mut Grid<PathCell>,
        vmap: &Grid<ViewCell>,
        loc: Loc,
        mi: &MoveInfo,
        start: i32,
        expand: i32,
    ) -> Loc {
        let mut from = 0;
        let mut to = 1;

        self.start_perimeter(pmap, from, loc, start);
        let mut cur_cost = 0; // cost to reach current perimeter

        loop {
            self.lists[to].clear(); // nothing in perim yet
            self.expand_perimeter(
                w,
                pmap,
                vmap,
                mi,
                &Expand {
                    cur: from,
                    ty: expand,
                    cur_cost,
                    inc_wcost: 1,
                    inc_lcost: 1,
                    waterp: Some(to),
                    landp: Some(to),
                },
            );

            if w.trace_pmap {
                ui.print_pzoom(w, "After xobj loop:", pmap, vmap);
            }

            cur_cost += 1;
            if self.lists[to].is_empty() || self.best_cost <= cur_cost {
                return self.best_loc;
            }

            std::mem::swap(&mut from, &mut to);
        }
    }

    /// Find an objective for a piece that crosses land and water.
    pub fn vmap_find_aobj(
        &mut self,
        w: &World,
        ui: &mut Ui,
        pmap: &mut Grid<PathCell>,
        vmap: &Grid<ViewCell>,
        loc: Loc,
        mi: &MoveInfo,
    ) -> Loc {
        self.find_xobj(w, ui, pmap, vmap, loc, mi, T_LAND, T_AIR)
    }

    /// Find an objective for a piece that crosses only water.
    pub fn vmap_find_wobj(
        &mut self,
        w: &World,
        ui: &mut Ui,
        pmap: &mut Grid<PathCell>,
        vmap: &Grid<ViewCell>,
        loc: Loc,
        mi: &MoveInfo,
    ) -> Loc {
        self.find_xobj(w, ui, pmap, vmap, loc, mi, T_WATER, T_WATER)
    }

    /// Find an objective for a piece that crosses only land.
    pub fn vmap_find_lobj(
        &mut self,
        w: &World,
        ui: &mut Ui,
        pmap: &mut Grid<PathCell>,
        vmap: &Grid<ViewCell>,
        loc: Loc,
        mi: &MoveInfo,
    ) -> Loc {
        self.find_xobj(w, ui, pmap, vmap, loc, mi, T_LAND, T_LAND)
    }

    /// Find an objective moving from land to water.  This is mildly
    /// complicated.  It costs 2 to move on land and one to move on water.  To
    /// handle this, we expand our current perimeter by one cell, where land
    /// can be expanded to either land or water, and water is only expanded to
    /// water.  Then we expand any water one more cell.
    ///
    /// We have different objectives depending on whether the objective is
    /// being approached from the land or the water.
    #[allow(clippy::too_many_arguments)]
    pub fn vmap_find_lwobj(
        &mut self,
        w: &World,
        ui: &mut Ui,
        pmap: &mut Grid<PathCell>,
        vmap: &Grid<ViewCell>,
        loc: Loc,
        mi: &MoveInfo,
        beat_cost: i32,
    ) -> Loc {
        let mut cur_land = 0;
        let cur_water = 1;
        let new_water = 2;
        let mut new_land = 3;

        self.start_perimeter(pmap, cur_land, loc, T_LAND);
        self.lists[cur_water].clear();
        self.best_cost = beat_cost; // we can do this well
        let mut cur_cost = 0; // cost to reach current perimeter

        loop {
            // expand current perimeter one cell
            self.lists[new_water].clear();
            self.lists[new_land].clear();
            self.expand_perimeter(
                w,
                pmap,
                vmap,
                mi,
                &Expand {
                    cur: cur_water,
                    ty: T_WATER,
                    cur_cost,
                    inc_wcost: 1,
                    inc_lcost: 1,
                    waterp: Some(new_water),
                    landp: None,
                },
            );

            self.expand_perimeter(
                w,
                pmap,
                vmap,
                mi,
                &Expand {
                    cur: cur_land,
                    ty: T_AIR,
                    cur_cost,
                    inc_wcost: 1,
                    inc_lcost: 2,
                    waterp: Some(new_water),
                    landp: Some(new_land),
                },
            );

            // expand new water one cell
            self.lists[cur_water].clear();
            self.expand_perimeter(
                w,
                pmap,
                vmap,
                mi,
                &Expand {
                    cur: new_water,
                    ty: T_WATER,
                    cur_cost: cur_cost + 1,
                    inc_wcost: 1,
                    inc_lcost: 1,
                    waterp: Some(cur_water),
                    landp: None,
                },
            );

            if w.trace_pmap {
                ui.print_pzoom(w, "After lwobj loop:", pmap, vmap);
            }

            cur_cost += 2;
            if (self.lists[cur_water].is_empty() && self.lists[new_land].is_empty())
                || self.best_cost <= cur_cost
            {
                return self.best_loc;
            }

            std::mem::swap(&mut cur_land, &mut new_land);
        }
    }

    /// Find an objective moving from water to land.  Here, we expand water to
    /// either land or water.  We expand land only to land.
    ///
    /// We cheat ever so slightly, but this cheating accurately reflects the
    /// mechanics of moving.  The first time we expand water we can expand to
    /// land or water (army moving off tt or tt moving on water), but the
    /// second time, we only expand water (tt taking its second move).
    pub fn vmap_find_wlobj(
        &mut self,
        w: &World,
        ui: &mut Ui,
        pmap: &mut Grid<PathCell>,
        vmap: &Grid<ViewCell>,
        loc: Loc,
        mi: &MoveInfo,
    ) -> Loc {
        let mut cur_land = 0;
        let cur_water = 1;
        let new_water = 2;
        let mut new_land = 3;

        self.start_perimeter(pmap, cur_water, loc, T_WATER);
        self.lists[cur_land].clear();
        let mut cur_cost = 0; // cost to reach current perimeter

        loop {
            // expand current perimeter one cell
            self.lists[new_water].clear();
            self.lists[new_land].clear();
            self.expand_perimeter(
                w,
                pmap,
                vmap,
                mi,
                &Expand {
                    cur: cur_water,
                    ty: T_AIR,
                    cur_cost,
                    inc_wcost: 1,
                    inc_lcost: 2,
                    waterp: Some(new_water),
                    landp: Some(new_land),
                },
            );

            self.expand_perimeter(
                w,
                pmap,
                vmap,
                mi,
                &Expand {
                    cur: cur_land,
                    ty: T_LAND,
                    cur_cost,
                    inc_wcost: 1,
                    inc_lcost: 2,
                    waterp: None,
                    landp: Some(new_land),
                },
            );

            // expand new water one cell to water
            self.lists[cur_water].clear();
            self.expand_perimeter(
                w,
                pmap,
                vmap,
                mi,
                &Expand {
                    cur: new_water,
                    ty: T_WATER,
                    cur_cost: cur_cost + 1,
                    inc_wcost: 1,
                    inc_lcost: 1,
                    waterp: Some(cur_water),
                    landp: None,
                },
            );

            if w.trace_pmap {
                ui.print_pzoom(w, "After wlobj loop:", pmap, vmap);
            }

            cur_cost += 2;
            if (self.lists[cur_water].is_empty() && self.lists[new_land].is_empty())
                || self.best_cost <= cur_cost
            {
                return self.best_loc;
            }
            std::mem::swap(&mut cur_land, &mut new_land);
        }
    }

    /// Expand the perimeter.
    ///
    /// Note that `waterp` and `landp` may be the same.
    ///
    /// For each cell of the current perimeter, we examine each cell adjacent
    /// to that cell which lies outside of the current perimeter.  If the
    /// adjacent cell is an objective, we update `best_cost` and `best_loc`.
    /// If the adjacent cell is of the correct type, we place the adjacent
    /// cell in either the new water perimeter or the new land perimeter.
    ///
    /// We set the cost to reach the current perimeter.
    fn expand_perimeter(
        &mut self,
        w: &World,
        pmap: &mut Grid<PathCell>,
        vmap: &Grid<ViewCell>,
        mi: &MoveInfo,
        e: &Expand,
    ) {
        let n = self.lists[e.cur].len();
        for i in 0..n {
            // for each perimeter cell...
            let cur_loc = self.lists[e.cur][i];
            for j in 0..8 {
                // for each adjacent cell...
                let new_loc = w.wrap_map_loc(cur_loc + w.dir_offset[j]);
                if !w.real_map[new_loc].on_board {
                    continue;
                }

                if pmap[new_loc].cost == INFINITY {
                    let new_type = self.terrain_type(w, pmap, vmap, mi, cur_loc, new_loc);

                    if new_type == T_LAND && (e.ty & T_LAND) != 0 {
                        let l = e.landp.expect("land perimeter required");
                        self.add_cell(pmap, new_loc, l, new_type, e.cur_cost, e.inc_lcost);
                    } else if new_type == T_WATER && (e.ty & T_WATER) != 0 {
                        let l = e.waterp.expect("water perimeter required");
                        self.add_cell(pmap, new_loc, l, new_type, e.cur_cost, e.inc_wcost);
                    } else if new_type == T_UNKNOWN {
                        // unreachable cell?
                        let pm = &mut pmap[new_loc];
                        pm.terrain = new_type;
                        pm.cost = e.cur_cost + INFINITY / 2;
                        pm.inc_cost = INFINITY / 2;
                    }
                    if pmap[new_loc].cost != INFINITY {
                        // did we expand?
                        let obj_cost = self.objective_cost(w, vmap, mi, new_loc, e.cur_cost);
                        if obj_cost < self.best_cost {
                            self.best_cost = obj_cost;
                            self.best_loc = new_loc;
                            if new_type == T_UNKNOWN {
                                let pm = &mut pmap[new_loc];
                                pm.cost = e.cur_cost + 2;
                                pm.inc_cost = 2;
                            }
                        }
                    }
                }
            }
        }
    }

    /// Add a cell to a perimeter list.
    fn add_cell(
        &mut self,
        pmap: &mut Grid<PathCell>,
        new_loc: Loc,
        perim: usize,
        terrain: i32,
        cur_cost: i32,
        inc_cost: i32,
    ) {
        let pm = &mut pmap[new_loc];

        pm.terrain = terrain;
        pm.inc_cost = inc_cost;
        pm.cost = cur_cost + inc_cost;

        self.lists[perim].push(new_loc);
    }

    /// Compute the cost to move to an objective.
    fn objective_cost(
        &self,
        w: &World,
        vmap: &Grid<ViewCell>,
        mi: &MoveInfo,
        loc: Loc,
        base_cost: i32,
    ) -> i32 {
        let p = match chr_index(mi.objectives.as_bytes(), self.vc(vmap, loc)) {
            None => return INFINITY,
            Some(p) => p,
        };

        let wt = mi.weights[p];
        if wt >= 0 {
            return wt + base_cost;
        }

        match wt {
            W_TT_BUILD => {
                // handle special case of moving to tt building city
                let cityp = match w.find_city(loc) {
                    None => return base_cost + 2, // tt is already here
                    Some(c) => &w.city[c],
                };
                if cityp.prod != Some(PieceType::Transport) {
                    return base_cost + 2; // just finished a tt
                }
                // compute time to wait for tt to be built
                let mut wt = (PIECE_ATTR[TRANSPORT].build_time as i64 - cityp.work) as i32;
                wt *= 2; // had to cross land to get here
                if wt < base_cost + 2 {
                    wt = base_cost + 2;
                }
                wt
            }
            _ => panic!("aborting: bad objective weight"),
        }
    }

    /// Return the type of terrain at a vmap location.
    fn terrain_type(
        &self,
        w: &World,
        pmap: &Grid<PathCell>,
        vmap: &Grid<ViewCell>,
        mi: &MoveInfo,
        from_loc: Loc,
        to_loc: Loc,
    ) -> i32 {
        match self.vc(vmap, to_loc) {
            MAP_LAND => return T_LAND,
            MAP_SEA => return T_WATER,
            b'%' => return T_UNKNOWN, // magic objective
            b' ' => return pmap[from_loc].terrain,
            _ => {}
        }

        match w.real_map[to_loc].contents {
            MAP_SEA => T_WATER,
            MAP_LAND => T_LAND,
            MAP_CITY => {
                let c = w.real_map[to_loc].city.expect("city cell without city");
                if w.city[c].owner == mi.city_owner {
                    T_WATER
                } else {
                    T_UNKNOWN // cannot cross
                }
            }
            _ => panic!("aborting: bad real map contents"),
        }
    }

    /// Find the shortest path from the current location to the destination
    /// which passes over valid terrain.  We return the destination if a path
    /// exists.  Otherwise we return the origin.
    ///
    /// This is similar to `vmap_find_*obj` except that we know our
    /// destination.
    #[allow(clippy::too_many_arguments)]
    pub fn vmap_find_dest(
        &mut self,
        w: &World,
        ui: &mut Ui,
        pmap: &mut Grid<PathCell>,
        vmap: &Grid<ViewCell>,
        cur_loc: Loc,
        dest_loc: Loc,
        owner: Owner,
        terrain: i32,
    ) -> Loc {
        self.magic = Some(dest_loc); // mark objective
        let mi = MoveInfo {
            city_owner: owner,
            objectives: "%",
            weights: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        };

        let mut from = 0;
        let mut to = 1;

        let start_terrain = if terrain == T_AIR { T_LAND } else { terrain };

        self.start_perimeter(pmap, from, cur_loc, start_terrain);
        let mut cur_cost = 0; // cost to reach current perimeter

        loop {
            self.lists[to].clear(); // nothing in perim yet
            self.expand_perimeter(
                w,
                pmap,
                vmap,
                &mi,
                &Expand {
                    cur: from,
                    ty: terrain,
                    cur_cost,
                    inc_wcost: 1,
                    inc_lcost: 1,
                    waterp: Some(to),
                    landp: Some(to),
                },
            );
            let _ = &ui;
            cur_cost += 1;
            if self.lists[to].is_empty() || self.best_cost <= cur_cost {
                self.magic = None;
                return self.best_loc;
            }
            std::mem::swap(&mut from, &mut to);
        }
    }
}
