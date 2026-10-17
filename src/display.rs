//! Routines for displaying sectors and moving the cursor about in a sector
//! (`display.c`).
//!
//! We need to remember the current map portion displayed on the screen and
//! whether the displayed portion is from the user's or the computer's point
//! of view.  That bookkeeping lives in [`Ui`].

use crate::backend::{Color, Key};
use crate::data::*;
use crate::state::World;
use crate::term::Ui;
use crate::types::*;

// ---------------------------------------------------------------------------
// Sector arithmetic

#[inline]
pub fn sector_row(sector: i64) -> i64 {
    sector % SECTOR_ROWS
}
#[inline]
pub fn sector_col(sector: i64) -> i64 {
    sector / SECTOR_ROWS
}
#[inline]
pub fn row_col_sector(row: i64, col: i64) -> i64 {
    col * SECTOR_ROWS + row
}

/// Convert between playable map coordinates and wrapped screen offsets.
fn wrap_axis(mut coordinate: i64, dimension: i64) -> i64 {
    let span = dimension - 2;

    while coordinate < 1 {
        coordinate += span;
    }
    while coordinate > dimension - 2 {
        coordinate -= span;
    }
    coordinate
}

fn map_axis_at(tflag: bool, reference: i64, offset: i64, dimension: i64) -> i64 {
    let coordinate = reference + offset;
    if tflag {
        wrap_axis(coordinate, dimension)
    } else {
        coordinate
    }
}

fn screen_axis_offset(tflag: bool, coordinate: i64, reference: i64, dimension: i64) -> i64 {
    let mut offset = coordinate - reference;
    if tflag && offset < 0 {
        offset += dimension - 2;
    }
    offset
}

/// Split an axis proportionally so partial sectors remain addressable.
fn sector_axis_boundary(sector: i64, dimension: i64, count: i64) -> i64 {
    (sector * dimension + count - 1) / count
}

fn sector_axis_center(sector: i64, dimension: i64, count: i64) -> i64 {
    let first = sector_axis_boundary(sector, dimension, count);
    let last = sector_axis_boundary(sector + 1, dimension, count) - 1;
    let center = first + (last - first + 1) / 2;

    if center < 1 {
        return 1;
    }
    if center > dimension - 2 {
        return dimension - 2;
    }
    center
}

impl World {
    pub fn loc_sector(&self, loc: Loc) -> i64 {
        let row = self.loc_row(loc) * SECTOR_ROWS / self.map_height;
        let col = self.loc_col(loc) * SECTOR_COLS / self.map_width;

        row_col_sector(row, col)
    }

    pub fn sector_loc(&self, sector: i64) -> Loc {
        assert!((0..NUM_SECTORS).contains(&sector));
        self.row_col_loc(
            sector_axis_center(sector_row(sector), self.map_height, SECTOR_ROWS),
            sector_axis_center(sector_col(sector), self.map_width, SECTOR_COLS),
        )
    }
}

/// Colour of a map square (the colours are decoration only).
fn square_color(contents: u8) -> Color {
    match contents {
        MAP_LAND => Color::Green,
        MAP_SEA => Color::Cyan,
        b'a' | b'f' | b'p' | b'd' | b'b' | b't' | b'c' | b's' | b'z' | b'X' => Color::Red,
        _ => Color::White,
    }
}

impl Ui {
    /// This routine is called when the current display has been trashed and
    /// no sector is shown on the screen.
    pub fn kill_display(&mut self) {
        self.whose_map = Owner::Unowned;
    }

    /// This routine is called when a new sector may be displayed on the
    /// screen even if the location to be displayed is already on the screen.
    pub fn sector_change(&mut self) {
        self.change_ok = true;
    }

    /// Return the currently displayed user sector, if any.  If a user sector
    /// is not displayed, return -1.
    pub fn cur_sector(&self) -> i64 {
        if self.whose_map != Owner::User {
            return -1;
        }
        self.save_sector
    }

    /// Return the current position of the cursor.  If the user's map is not
    /// on the screen, we return -1.
    pub fn cur_cursor(&self) -> Loc {
        if self.whose_map != Owner::User {
            return -1;
        }
        self.save_cursor
    }

    /// Display a location on the screen.  We figure out the sector the
    /// location is in and display that sector.  The cursor is left at the
    /// requested location.
    ///
    /// We redisplay the sector only if we either have been requested to
    /// redisplay the sector, or if the location is not on the screen.
    pub fn display_loc(&mut self, w: &World, whose: Owner, loc: Loc) {
        if self.change_ok || whose != self.whose_map || !self.on_screen(w, loc) {
            self.print_sector(w, whose, w.loc_sector(loc));
        }

        self.show_loc(w, whose, loc);
    }

    /// Display a location iff the location is on the screen.
    pub fn display_locx(&mut self, w: &World, whose: Owner, loc: Loc) {
        if whose == self.whose_map && self.on_screen(w, loc) {
            self.show_loc(w, whose, loc);
        }
    }

    /// Display a location which exists on the screen.
    fn show_loc(&mut self, w: &World, whose: Owner, loc: Loc) {
        let vmap = w.view(whose);
        let display_row = screen_axis_offset(w.tflag, w.loc_row(loc), self.ref_row, w.map_height);
        let display_col = screen_axis_offset(w.tflag, w.loc_col(loc), self.ref_col, w.map_width);
        self.scr.mv(display_row + NUMTOPS, display_col);

        if w.showprod && vmap[loc].contents == b'O' {
            self.disp_city_prod(w, loc);
        } else {
            self.disp_square(vmap[loc].contents);
        }
        self.save_cursor = loc; // remember cursor location
        self.scr.mv(display_row + NUMTOPS, display_col);
    }

    /// Print a sector of the user's map on the screen.  If it is already
    /// displayed, we do nothing.  Otherwise we redraw the screen.
    ///
    /// When redrawing the screen, we figure out where the center of the
    /// sector is in relation to the map.  We then compute the screen
    /// coordinates where we want to display the center of the sector.  We
    /// will remember the sector displayed, the map displayed, and the map
    /// location that appears in the upper-left corner of the screen.
    pub fn print_sector(&mut self, w: &World, whose: Owner, sector: i64) {
        self.save_sector = sector; // remember last sector displayed
        self.change_ok = false; // we are displaying a new sector

        let display_rows = self.lines - NUMTOPS - 1; // num lines to display
        let display_cols = self.cols - NUMSIDES;

        // compute row and column edges of sector
        let first_row = sector_axis_boundary(sector_row(sector), w.map_height, SECTOR_ROWS);
        let first_col = sector_axis_boundary(sector_col(sector), w.map_width, SECTOR_COLS);
        let last_row = sector_axis_boundary(sector_row(sector) + 1, w.map_height, SECTOR_ROWS) - 1;
        let last_col = sector_axis_boundary(sector_col(sector) + 1, w.map_width, SECTOR_COLS) - 1;
        let sector_rows = last_row - first_row + 1;
        let sector_cols = last_col - first_col + 1;

        if w.tflag
            || !(whose == self.whose_map // correct map is on screen?
                && self.ref_row <= first_row // top row on screen?
                && self.ref_col <= first_col // first col on screen?
                && self.ref_row + display_rows - 1 >= last_row // bot row on screen?
                && self.ref_col + display_cols - 1 >= last_col)
        // last col on screen?
        {
            self.scr.clear(); // erase current screen
        }

        // figure out first row and col to print; subtract half the extra
        // lines from the first line
        self.ref_row = first_row - (display_rows - sector_rows) / 2;
        self.ref_col = first_col - (display_cols - sector_cols) / 2;

        if w.tflag {
            let center_row = sector_axis_center(sector_row(sector), w.map_height, SECTOR_ROWS);
            let center_col = sector_axis_center(sector_col(sector), w.map_width, SECTOR_COLS);

            self.ref_row = wrap_axis(center_row - display_rows / 2, w.map_height);
            self.ref_col = wrap_axis(center_col - display_cols / 2, w.map_width);
        } else {
            // keep the bounded view inside the map
            if self.ref_row + display_rows - 1 > w.map_height - 1 {
                self.ref_row = w.map_height - display_rows;
            }
            if self.ref_row < 0 {
                self.ref_row = 0;
            }
            if self.ref_col + display_cols - 1 > w.map_width - 1 {
                self.ref_col = w.map_width - display_cols;
            }
            if self.ref_col < 0 {
                self.ref_col = 0;
            }
        }

        self.whose_map = whose; // remember whose map is displayed
        self.display_screen(w, whose);

        // print x-coordinates along bottom of screen
        for display_col in 0..display_cols {
            let c = map_axis_at(w.tflag, self.ref_col, display_col, w.map_width);

            if !w.tflag && c >= w.map_width {
                break;
            }
            if c % 10 == 0 || (w.tflag && c == 1) {
                let lines = self.lines;
                self.pos_str(lines - 1, display_col, &format!("{}", c));
            }
        }
        // print y-coordinates along right of screen
        for display_row in 0..display_rows {
            let r = map_axis_at(w.tflag, self.ref_row, display_row, w.map_height);
            if !w.tflag && r >= w.map_height {
                break;
            }
            let col = self.cols - NUMSIDES + 1;
            if r % 2 == 0 {
                self.pos_str(display_row + NUMTOPS, col, &format!("{:2}", r));
            } else {
                self.pos_str(display_row + NUMTOPS, col, "  ");
            }
        }
        // print round number
        let text = format!("Sector {} Round {}", sector, w.date);
        for (r, ch) in text.bytes().enumerate() {
            let r = r as i64;
            if r + NUMTOPS >= w.map_height {
                break;
            }
            self.scr.mv(r + NUMTOPS, self.cols - NUMSIDES + 4);
            self.scr.addch(ch as char);
        }
    }

    /// Display the contents of a single map square.
    ///
    /// Fancy color hacks are done here.  At the moment this is kind of bogus,
    /// because the color doesn't convey any extra information, it just looks
    /// pretty.
    fn disp_square(&mut self, contents: u8) {
        self.scr.set_fg(square_color(contents));
        self.scr.addch(contents as char);
        self.scr.set_fg(Color::White);
    }

    /// Routine to show city production instead of boring O.
    fn disp_city_prod(&mut self, w: &World, loc: Loc) {
        let cityp = w.find_city(loc).expect("showprod: no city");

        self.scr.set_fg(Color::Cyan);
        let prod = w.city[cityp]
            .prod
            .expect("showprod: city without production");
        self.scr.addch(PIECE_ATTR[prod.idx()].sname as char);
        self.scr.set_fg(Color::White);
    }

    /// Display the portion of the map that appears on the screen.
    fn display_screen(&mut self, w: &World, whose: Owner) {
        let vmap = w.view(whose);
        let display_rows = self.lines - NUMTOPS - 1; // num lines to display
        let display_cols = self.cols - NUMSIDES;

        for display_row in 0..display_rows {
            let r = map_axis_at(w.tflag, self.ref_row, display_row, w.map_height);

            if !w.tflag && r >= w.map_height {
                break;
            }

            for display_col in 0..display_cols {
                let c = map_axis_at(w.tflag, self.ref_col, display_col, w.map_width);

                if !w.tflag && c >= w.map_width {
                    break;
                }

                let t = w.row_col_loc(r, c);
                self.scr.mv(display_row + NUMTOPS, display_col);
                if w.showprod && vmap[t].contents == b'O' {
                    self.disp_city_prod(w, t);
                } else {
                    self.disp_square(vmap[t].contents);
                }
            }
        }
    }

    /// Move the cursor in a specified direction.  We return true if the
    /// cursor remains in the currently displayed screen, otherwise false.
    /// We display the cursor on the screen, if possible.
    pub fn move_cursor(&mut self, w: &World, cursor: &mut Loc, offset: i64) -> bool {
        let t = w.wrap_map_loc(*cursor + offset); // proposed location
        if t < 0 || t >= w.map_size || !w.real_map[t].on_board {
            return false; // trying to move off map
        }
        if !self.on_screen(w, t) {
            return false; // loc is off screen
        }

        *cursor = t; // update cursor position
        self.save_cursor = *cursor;

        let display_row = screen_axis_offset(
            w.tflag,
            w.loc_row(self.save_cursor),
            self.ref_row,
            w.map_height,
        );
        let display_col = screen_axis_offset(
            w.tflag,
            w.loc_col(self.save_cursor),
            self.ref_col,
            w.map_width,
        );
        self.scr.mv(display_row + NUMTOPS, display_col);

        true
    }

    /// See if a location is displayed on the screen.
    fn on_screen(&self, w: &World, loc: Loc) -> bool {
        let new_r = w.loc_row(loc);
        let new_c = w.loc_col(loc);

        if !w.tflag
            && (new_r < self.ref_row // past top of screen
                || new_r - self.ref_row >= self.lines - NUMTOPS - 1 // past bot of screen?
                || new_c < self.ref_col // past left edge of screen?
                || new_c - self.ref_col >= self.cols - NUMSIDES)
        // past right edge of screen?
        {
            return false;
        }
        if !w.tflag {
            return true;
        }

        let display_row = screen_axis_offset(w.tflag, new_r, self.ref_row, w.map_height);
        let display_col = screen_axis_offset(w.tflag, new_c, self.ref_col, w.map_width);
        !(display_row < 0
            || display_row >= self.lines - NUMTOPS - 1
            || display_col < 0
            || display_col >= self.cols - NUMSIDES)
    }

    /// Print a view map for debugging.
    pub fn print_xzoom(&mut self, w: &World, vmap: &[ViewCell]) {
        self.print_zoom(w, vmap);
    }

    /// Rows and columns of the map folded into one screen cell.
    pub(crate) fn zoom_incs(&self, w: &World) -> (i64, i64) {
        let row_inc = (w.map_height + self.lines - NUMTOPS - 1) / (self.lines - NUMTOPS);
        let col_inc = (w.map_width + self.cols - 1) / (self.cols - 1);
        (row_inc, col_inc)
    }

    /// Print a condensed version of the map.
    pub fn print_zoom(&mut self, w: &World, vmap: &[ViewCell]) {
        self.kill_display();

        let (row_inc, col_inc) = self.zoom_incs(w);

        let mut r = 0;
        while r < w.map_height {
            let mut c = 0;
            while c < w.map_width {
                self.print_zoom_cell(w, vmap, r, c, row_inc, col_inc);
                c += col_inc;
            }
            r += row_inc;
        }

        let msg = format!("Round #{}", w.date);
        self.pos_str(0, 0, &msg);

        self.refresh();
    }

    /// Print a single cell in condensed format.
    fn print_zoom_cell(
        &mut self,
        w: &World,
        vmap: &[ViewCell],
        row: i64,
        col: i64,
        row_inc: i64,
        col_inc: i64,
    ) {
        let mut cell = b' ';
        let mut r = row;
        while r < row + row_inc && r < w.map_height {
            let mut c = col;
            while c < col + col_inc && c < w.map_width {
                let v = vmap[w.row_col_loc(r, c) as usize].contents;
                if chr_index(ZOOM_LIST, v) < chr_index(ZOOM_LIST, cell) {
                    cell = v;
                }
                c += 1;
            }
            r += 1;
        }

        self.scr.mv(row / row_inc + NUMTOPS, col / col_inc);
        self.scr.addch(cell as char);
    }

    /// Print a condensed version of a pathmap.
    pub fn print_pzoom(&mut self, w: &World, s: &str, pmap: &[PathCell], vmap: &[ViewCell]) {
        self.kill_display();

        let (row_inc, col_inc) = self.zoom_incs(w);

        let mut r = 0;
        while r < w.map_height {
            let mut c = 0;
            while c < w.map_width {
                self.print_pzoom_cell(w, pmap, vmap, r, c, row_inc, col_inc);
                c += col_inc;
            }
            r += row_inc;
        }

        self.prompt(s);
        let _ = self.get_chx(); // wait for user

        self.refresh();
    }

    /// Print a single cell of a pathmap in condensed format.  We average all
    /// squares in the cell and take the mod 36 value.  Squares with a value
    /// of -1 are printed with '-', squares with a value of INFINITY/2 are
    /// printed with 'P', and squares with a value of INFINITY are printed
    /// with ' '.  Squares with a value between P and INFINITY are printed as
    /// U.
    #[allow(clippy::too_many_arguments)]
    fn print_pzoom_cell(
        &mut self,
        w: &World,
        pmap: &[PathCell],
        vmap: &[ViewCell],
        row: i64,
        col: i64,
        row_inc: i64,
        col_inc: i64,
    ) {
        let mut sum: i64 = 0;
        let mut d: i64 = 0; // number of squares in cell

        let mut r = row;
        while r < row + row_inc && r < w.map_height {
            let mut c = col;
            while c < col + col_inc && c < w.map_width {
                sum += pmap[w.row_col_loc(r, c) as usize].cost as i64;
                d += 1;
                c += 1;
            }
            r += 1;
        }
        sum /= d;

        let inf = INFINITY as i64;
        let cell: u8 = if pmap[w.row_col_loc(row, col) as usize].terrain == T_PATH {
            b'-'
        } else if sum < 0 {
            b'!'
        } else if sum == inf / 2 {
            b'P'
        } else if sum == inf {
            b' '
        } else if sum > inf / 2 {
            b'U'
        } else {
            let s = sum % 36;
            if s < 10 {
                s as u8 + b'0'
            } else {
                (s - 10) as u8 + b'a'
            }
        };

        if cell == b' ' {
            self.print_zoom_cell(w, vmap, row, col, row_inc, col_inc);
        } else {
            self.scr.mv(row / row_inc + NUMTOPS, col / col_inc);
            self.scr.addch(cell as char);
        }
    }

    /// Print a single cell of a saved movie frame in condensed format.
    pub fn print_movie_cell(
        &mut self,
        w: &World,
        mbuf: &[u8],
        row: i64,
        col: i64,
        row_inc: i64,
        col_inc: i64,
    ) {
        let mut cell = b' ';
        let mut r = row;
        while r < row + row_inc && r < w.map_height {
            let mut c = col;
            while c < col + col_inc && c < w.map_width {
                let v = mbuf[w.row_col_loc(r, c) as usize];
                if chr_index(ZOOM_LIST, v) < chr_index(ZOOM_LIST, cell) {
                    cell = v;
                }
                c += 1;
            }
            r += 1;
        }

        self.scr.mv(row / row_inc + NUMTOPS, col / col_inc);
        self.scr.addch(cell as char);
    }

    /// Display the score off in the corner of the screen.
    pub fn display_score(&mut self, w: &World) {
        let col = self.cols - 12;
        self.pos_str(1, col, " User  Comp");
        self.pos_str(2, col, &format!("{:5} {:5}", w.user_score, w.comp_score));
    }

    /// Work out how much of the terminal we use (`update_display_size`).
    pub fn update_display_size(&mut self, w: &World) {
        let (lines, cols) = self.term.size();
        let trim = if w.tflag { 2 } else { 0 };
        self.lines = lines;
        self.cols = cols;
        if self.lines > w.map_height + NUMTOPS + 1 - trim {
            self.lines = w.map_height + NUMTOPS + 1 - trim;
        }
        if self.cols > w.map_width + NUMSIDES - trim {
            self.cols = w.map_width + NUMSIDES - trim;
        }
    }

    /// Initialize the terminal (`ttinit`).
    pub fn ttinit(&mut self, w: &World) {
        self.update_display_size(w);
    }

    /// Has the key a direction meaning?  (`direction()` wrapper.)
    pub fn key_direction(k: Key) -> i32 {
        crate::term::direction(k)
    }
}
