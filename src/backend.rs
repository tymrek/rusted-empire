//! A tiny curses-like virtual screen plus the terminal back ends that put it
//! on a real terminal (crossterm) or keep it in memory (tests).
//!
//! The C game talks to ncurses (`move`, `addch`, `addstr`, `clrtoeol`,
//! `clear`, `refresh`, `getch`, `napms`, `beep`).  [`Screen`] reproduces the
//! parts of ncurses' window semantics the game relies on (cursor movement,
//! line wrapping, `'\n'` handling, "clear forces a full repaint"), and a
//! [`Backend`] draws it and reads keys.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::{self, BufWriter, Write};
use std::rc::Rc;

use crossterm::cursor::{MoveTo, Show};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::style::{
    Attribute, Color as CtColor, Print, ResetColor, SetAttribute, SetForegroundColor,
};
use crossterm::terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{execute, queue};

/// The colours of the original's curses colour pairs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Color {
    #[default]
    Default,
    Black,
    Red,
    Green,
    Yellow,
    Blue,
    Magenta,
    Cyan,
    White,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cell {
    pub ch: char,
    pub fg: Color,
}

const BLANK: Cell = Cell {
    ch: ' ',
    fg: Color::Default,
};

/// A key press.  Printable keys and control characters arrive as
/// `Char(byte)`; Enter is `Char(b'\n')`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Char(u8),
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Backspace,
    /// Some key the game has no use for.
    Other,
    /// Input is gone (terminal closed).
    Eof,
}

/// The virtual curses window (`stdscr`).
#[derive(Clone, Debug)]
pub struct Screen {
    pub rows: i64,
    pub cols: i64,
    cells: Vec<Cell>,
    /// Cursor position.  `cur_r == rows` means "ran off the bottom" (further
    /// output is dropped until the next `mv`).
    pub cur_r: i64,
    pub cur_c: i64,
    /// Current foreground colour (`attron(COLOR_PAIR(..))`).
    pub fg: Color,
    /// Set by `clear()`/`redraw()`: the next flush repaints everything.
    pub needs_full: bool,
}

impl Screen {
    pub fn new(rows: i64, cols: i64) -> Screen {
        Screen {
            rows,
            cols,
            cells: vec![BLANK; (rows * cols).max(0) as usize],
            cur_r: 0,
            cur_c: 0,
            fg: Color::Default,
            needs_full: true,
        }
    }

    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    pub fn get(&self, r: i64, c: i64) -> Cell {
        if r < 0 || r >= self.rows || c < 0 || c >= self.cols {
            return BLANK;
        }
        self.cells[(r * self.cols + c) as usize]
    }

    /// `move(r, c)`: out of range moves are refused (curses returns ERR).
    pub fn mv(&mut self, r: i64, c: i64) {
        if r < 0 || r >= self.rows || c < 0 || c >= self.cols {
            return;
        }
        self.cur_r = r;
        self.cur_c = c;
    }

    pub fn set_fg(&mut self, fg: Color) {
        self.fg = fg;
    }

    /// `addch`
    pub fn addch(&mut self, ch: char) {
        if self.cur_r >= self.rows {
            return;
        }
        match ch {
            '\n' => {
                self.clrtoeol();
                self.cur_c = 0;
                self.cur_r += 1;
                if self.cur_r >= self.rows {
                    // no scrolling: stay on the last line
                    self.cur_r = self.rows - 1;
                }
            }
            '\r' => self.cur_c = 0,
            _ => {
                let i = (self.cur_r * self.cols + self.cur_c) as usize;
                self.cells[i] = Cell { ch, fg: self.fg };
                self.cur_c += 1;
                if self.cur_c >= self.cols {
                    self.cur_c = 0;
                    self.cur_r += 1;
                }
            }
        }
    }

    /// `addstr`
    pub fn addstr(&mut self, s: &str) {
        for ch in s.chars() {
            self.addch(ch);
        }
    }

    /// `clrtoeol`
    pub fn clrtoeol(&mut self) {
        if self.cur_r >= self.rows {
            return;
        }
        for c in self.cur_c..self.cols {
            self.cells[(self.cur_r * self.cols + c) as usize] = BLANK;
        }
    }

    /// `clear()`: erase, home the cursor, and force a full repaint.
    pub fn clear(&mut self) {
        for c in self.cells.iter_mut() {
            *c = BLANK;
        }
        self.cur_r = 0;
        self.cur_c = 0;
        self.needs_full = true;
    }

    /// `clearok(curscr, TRUE)`: repaint everything on the next refresh.
    pub fn redraw(&mut self) {
        self.needs_full = true;
    }

    /// Text of one row (trailing blanks kept).
    pub fn row_text(&self, r: i64) -> String {
        (0..self.cols).map(|c| self.get(r, c).ch).collect()
    }

    /// All rows with trailing blanks trimmed.
    pub fn text(&self) -> Vec<String> {
        (0..self.rows)
            .map(|r| self.row_text(r).trim_end().to_string())
            .collect()
    }
}

/// What the game needs from a terminal.
pub trait Backend {
    /// `(LINES, COLS)`
    fn size(&self) -> (i64, i64);
    /// `refresh()`: make the terminal look like `scr`.
    fn flush(&mut self, scr: &mut Screen);
    /// `getch()` (blocking).
    fn getch(&mut self) -> Key;
    /// `beep()`
    fn beep(&mut self);
    /// `napms()`
    fn sleep_ms(&mut self, ms: u64);
    /// `endwin()`: give the terminal back.
    fn shutdown(&mut self);
}

// ---------------------------------------------------------------------------
// crossterm

fn ct_color(c: Color) -> Option<CtColor> {
    Some(match c {
        Color::Default => return None,
        Color::Black => CtColor::Black,
        Color::Red => CtColor::DarkRed,
        Color::Green => CtColor::DarkGreen,
        Color::Yellow => CtColor::DarkYellow,
        Color::Blue => CtColor::DarkBlue,
        Color::Magenta => CtColor::DarkMagenta,
        Color::Cyan => CtColor::DarkCyan,
        Color::White => CtColor::Grey,
    })
}

/// A real terminal, driven through crossterm.
pub struct CrosstermBackend {
    out: BufWriter<io::Stdout>,
    prev: Vec<Cell>,
    prev_dims: (i64, i64),
    active: bool,
}

impl CrosstermBackend {
    pub fn new() -> io::Result<CrosstermBackend> {
        terminal::enable_raw_mode()?;
        let mut out = BufWriter::new(io::stdout());
        execute!(out, EnterAlternateScreen, Show)?;
        install_panic_hook();
        Ok(CrosstermBackend {
            out,
            prev: Vec::new(),
            prev_dims: (0, 0),
            active: true,
        })
    }
}

/// Make sure a panic (the port's `ASSERT`/`ABORT`) restores the terminal
/// before the message is printed.
fn install_panic_hook() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = terminal::disable_raw_mode();
            let _ = execute!(io::stdout(), LeaveAlternateScreen, Show, ResetColor);
            prev(info);
        }));
    });
}

impl Backend for CrosstermBackend {
    fn size(&self) -> (i64, i64) {
        let (c, r) = terminal::size().unwrap_or((80, 24));
        (r as i64, c as i64)
    }

    fn flush(&mut self, scr: &mut Screen) {
        let dims = (scr.rows, scr.cols);
        let full = scr.needs_full || self.prev_dims != dims || self.prev.len() != scr.cells().len();
        let _ = queue!(self.out, SetAttribute(Attribute::Bold));
        if full {
            let _ = queue!(self.out, ResetColor, Clear(ClearType::All));
            self.prev = vec![BLANK; scr.cells().len()];
            self.prev_dims = dims;
        }
        let mut last_fg: Option<Color> = None;
        let mut next_pos: Option<(i64, i64)> = None;
        for r in 0..scr.rows {
            for c in 0..scr.cols {
                let i = (r * scr.cols + c) as usize;
                let cell = scr.cells()[i];
                if cell == self.prev[i] {
                    continue;
                }
                if next_pos != Some((r, c)) {
                    let _ = queue!(self.out, MoveTo(c as u16, r as u16));
                }
                if last_fg != Some(cell.fg) {
                    match ct_color(cell.fg) {
                        Some(col) => {
                            let _ = queue!(self.out, SetForegroundColor(col));
                        }
                        None => {
                            let _ = queue!(self.out, ResetColor, SetAttribute(Attribute::Bold));
                        }
                    }
                    last_fg = Some(cell.fg);
                }
                let _ = queue!(self.out, Print(cell.ch));
                self.prev[i] = cell;
                next_pos = if c + 1 < scr.cols {
                    Some((r, c + 1))
                } else {
                    None
                };
            }
        }
        let cr = scr.cur_r.clamp(0, (scr.rows - 1).max(0));
        let cc = scr.cur_c.clamp(0, (scr.cols - 1).max(0));
        let _ = queue!(self.out, MoveTo(cc as u16, cr as u16));
        let _ = self.out.flush();
        scr.needs_full = false;
    }

    fn getch(&mut self) -> Key {
        loop {
            match event::read() {
                Ok(Event::Key(k)) => {
                    if k.kind == KeyEventKind::Release {
                        continue;
                    }
                    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
                    return match k.code {
                        KeyCode::Char(c) if ctrl => {
                            if c.eq_ignore_ascii_case(&'c') {
                                // curses would die from SIGINT here
                                self.shutdown();
                                std::process::exit(130);
                            }
                            if c.eq_ignore_ascii_case(&'h') {
                                Key::Backspace
                            } else if c.is_ascii_alphabetic() {
                                Key::Char(c.to_ascii_lowercase() as u8 - b'a' + 1)
                            } else {
                                Key::Other
                            }
                        }
                        KeyCode::Char(c) if c.is_ascii() => Key::Char(c as u8),
                        KeyCode::Char(_) => Key::Other,
                        KeyCode::Enter => Key::Char(b'\n'),
                        KeyCode::Tab => Key::Char(b'\t'),
                        KeyCode::Esc => Key::Char(27),
                        KeyCode::Backspace => Key::Backspace,
                        KeyCode::Up => Key::Up,
                        KeyCode::Down => Key::Down,
                        KeyCode::Left => Key::Left,
                        KeyCode::Right => Key::Right,
                        KeyCode::Home => Key::Home,
                        KeyCode::End => Key::End,
                        KeyCode::PageUp => Key::PageUp,
                        KeyCode::PageDown => Key::PageDown,
                        _ => Key::Other,
                    };
                }
                Ok(_) => continue,
                Err(_) => return Key::Eof,
            }
        }
    }

    fn beep(&mut self) {
        let _ = self.out.write_all(b"\x07");
        let _ = self.out.flush();
    }

    fn sleep_ms(&mut self, ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }

    fn shutdown(&mut self) {
        if self.active {
            self.active = false;
            let _ = execute!(
                self.out,
                ResetColor,
                SetAttribute(Attribute::Reset),
                LeaveAlternateScreen,
                Show
            );
            let _ = terminal::disable_raw_mode();
        }
    }
}

impl Drop for CrosstermBackend {
    fn drop(&mut self) {
        self.shutdown();
    }
}

// ---------------------------------------------------------------------------
// In-memory back end for tests

/// Shared state of a [`HeadlessBackend`] so a test can keep feeding it keys
/// after the backend has been moved into the game.
#[derive(Debug, Default)]
pub struct HeadlessState {
    pub keys: VecDeque<Key>,
    pub lines: i64,
    pub cols: i64,
    pub beeps: u32,
    pub slept_ms: u64,
    pub flushes: u32,
    pub shut_down: bool,
}

/// A terminal that reads keys from a queue and ignores drawing and delays.
#[derive(Clone)]
pub struct HeadlessBackend {
    pub state: Rc<RefCell<HeadlessState>>,
}

impl HeadlessBackend {
    pub fn new(lines: i64, cols: i64) -> HeadlessBackend {
        HeadlessBackend {
            state: Rc::new(RefCell::new(HeadlessState {
                lines,
                cols,
                ..Default::default()
            })),
        }
    }

    /// Queue keystrokes; `"\n"` is Enter.
    pub fn push_str(&self, s: &str) {
        let mut st = self.state.borrow_mut();
        for b in s.bytes() {
            st.keys.push_back(Key::Char(b));
        }
    }

    pub fn push_key(&self, k: Key) {
        self.state.borrow_mut().keys.push_back(k);
    }

    pub fn pending(&self) -> usize {
        self.state.borrow().keys.len()
    }
}

impl Backend for HeadlessBackend {
    fn size(&self) -> (i64, i64) {
        let s = self.state.borrow();
        (s.lines, s.cols)
    }
    fn flush(&mut self, scr: &mut Screen) {
        scr.needs_full = false;
        self.state.borrow_mut().flushes += 1;
    }
    fn getch(&mut self) -> Key {
        match self.state.borrow_mut().keys.pop_front() {
            Some(k) => k,
            None => panic!("headless backend: key script exhausted"),
        }
    }
    fn beep(&mut self) {
        self.state.borrow_mut().beeps += 1;
    }
    fn sleep_ms(&mut self, ms: u64) {
        self.state.borrow_mut().slept_ms += ms;
    }
    fn shutdown(&mut self) {
        self.state.borrow_mut().shut_down = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addstr_wraps_at_the_right_edge() {
        let mut s = Screen::new(3, 5);
        s.addstr("abcdefg");
        assert_eq!(s.text(), vec!["abcde", "fg", ""]);
        assert_eq!((s.cur_r, s.cur_c), (1, 2));
    }

    #[test]
    fn newline_clears_to_eol_and_goes_to_next_line() {
        let mut s = Screen::new(3, 6);
        s.addstr("xxxxxx");
        s.mv(0, 2);
        s.addch('\n');
        assert_eq!(s.text()[0], "xx");
        assert_eq!((s.cur_r, s.cur_c), (1, 0));
    }

    #[test]
    fn out_of_range_move_is_refused() {
        let mut s = Screen::new(3, 5);
        s.mv(1, 1);
        s.mv(9, 9);
        assert_eq!((s.cur_r, s.cur_c), (1, 1));
    }

    #[test]
    fn clear_homes_cursor_and_forces_repaint() {
        let mut s = Screen::new(2, 2);
        s.needs_full = false;
        s.addstr("ab");
        s.clear();
        assert!(s.needs_full);
        assert_eq!((s.cur_r, s.cur_c), (0, 0));
        assert_eq!(s.text(), vec!["", ""]);
    }
}
