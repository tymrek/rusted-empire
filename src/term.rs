//! The user communications area of the terminal (`term.c`) and the `Ui`
//! object that owns the screen.
//!
//! The top 3 lines of the terminal display messages to the user and acquire
//! input.  There are two types of output in this area.  One type is
//! interactive output: a prompt line and an error message line.  The other
//! is informational output; the user must be given time to read it.
//!
//! Whenever input is received, the top three lines are cleared and the screen
//! refreshed as the user has had time to read these lines.  When information
//! is to be displayed, if the `need_delay` flag is set, we refresh the screen
//! and pause momentarily to give the user a chance to read the lines.  The
//! new information is then displayed, and the `need_delay` flag is set.

use std::fs::OpenOptions;
use std::io::Write;

use crate::backend::{Backend, Key, Screen};
use crate::data::*;
use crate::state::World;
use crate::types::*;

/// The terminal plus all the display bookkeeping that the C code keeps in
/// file-scope statics of `term.c` and `display.c`.
pub struct Ui {
    pub term: Box<dyn Backend>,
    pub scr: Screen,
    /// `game.lines` / `game.cols`: the part of the terminal we use.
    pub lines: i64,
    pub cols: i64,
    /// `game.delay_time` (ms).
    pub delay_time: i32,
    pub(crate) need_delay: bool,

    // display.c
    /// User's or computer's point of view (`UNOWNED` = nothing displayed).
    pub(crate) whose_map: Owner,
    /// Map loc displayed in upper-left corner.
    pub(crate) ref_row: i64,
    pub(crate) ref_col: i64,
    /// The currently displayed sector.
    pub(crate) save_sector: i64,
    /// Currently displayed cursor position.
    pub(crate) save_cursor: Loc,
    /// True if new sector may be displayed.
    pub(crate) change_ok: bool,
}

/// Truncate to what a `STRSIZE` C buffer would have kept.
fn clip(s: &str) -> &str {
    if s.len() < STRSIZE {
        return s;
    }
    let mut n = STRSIZE - 1;
    while !s.is_char_boundary(n) {
        n -= 1;
    }
    &s[..n]
}

/// The byte `getch()` would give after the game's `(unsigned char)` cast.
fn key_byte(k: Key) -> u8 {
    match k {
        Key::Char(b) => b,
        // Function keys are truncated to meaningless bytes in C; here they
        // become NUL, which no command uses.
        _ => 0,
    }
}

impl Ui {
    pub fn new(term: Box<dyn Backend>, delay_time: i32) -> Ui {
        let (rows, cols) = term.size();
        Ui {
            term,
            scr: Screen::new(rows, cols),
            lines: rows,
            cols,
            delay_time,
            need_delay: false,
            whose_map: Owner::Unowned,
            ref_row: 0,
            ref_col: 0,
            save_sector: 0,
            save_cursor: 0,
            change_ok: true,
        }
    }

    // --- screen basics -----------------------------------------------------

    /// `refresh()` / `redisplay()`
    pub fn refresh(&mut self) {
        self.term.flush(&mut self.scr);
    }

    pub fn redisplay(&mut self) {
        self.refresh();
    }

    /// `redraw()`: `clearok(curscr, TRUE); refresh();`
    pub fn redraw(&mut self) {
        self.scr.redraw();
        self.refresh();
    }

    /// Audible complaint.
    pub fn complain(&mut self) {
        self.term.beep();
    }

    /// Position the cursor and output a string.
    pub fn pos_str(&mut self, row: i64, col: i64, s: &str) {
        self.scr.mv(row, col);
        self.scr.addstr(clip(s));
    }

    /// Used for win announcements.
    pub fn announce(&mut self, msg: &str) {
        self.scr.addstr(msg);
    }

    /// Clear the end of a specified line starting at the specified column.
    pub fn clreol(&mut self, line: i64, col: i64) {
        self.scr.mv(line, col);
        self.scr.clrtoeol();
    }

    /// Clear the screen.  We must also kill information maintained about the
    /// display.
    pub fn clear_screen(&mut self) {
        self.scr.clear();
        self.refresh();
        self.kill_display();
    }

    /// Wait a little bit to give user a chance to see a message.  We refresh
    /// the screen and pause for a few milliseconds.
    pub fn delay(&mut self) {
        let mut t = self.delay_time;
        let i = 500;
        self.refresh();
        if t > i {
            self.scr.mv(self.scr.rows - 1, 0);
        }
        while t > 0 {
            self.term.sleep_ms(if t > i { i } else { t } as u64);
            if t > i {
                self.scr.addstr("*");
                self.refresh();
            }
            t -= i;
        }
    }

    /// Clean up the display.  This routine gets called as we leave the game.
    pub fn close_disp(&mut self) {
        self.scr.mv(self.scr.rows - 1, 0);
        self.scr.clrtoeol();
        self.refresh();
        self.term.shutdown();
    }

    /// Fetch a key, leaving the game cleanly if the terminal went away.
    fn read_key(&mut self) -> Key {
        let k = self.term.getch();
        if k == Key::Eof {
            self.close_disp();
            std::process::exit(1);
        }
        k
    }

    /// Raw `getch()` for the edit-mode cursor loop.
    pub fn getch(&mut self) -> Key {
        self.read_key()
    }

    pub fn beep(&mut self) {
        self.term.beep();
    }

    // --- message lines -----------------------------------------------------

    /// `topini`: called at initialization and whenever we finish printing
    /// information to the screen.
    pub fn topini(&mut self) {
        self.info("", "", "");
    }

    fn vtopmsg(&mut self, line: i64, msg: &str) {
        let line = if !(1..=NUMTOPS).contains(&line) {
            1
        } else {
            line
        };
        self.scr.mv(line - 1, 0);
        self.scr.addstr(clip(msg));
        self.scr.clrtoeol();
    }

    /// Write a message to one of the top lines.
    pub fn topmsg(&mut self, line: i64, msg: &str) {
        self.vtopmsg(line, msg);
    }

    /// Print a prompt on the first message line.
    pub fn prompt(&mut self, msg: &str) {
        self.vtopmsg(1, msg);
    }

    /// Print an error message on the second message line.
    pub fn error(&mut self, msg: &str) {
        self.vtopmsg(2, msg);
    }

    /// Print out extra information.
    pub fn extra(&mut self, msg: &str) {
        self.vtopmsg(3, msg);
    }

    /// Print out a generic error message.
    pub fn huh(&mut self) {
        self.error("Type H for Help.");
    }

    /// Display information on the screen.  If the `need_delay` flag is set,
    /// we force a delay, then print the information.  After we print the
    /// information, we set the need_delay flag.
    pub fn info(&mut self, a: &str, b: &str, c: &str) {
        if self.need_delay {
            self.delay();
        }
        self.topmsg(1, a);
        self.topmsg(2, b);
        self.topmsg(3, c);
        self.need_delay = !a.is_empty() || !b.is_empty() || !c.is_empty();
    }

    pub fn set_need_delay(&mut self) {
        self.need_delay = true;
    }

    pub fn comment(&mut self, msg: &str) {
        if self.need_delay {
            self.delay();
        }
        self.topmsg(1, "");
        self.topmsg(2, "");
        self.vtopmsg(3, msg);
        self.need_delay = true;
    }

    /// `pdebug` after the `print_debug` test (done by the caller).
    pub fn pdebug(&mut self, msg: &str) {
        if self.need_delay {
            self.delay();
        }
        self.topmsg(1, "");
        self.topmsg(2, "");
        self.vtopmsg(3, msg);
        self.need_delay = true;
    }

    /// kermyt's addition: append a line of game news to `info_list.txt`.
    pub fn ksend(&mut self, msg: &str) {
        match OpenOptions::new()
            .create(true)
            .append(true)
            .open("info_list.txt")
        {
            Ok(mut f) => {
                let _ = f.write_all(msg.as_bytes());
            }
            Err(_) => self.error("Cannot open info_list.txt"),
        }
    }

    // --- input ---------------------------------------------------------------

    /// Get a string from the user, echoing characters all the while.  Like
    /// the cooked-mode `getnstr` of the original, Backspace and Ctrl-U edit
    /// the line and Enter ends it.  At most `sizep - 1` characters are taken.
    pub fn get_str(&mut self, sizep: usize) -> Option<String> {
        if sizep == 0 {
            return None;
        }
        let max = sizep - 1;
        let mut buf = String::new();
        self.refresh();
        let (sr, sc) = (self.scr.cur_r, self.scr.cur_c);
        loop {
            let k = self.read_key();
            match k {
                Key::Char(b'\n') | Key::Char(b'\r') => break,
                Key::Char(21) => buf.clear(),
                Key::Backspace | Key::Char(8) | Key::Char(127) => {
                    buf.pop();
                }
                Key::Char(b) if (32..127).contains(&b) => {
                    if buf.len() < max {
                        buf.push(b as char);
                    } else {
                        self.term.beep();
                    }
                }
                _ => continue,
            }
            // redraw the echo
            self.scr.mv(sr, sc);
            self.scr.addstr(&buf);
            let (r, c) = (self.scr.cur_r, self.scr.cur_c);
            self.scr.addch(' ');
            self.scr.mv(r.min(self.scr.rows - 1), c);
            self.refresh();
        }
        self.need_delay = false;
        self.info("", "", "");
        Some(buf)
    }

    /// Get a character from the user and convert it to uppercase.
    pub fn get_chx(&mut self) -> u8 {
        self.get_cq().to_ascii_uppercase()
    }

    /// Input a character quietly.
    fn get_cq(&mut self) -> u8 {
        self.refresh();
        let k = self.read_key();
        self.topini(); // clear information lines
        key_byte(k)
    }

    /// Input an integer from the user.
    pub fn getint(&mut self, message: &str) -> i32 {
        loop {
            // until we get a legal number
            self.prompt(message);
            let buf = match self.get_str(STRSIZE) {
                Some(b) => b,
                None => {
                    self.error("Unable to read input.");
                    continue;
                }
            };
            if buf.bytes().any(|b| !b.is_ascii_digit()) {
                self.error("Please enter an integer.");
                continue;
            }
            if buf.len() > 7 {
                self.error("Please enter a small integer.");
            } else {
                return buf.parse::<i32>().unwrap_or(0);
            }
        }
    }

    /// Input a yes or no response from the user.  We loop until we get a
    /// valid response.  We return true iff the user replies 'y'.
    pub fn getyn(&mut self, message: &str) -> bool {
        loop {
            self.prompt(message);
            let c = self.get_chx();
            if c == b'Y' {
                return true;
            }
            if c == b'N' {
                return false;
            }
            self.error("Please answer Y or N.");
        }
    }

    /// Input an integer in a range.
    pub fn get_range(&mut self, message: &str, low: i32, high: i32) -> i32 {
        loop {
            let result = self.getint(message);
            if result >= low && result <= high {
                return result;
            }
            self.error(&format!(
                "Please enter an integer in the range {}..{}.",
                low, high
            ));
        }
    }

    /// Print a screen of help information.
    pub fn help(&mut self, text: &[&str], nlines: usize) {
        let text_lines = ((nlines + 1) / 2) as i64;

        self.clear_screen();

        self.pos_str(NUMTOPS, 1, text[0]); // mode
        self.pos_str(NUMTOPS, 41, "See empire(6) for more information.");

        for i in 1..nlines as i64 {
            if i > text_lines {
                self.pos_str(i - text_lines + NUMTOPS + 1, 41, text[i as usize]);
            } else {
                self.pos_str(i + NUMTOPS + 1, 1, text[i as usize]);
            }
        }

        self.pos_str(
            text_lines + NUMTOPS + 2,
            1,
            "--Piece---Yours-Enemy-Moves-Hits-Cost",
        );
        self.pos_str(
            text_lines + NUMTOPS + 2,
            41,
            "--Piece---Yours-Enemy-Moves-Hits-Cost",
        );

        for (i, a) in PIECE_ATTR.iter().enumerate() {
            let i = i as i64;
            let (r, c) = if i >= (NUM_OBJECTS as i64 + 1) / 2 {
                (i - (NUM_OBJECTS as i64 + 1) / 2, 41)
            } else {
                (i, 1)
            };
            let line = format!(
                "{:<12}{}     {}{:>6}{:>5}{:>6}",
                a.nickname,
                a.sname as char,
                (a.sname as char).to_ascii_lowercase(),
                a.speed,
                a.max_hits,
                a.build_time
            );
            self.pos_str(r + text_lines + NUMTOPS + 3, c, &line);
        }
        self.refresh();
    }

    /// Convert a location to the 4-digit (or 5-digit) number the player
    /// sees: `row * 10^digits + col`.  As a side effect (inherited from the
    /// original) the cursor is moved to the bottom-left corner.
    pub fn loc_disp(&mut self, w: &World, loc: i64) -> i64 {
        let row = loc / w.map_width;
        let mut nrow = row;
        let col = loc % w.map_width;
        assert!(loc == (row * w.map_width) + col);
        let col_digits = if w.map_width <= 100 { 2 } else { 3 };
        for _ in 0..col_digits {
            nrow *= 10;
        }
        self.scr.mv(self.scr.rows - 1, 0);
        nrow + col
    }
}

/// Map an input key to a direction offset index, or -1.  Attempts to
/// enable arrow and keypad keys.
pub fn direction(k: Key) -> i32 {
    match k {
        Key::Char(b'w') | Key::Char(b'W') | Key::Up => 0,
        Key::Char(b'e') | Key::Char(b'E') | Key::PageUp => 1,
        Key::Char(b'd') | Key::Char(b'D') | Key::Right => 2,
        Key::Char(b'c') | Key::Char(b'C') | Key::PageDown => 3,
        Key::Char(b'x') | Key::Char(b'X') | Key::Down => 4,
        Key::Char(b'z') | Key::Char(b'Z') | Key::End => 5,
        Key::Char(b'a') | Key::Char(b'A') | Key::Left => 6,
        Key::Char(b'q') | Key::Char(b'Q') | Key::Home => 7,
        _ => -1,
    }
}
