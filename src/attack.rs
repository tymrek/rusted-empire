//! Handle an attack between two pieces (`attack.c`).
//!
//! We do everything from fighting it out between the pieces to notifying the
//! user who won and killing off the losing object.  Somewhere far above, our
//! caller is responsible for actually removing the object from its list and
//! actually updating the player's view of the world.
//!
//! Find object being attacked.  If it is a city, attacker has 50% chance of
//! taking city.  If successful, give city to attacker.  Otherwise kill
//! attacking piece.  Tell user who won.
//!
//! If attacking object is not a city, loop.  On each iteration, select one
//! piece to throw a blow.  Damage the opponent by the strength of the blow
//! thrower.  Stop looping when one object has 0 or fewer hits.  Kill off the
//! dead object.  Tell user who won and how many hits her piece has left, if
//! any.

use crate::data::*;
use crate::state::Game;
use crate::types::*;

impl Game {
    pub fn attack(&mut self, att_obj: usize, loc: Loc) {
        if self.w.real_map[loc].contents == MAP_CITY {
            // attacking a city?
            self.attack_city(att_obj, loc);
        } else {
            self.attack_obj(att_obj, loc); // attacking a piece
        }
    }

    fn attack_city(&mut self, att_obj: usize, loc: Loc) {
        let city = self.w.find_city(loc).expect("attack_city: no city");

        let att_owner = self.w.object[att_obj].owner;
        let city_owner = self.w.city[city].owner;
        let cloc = self.w.city[city].loc;

        if self.irand(2) == 0 {
            // attack fails?
            if att_owner == Owner::User {
                self.ui
                    .comment("The scum defending the city crushed your attacking blitzkrieger.");
                self.ui
                    .ksend("The scum defending the city crushed your attacking blitzkrieger.\n");
            } else if city_owner == Owner::User {
                let d = self.ldisp(cloc);
                self.ui
                    .ksend(&format!("Your city at {} is under attack.\n", d));
                let d = self.ldisp(cloc);
                self.ui
                    .comment(&format!("Your city at {} is under attack.", d));
            }
            self.kill_obj(att_obj, loc);
        } else {
            // attack succeeded
            self.kill_city(city);
            self.w.city[city].owner = att_owner;
            self.kill_obj(att_obj, loc);

            if att_owner == Owner::User {
                let d = self.ldisp(cloc);
                self.ui
                    .ksend(&format!("City at {} has been subjugated!\n", d));
                let d = self.ldisp(cloc);
                self.ui
                    .error(&format!("City at {} has been subjugated!", d));

                self.ui
                    .extra("Your army has been dispersed to enforce control.");
                self.ui
                    .ksend("Your army has been dispersed to enforce control.\n");
                self.set_prod(city);
            } else if city_owner == Owner::User {
                let d = self.ldisp(cloc);
                self.ui
                    .ksend(&format!("City at {} has been lost to the enemy!\n", d));
                let d = self.ldisp(cloc);
                self.ui
                    .comment(&format!("City at {} has been lost to the enemy!", d));
            }
        }
        // let city owner see all results
        if city_owner != Owner::Unowned {
            self.scan(city_owner, loc);
        }
    }

    /// Attack a piece other than a city.  The piece could be anyone's.  First
    /// we have to figure out what is being attacked.
    fn attack_obj(&mut self, att_obj: usize, loc: Loc) {
        let def_obj = self
            .w
            .find_obj_at_loc(loc)
            .expect("attack_obj: nothing to attack");

        if self.w.object[def_obj].ptype == PieceType::Satellite {
            return; // can't attack a satellite
        }

        let att_strength = PIECE_ATTR[self.w.object[att_obj].ptype.idx()].strength;
        let def_strength = PIECE_ATTR[self.w.object[def_obj].ptype.idx()].strength;
        while self.w.object[att_obj].hits > 0 && self.w.object[def_obj].hits > 0 {
            if self.irand(2) == 0 {
                // defender hits?
                self.w.object[att_obj].hits -= def_strength;
            } else {
                self.w.object[def_obj].hits -= att_strength;
            }
        }

        let owner;
        if self.w.object[att_obj].hits > 0 {
            // attacker won?
            self.describe(att_obj, def_obj, loc);
            owner = self.w.object[def_obj].owner;
            self.kill_obj(def_obj, loc); // kill loser
            self.survive(att_obj, loc); // move attacker
        } else {
            // defender won
            self.describe(def_obj, att_obj, loc);
            owner = self.w.object[att_obj].owner;
            self.kill_obj(att_obj, loc);
            self.survive(def_obj, loc);
        }
        // show results to first killed
        self.scan(owner, loc);
    }

    /// Here we look to see if any cargo was killed in the attack.  If a
    /// ship's contents exceeds its capacity, some of the survivors fall
    /// overboard and drown.  We also move the survivor to the given location.
    fn survive(&mut self, obj: usize, loc: Loc) {
        while self.w.obj_capacity(obj) < self.w.object[obj].count {
            let cargo = self.w.object[obj]
                .cargo
                .expect("survive: count without cargo");
            self.kill_obj(cargo, loc);
        }

        self.move_obj(obj, loc);
    }

    fn describe(&mut self, win_obj: usize, lose_obj: usize, loc: Loc) {
        let win = &self.w.object[win_obj];
        let lose = &self.w.object[lose_obj];

        if win.owner != lose.owner {
            let lose_attr = &PIECE_ATTR[lose.ptype.idx()];
            let win_attr = &PIECE_ATTR[win.ptype.idx()];
            if win.owner == Owner::User {
                let (lose_name, lose_cost) = (lose_attr.name, lose_attr.build_time);
                let (win_name, win_hits) = (win_attr.name, win.hits);
                self.w.user_score += lose_cost;
                let d = self.ldisp(loc);
                self.ui
                    .ksend(&format!("Enemy {} at {} destroyed.\n", lose_name, d));
                let d = self.ldisp(loc);
                self.ui
                    .topmsg(1, &format!("Enemy {} at {} destroyed.", lose_name, d));
                self.ui
                    .ksend(&format!("Your {} has {} hits left\n", win_name, win_hits));
                self.ui
                    .topmsg(2, &format!("Your {} has {} hits left.", win_name, win_hits));

                let diff = self.w.object[win_obj].count - self.w.obj_capacity(win_obj);
                if diff > 0 {
                    let cargo = self.w.object[win_obj]
                        .cargo
                        .expect("describe: count without cargo");
                    match self.w.object[cargo].ptype {
                        PieceType::Army => {
                            self.ui.ksend(&format!(
                                "{} armies fell overboard and drowned in the assault.\n",
                                diff
                            ));
                            self.ui.topmsg(
                                3,
                                &format!(
                                    "{} armies fell overboard and drowned in the assault.",
                                    diff
                                ),
                            );
                        }
                        PieceType::Fighter => {
                            self.ui.ksend(&format!(
                                "{} fighters fell overboard and were lost in the assult.\n",
                                diff
                            ));
                            self.ui.topmsg(
                                3,
                                &format!(
                                    "{} fighters fell overboard and were lost in the assault.",
                                    diff
                                ),
                            );
                        }
                        _ => {}
                    }
                }
            } else {
                let (lose_name, lose_cost) = (lose_attr.name, lose_attr.build_time);
                self.w.comp_score += lose_cost;
                let d = self.ldisp(loc);
                self.ui
                    .ksend(&format!("Your {} at {} destroyed.\n", lose_name, d));
                let d = self.ldisp(loc);
                self.ui
                    .topmsg(3, &format!("Your {} at {} destroyed.", lose_name, d));
            }
            self.ui.set_need_delay();
        }
    }
}
