//! Miscellaneous routines (`util.c`): leaving the game and the database
//! consistency checker.

use crate::state::{Game, World};
use crate::types::*;

impl Game {
    /// End the game by cleaning up the display.
    pub fn empend(&mut self) -> ! {
        self.ui.close_disp();
        std::process::exit(0);
    }
}

impl World {
    /// Here is a little routine to perform consistency checking on the
    /// database.  The C original enabled it with `-DDEBUG`; here it is
    /// compiled in with the `debug-checks` feature.  Any violation panics.
    ///
    /// We perform the following functions:
    ///
    /// 1. Make sure no list contains loops.
    /// 2. Make sure every object is in either the free list with 0 hits, or
    ///    it is in the correct object list and a location list with non-zero
    ///    hits, and an appropriate owner.
    /// 3. Make sure every city is on the map.
    /// 4. Make sure every object is in the correct location and that objects
    ///    on the map have non-zero hits.
    /// 5. Make sure every object in a cargo list has a ship pointer.
    /// 6. Make sure every object with a ship pointer is in that ship's cargo
    ///    list.
    pub fn check(&self) {
        let mut in_free = vec![false; LIST_SIZE];
        let mut in_obj = vec![false; LIST_SIZE];
        let mut in_loc = vec![false; LIST_SIZE];
        let mut in_cargo = vec![false; LIST_SIZE];

        // Mark all objects in free list.  Make sure objects in free list have
        // zero hits.
        let mut steps = 0;
        let mut p = self.free_list;
        while let Some(i) = p {
            steps += 1;
            assert!(steps <= LIST_SIZE, "loop in free list");
            assert!(!in_free[i]);
            in_free[i] = true;
            assert!(self.object[i].hits == 0);
            if let Some(prev) = self.object[i].piece_link.prev {
                assert!(self.object[prev].piece_link.next == Some(i));
            }
            p = self.object[i].piece_link.next;
        }

        // Mark all objects in the map.  Check that cities are in correct
        // location.  Check that objects are in correct location, have a good
        // owner, and good hits.
        for i in 0..self.map_size {
            if let Some(c) = self.real_map[i].city {
                assert!(self.city[c].loc == i);
            }

            let mut p = self.real_map[i].obj;
            let mut steps = 0;
            while let Some(j) = p {
                steps += 1;
                assert!(steps <= LIST_SIZE, "loop in location list");
                let o = &self.object[j];
                assert!(o.loc == i);
                assert!(o.hits > 0);
                assert!(o.owner == Owner::User || o.owner == Owner::Comp);
                assert!(!in_loc[j]);
                in_loc[j] = true;
                if let Some(prev) = o.loc_link.prev {
                    assert!(self.object[prev].loc_link.next == Some(j));
                }
                p = o.loc_link.next;
            }
        }

        // make sure all cities are on map
        for (i, c) in self.city.iter().enumerate() {
            assert!(self.real_map[c.loc].city == Some(i));
        }

        // Scan object lists.
        self.check_obj(Owner::Comp, &mut in_obj);
        self.check_obj(Owner::User, &mut in_obj);

        // Scan cargo lists.
        for owner in [Owner::User, Owner::Comp] {
            self.check_cargo(owner, PieceType::Transport, PieceType::Army, &mut in_cargo);
            self.check_cargo(owner, PieceType::Carrier, PieceType::Fighter, &mut in_cargo);
        }

        // Make sure all objects with ship pointers are in cargo.
        for owner in [Owner::Comp, Owner::User] {
            for t in PieceType::ALL {
                for p in self.iter_list(self.list_head(owner, t), LinkKind::Piece) {
                    if self.object[p].ship.is_some() {
                        assert!(in_cargo[p]);
                    }
                }
            }
        }

        // Make sure every object is either free or in loc and obj list.
        for i in 0..LIST_SIZE {
            assert!(in_free[i] != (in_loc[i] && in_obj[i]));
        }
    }

    /// Check object lists.  We look for loops and bad prev pointers, dead
    /// objects, invalid types and invalid owners.
    fn check_obj(&self, owner: Owner, in_obj: &mut [bool]) {
        for t in PieceType::ALL {
            let mut steps = 0;
            let mut p = self.list_head(owner, t);
            while let Some(j) = p {
                steps += 1;
                assert!(steps <= LIST_SIZE, "loop in object list");
                let o = &self.object[j];
                assert!(o.owner == owner);
                assert!(o.ptype == t);
                assert!(o.hits > 0);
                assert!(!in_obj[j]);
                in_obj[j] = true;
                if let Some(prev) = o.piece_link.prev {
                    assert!(self.object[prev].piece_link.next == Some(j));
                }
                p = o.piece_link.next;
            }
        }
    }

    /// Check cargo lists.  We assume object lists are valid.  Check for:
    /// the number of items in the list being the cargo count, the type of
    /// cargo, the location of the cargo, the ship pointer of the cargo, loops
    /// and bad prev pointers, and that all cargo is alive.
    fn check_cargo(
        &self,
        owner: Owner,
        ship_type: PieceType,
        cargo_type: PieceType,
        in_cargo: &mut [bool],
    ) {
        for p in self.iter_list(self.list_head(owner, ship_type), LinkKind::Piece) {
            let ship = &self.object[p];
            let mut count = 0;
            let mut q = ship.cargo;
            while let Some(j) = q {
                let c = &self.object[j];
                count += 1; // count items in list
                assert!(count <= LIST_SIZE, "loop in cargo list");
                assert!(c.ptype == cargo_type);
                assert!(c.owner == ship.owner);
                assert!(c.hits > 0);
                assert!(c.ship == Some(p));
                assert!(c.loc == ship.loc);
                assert!(!in_cargo[j]);
                in_cargo[j] = true;
                if let Some(prev) = c.cargo_link.prev {
                    assert!(self.object[prev].cargo_link.next == Some(j));
                }
                q = c.cargo_link.next;
            }
            assert!(count == ship.count as usize);
        }
    }
}
