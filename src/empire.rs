//! Initialization code, the main command parser, and the simple commands
//! (`empire.c`).

use std::fs::File;
use std::io::Write;

use crate::data::*;
use crate::state::Game;
use crate::types::*;

impl Game {
    /// The main routine: initialise the terminal, restore or start a game,
    /// and run the command loop until the user quits.
    ///
    /// * 03a 01Apr88 aml .Hacked movement algorithms for computer.
    /// * 02b 01Jun87 aml .First round of bug fixes.
    /// * 02a 01Jan87 aml .Translated to C.
    /// * 01b 27May85 cal .Fixed round number update bug. Made truename simple.
    /// * 01a 01Sep83 cal .Taken from a Decus tape
    pub fn empire(&mut self) -> ! {
        let mut turn = 0;

        self.ui.ttinit(&self.w); // init tty

        self.ui.clear_screen(); // nothing on screen
        self.ui
            .pos_str(7, 0, "EMPIRE, Version 5.00 site Amdahl 1-Apr-1988");
        self.ui
            .pos_str(8, 0, "Detailed directions are on the manual page\n");
        self.ui.redisplay();

        if !self.restore_game() {
            // try to restore previous game
            self.init_game(); // otherwise init a new game
        }

        // Command loop starts here.

        loop {
            // until user quits
            if self.w.automove {
                // don't ask for cmd in auto mode
                self.user_move();
                self.comp_move(1);
                if self.w.save_interval > 0 {
                    turn += 1;
                    if turn >= self.w.save_interval {
                        self.save_game();
                        turn = 0;
                    }
                }
            } else {
                self.ui.prompt(""); // blank top line
                self.ui.redisplay();
                self.ui.prompt("Your orders? ");
                let order = self.ui.get_chx(); // get a command
                self.do_command(order);
            }
        }
    }

    /// Execute a command.
    pub fn do_command(&mut self, orders: u8) {
        match orders {
            b'A' => {
                // turn on auto move mode
                self.w.automove = true;
                self.ui.error("Now in Auto-Mode");
                self.user_move();
                self.comp_move(1);
                self.save_game();
            }
            b'C' => self.c_give(), // give a city to the computer
            b'D' => {
                // display round number
                let d = self.w.date;
                self.ui.error(&format!("Round #{}", d));
            }
            b'E' => {
                // examine enemy map
                if self.w.resigned {
                    self.c_examine();
                } else {
                    self.ui.huh(); // illegal command
                }
            }
            b'F' => self.c_map(),                       // print map to file
            b'G' => self.comp_move(1),                  // give one free enemy move
            b'H' => self.ui.help(&HELP_CMD, CMD_LINES), // help
            b'J' => {
                // edit mode
                let mut ncycle = self.ui.cur_sector();
                if ncycle == -1 {
                    ncycle = 0;
                }
                let loc = self.w.sector_loc(ncycle);
                self.edit(loc);
            }
            b'M' => {
                // move
                self.user_move();
                self.comp_move(1);
                self.save_game();
            }
            b'N' => {
                // give enemy free moves
                let ncycle = self.ui.getint("Number of free enemy moves: ");
                self.comp_move(ncycle as i64);
                self.save_game();
            }
            b'P' => self.c_sector(),      // print a sector
            0x16 | b'Q' => self.c_quit(), // some interrupt / quit
            b'R' => {
                // restore game
                let mut ncycle = self.ui.cur_sector();
                if ncycle == -1 {
                    ncycle = 0;
                }
                self.ui.clear_screen();
                if !self.restore_game() {
                    self.ui.print_sector(&self.w, Owner::User, ncycle);
                    self.ui.error("Restore failed; current game unchanged.");
                }
            }
            b'S' => self.save_game(), // save game
            b'T' => {
                // trace: toggle save_movie flag
                self.w.save_movie = !self.w.save_movie;
                if self.w.save_movie {
                    self.ui.comment("Saving movie screens to 'empmovie.dat'.");
                } else {
                    self.ui.comment("No longer saving movie screens.");
                }
            }
            b'W' => {
                // watch movie
                if self.w.resigned || self.w.debug {
                    self.replay_movie();
                } else {
                    self.ui
                        .error("You cannot watch movie until computer resigns.");
                }
            }
            b'Z' => self.ui.print_zoom(&self.w, &self.w.user_map), // print compressed map
            0x0c => self.ui.redraw(),                              // redraw the screen
            b'+' => {
                // change debug state
                let e = self.ui.get_chx();
                if e == b'+' {
                    self.w.debug = true;
                } else if e == b'-' {
                    self.w.debug = false;
                } else {
                    self.ui.huh();
                }
            }
            _ => {
                if self.w.debug {
                    self.c_debug(orders); // debug
                } else {
                    self.ui.huh(); // illegal command
                }
            }
        }
    }

    /// Give an unowned city (if any) to the computer.  We make a list of
    /// unowned cities, choose one at random, and mark it as the computers.
    fn c_give(&mut self) {
        let unowned: Vec<usize> = (0..self.w.num_city)
            .filter(|&i| self.w.city[i].owner == Owner::Unowned)
            .collect();
        if unowned.is_empty() {
            self.ui.error("There are no unowned cities.");
            self.ui.ksend("There are no unowned cities.");
            return;
        }
        let i = self.irand(unowned.len() as i64);
        let i = unowned[i as usize]; // get city index
        let c = &mut self.w.city[i];
        c.owner = Owner::Comp;
        c.prod = None;
        c.work = 0;
        let loc = c.loc;
        self.scan(Owner::Comp, loc);
    }

    /// Debugging commands should be implemented here.  The order cannot be
    /// any legal command.
    fn c_debug(&mut self, order: u8) {
        match order {
            b'#' => self.c_examine(),
            b'%' => self.c_movie(),
            b'@' => {
                // change trace state
                let e = self.ui.get_chx();
                if e == b'+' {
                    self.w.trace_pmap = true;
                } else if e == b'-' {
                    self.w.trace_pmap = false;
                } else {
                    self.ui.huh();
                }
            }
            b'$' => {
                // change print_debug state
                let e = self.ui.get_chx();
                if e == b'+' {
                    self.w.print_debug = true;
                } else if e == b'-' {
                    self.w.print_debug = false;
                } else {
                    self.ui.huh();
                }
            }
            b'&' => {
                // change print_vmap state
                self.w.print_vmap = self.ui.get_chx();
            }
            b'!' => {
                // reveal the real map and computer knowledge to the user
                let w = &mut self.w;
                for i in 0..w.map_size {
                    if w.user_map[i].contents == b' ' || w.user_map[i].contents == MAP_CITY {
                        w.user_map[i].contents = if w.comp_map[i].contents == b' ' {
                            w.real_map[i].contents
                        } else {
                            w.comp_map[i].contents
                        };
                        w.user_map[i].seen = 1;
                    }
                }
            }
            b'^' => {
                // reveal the real map and user knowledge to the computer
                let w = &mut self.w;
                for i in 0..w.map_size {
                    if w.comp_map[i].contents == b' ' || w.comp_map[i].contents == MAP_CITY {
                        w.comp_map[i].contents = if w.user_map[i].contents == b' ' {
                            w.real_map[i].contents
                        } else {
                            w.user_map[i].contents
                        };
                        w.comp_map[i].seen = 1;
                    }
                }
            }
            _ => self.ui.huh(),
        }
    }

    /// The quit command.  Make sure the user really wants to quit.
    fn c_quit(&mut self) {
        if self.ui.getyn("QUIT - Are you sure? ") {
            self.empend();
        }
    }

    /// Print a sector.  Read the sector number from the user and print it.
    fn c_sector(&mut self) {
        let num = self
            .ui
            .get_range("Sector number? ", 0, NUM_SECTORS as i32 - 1);
        self.ui.print_sector(&self.w, Owner::User, num as i64);
    }

    /// Print the map to a file.  We ask for a filename, attempt to open the
    /// file, and if successful, print out the user's information to the file.
    /// We print the map sideways to make it easier for the user to print out
    /// the map.
    fn c_map(&mut self) {
        self.ui.prompt("Filename? ");
        let name = match self.ui.get_str(STRSIZE) {
            Some(n) => n,
            None => {
                self.ui.error("Unable to read filename.");
                return;
            }
        };

        let mut f = match File::create(&name) {
            Ok(f) => f,
            Err(_) => {
                self.ui.error("I can't open that file.");
                return;
            }
        };
        let w = &self.w;
        for i in 0..w.map_width {
            // for each column
            let mut line: Vec<u8> = (0..w.map_height)
                .rev() // for each row
                .map(|j| w.user_map[w.row_col_loc(j, i)].contents)
                .collect();
            while line.last() == Some(&b' ') {
                line.pop(); // scan off trailing blanks
            }
            line.push(b'\n');
            let _ = f.write_all(&line);
        }
    }

    /// Allow user to examine the computer's map.
    fn c_examine(&mut self) {
        let num = self
            .ui
            .get_range("Sector number? ", 0, NUM_SECTORS as i32 - 1);
        self.ui.print_sector(&self.w, Owner::Comp, num as i64);
    }

    /// We give the computer lots of free moves and print a "zoomed" version
    /// of the computer's map.
    fn c_movie(&mut self) -> ! {
        loop {
            self.comp_move(1);
            self.ui.print_zoom(&self.w, &self.w.comp_map);
            self.save_game();
        }
    }
}
