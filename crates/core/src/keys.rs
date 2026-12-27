//! Typing: the alphabet in two rows, with numbers and symbols below and words
//! above. One place is lit, and A takes whatever that is.

use std::time::Duration;

use crate::{Out, Tap, words};

pub const COLUMNS: usize = 13;
/// Two of letters, one of numbers, one of symbols.
const KEYS: [&str; 4] = ["abcdefghijklm", "nopqrstuvwxyz", "1234567890.,?", "!'\"-@_/:;()&#"];
/// What the last two become with capitals.
const MORE: [&str; 2] = ["$%+=*<>[]{}\\|", "^~`£€¥¢°§©®•…"];
pub const ROWS: usize = KEYS.len();
pub const NUMBERS: usize = 2;
pub const SYMBOLS: usize = 3;
/// Suggestions, after the word as it's typed.
pub const WORDS: usize = 4;

/// What a place types.
pub fn key(row: usize, column: usize, capitals: bool, more: bool) -> char {
    let row = row % ROWS;
    let from = if more && row >= NUMBERS { MORE[row - NUMBERS] } else { KEYS[row] };
    let c = from.chars().nth(column % COLUMNS).unwrap_or(' ');
    if capitals { c.to_ascii_uppercase() } else { c }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Latch {
    #[default]
    Off,
    /// For the next letter.
    Once,
    Locked,
}

/// A press turns it on for one letter, or off. Holding locks it.
#[derive(Clone, Copy, Default)]
pub(crate) struct Shift {
    /// Since when it's been held, until that has locked it.
    since: Option<Duration>,
    latch: Latch,
}

const A_HOLD: Duration = Duration::from_millis(400);

impl Shift {
    /// `off` if this press only turns off a capital that nobody asked for.
    fn input(&mut self, down: bool, off: bool, now: Duration) {
        let locked = self.latch == Latch::Locked;
        if down && !off {
            self.latch = if self.latch == Latch::Off { Latch::Once } else { Latch::Off };
        }
        // Unlocking and then not letting go in time shouldn't lock it again.
        self.since = (down && !locked).then_some(now);
    }

    pub fn tick(&mut self, now: Duration) {
        if self.since.is_some_and(|since| now.saturating_sub(since) >= A_HOLD) {
            (self.since, self.latch) = (None, Latch::Locked);
        }
    }

    fn typed(&mut self) {
        if self.latch == Latch::Once {
            self.latch = Latch::Off;
        }
    }
}

/// What the keyboard should look like.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Typing {
    pub row: usize,
    pub column: usize,
    pub capitals: bool,
    /// The rarer symbols are showing.
    pub more: bool,
    /// Capitals stay on.
    pub locked: bool,
    /// Ready to be moved, while View is held.
    pub moving: bool,
    /// How many letters so far.
    pub typed: u32,
    /// In a password box, or not known yet.
    pub private: bool,
    /// Private, and that's been checked.
    pub off: bool,
    /// What's been typed since the last space, whatever it is.
    pub word: String,
    /// It's finished, and the next one will bring a space.
    pub done: bool,
    /// What could come of it.
    pub words: Vec<String>,
    /// What's lit above, in place of a letter: the word as typed, then `words`.
    pub chosen: Option<usize>,
    /// Whose buttons to name.
    pub hands: crate::Hands,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}

/// What a mouse did to the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// Row and column.
    Key(usize, usize),
    /// As `Typing::chosen` counts them.
    Word(usize),
    /// What A does.
    Press,
    Space,
    Enter,
    /// Down, then up.
    Delete(bool),
    /// Down, then up.
    Capitals(bool),
    Along(bool),
    /// To this row, or back from it.
    Jump(usize),
    /// What B does.
    Back,
    Close,
}

pub(crate) struct Keys {
    row: usize,
    column: usize,
    /// Where to go back to, after a jump.
    before: (usize, usize),
    /// The way the stick or d-pad goes, and when it next moves.
    stick: Option<(Way, Duration)>,
    dpad: Option<(Way, Duration)>,
    pub shift: Shift,
    /// Since when View has been held.
    held: Option<Duration>,
    moving: bool,
    /// A sentence is starting.
    auto: bool,
    typed: u32,
    /// What's been typed since the text cursor was last known to move. Never
    /// saved, and gone as the keyboard closes.
    text: String,
    pub private: bool,
    checked: bool,
    words: Vec<String>,
    chosen: Option<usize>,
    /// The word is finished, and this is what it was before that. The next one
    /// brings a space.
    done: Option<String>,
}

impl Default for Keys {
    fn default() -> Self {
        words::load();
        Self {
            row: 0,
            column: 0,
            before: (0, 0),
            stick: None,
            dpad: None,
            shift: Shift::default(),
            held: None,
            moving: false,
            auto: false,
            typed: 0,
            text: String::new(),
            // Until it's known not to be.
            private: true,
            checked: false,
            words: Vec::new(),
            chosen: None,
            done: None,
        }
    }
}

/// How long until it moves again: quicker the further the stick is.
fn again(way: Way, far: f32) -> Duration {
    match way {
        Way::Left | Way::Right => Duration::from_millis(230 - (170.0 * ((far - 0.5) * 2.0).clamp(0.0, 1.0)) as u64),
        Way::Up | Way::Down => Duration::from_millis(260),
    }
}
const FIRST: Duration = Duration::from_millis(330);

impl Keys {
    pub fn aim(&mut self, (x, y): (f32, f32), dead: f32, now: Duration) {
        let far = x.hypot(y);
        if far < if self.stick.is_some() { dead.max(0.35) } else { (dead + 0.1).max(0.5) } {
            self.stick = None;
        } else {
            // It takes a clear change of mind to turn from across to up or down.
            let across = match self.stick {
                Some((Way::Left | Way::Right, _)) => y.abs() < x.abs() * 1.7,
                Some(_) => x.abs() > y.abs() * 1.7,
                None => x.abs() >= y.abs(),
            };
            let way = match across {
                true if x < 0.0 => Way::Left,
                true => Way::Right,
                false if y < 0.0 => Way::Up,
                false => Way::Down,
            };
            match self.stick {
                Some((was, at)) if was == way => {
                    if now >= at {
                        self.go(way);
                        self.stick = Some((way, now + again(way, far)));
                    }
                }
                _ => {
                    self.go(way);
                    self.stick = Some((way, now + FIRST));
                }
            }
        }
        if let Some((way, at)) = self.dpad
            && now >= at
        {
            self.go(way);
            self.dpad = Some((way, now + again(way, 0.8)));
        }
    }

    /// Whether View is held. A tap is Escape, and shows nothing.
    pub fn holding(&mut self, down: bool, now: Duration) {
        self.held = down.then(|| self.held.unwrap_or(now));
        self.moving = self.held.is_some_and(|since| now.saturating_sub(since) >= Duration::from_millis(150));
    }

    pub fn dpad(&mut self, way: Way, down: bool, now: Duration) {
        if down {
            self.go(way);
            self.dpad = Some((way, now + FIRST));
        } else if self.dpad.is_some_and(|d| d.0 == way) {
            self.dpad = None;
        }
    }

    fn go(&mut self, way: Way) {
        match (self.chosen, way) {
            (Some(_), Way::Down) => self.chosen = None,
            (Some(_), Way::Up) => {}
            (Some(n), Way::Left) => self.chosen = Some(n.saturating_sub(1)),
            (Some(n), Way::Right) => self.chosen = Some((n + 1).min(self.words.len())),
            (None, Way::Left) => self.column = (self.column + COLUMNS - 1) % COLUMNS,
            (None, Way::Right) => self.column = (self.column + 1) % COLUMNS,
            (None, Way::Down) => self.row = (self.row + 1).min(ROWS - 1),
            (None, Way::Up) if self.row > 0 => self.row -= 1,
            (None, Way::Up) => self.chosen = (!self.typed_word().is_empty()).then_some(0),
        }
    }

    /// Along the words, starting from the one as typed. Back past it is the
    /// letters again.
    pub fn along(&mut self, on: bool) {
        self.chosen = match self.chosen {
            None if on && !self.words.is_empty() => Some(1),
            Some(n) if on => Some((n + 1).min(self.words.len())),
            Some(n) if n > 0 => Some(n - 1),
            _ => None,
        };
    }

    /// Lights a letter.
    pub fn to(&mut self, row: usize, column: usize) {
        (self.row, self.column, self.chosen) = (row.min(ROWS - 1), column.min(COLUMNS - 1), None);
    }

    /// Lights a word. False if there's no such word.
    pub fn choose(&mut self, n: usize) -> bool {
        let there = n <= self.words.len() && !self.typed_word().is_empty();
        if there {
            self.chosen = Some(n);
        }
        there
    }

    /// Back to the letters. False if it was there already.
    pub fn back(&mut self) -> bool {
        self.chosen.take().is_some()
    }

    /// To the numbers or symbols, or back from them.
    pub fn jump(&mut self, row: usize) {
        self.chosen = None;
        if self.row == row {
            (self.row, self.column) = self.before;
        } else {
            if self.row < NUMBERS {
                self.before = (self.row, self.column);
            }
            (self.row, self.column) = (row, 0);
        }
    }

    pub fn shift(&mut self, down: bool, now: Duration) {
        let off = down && std::mem::take(&mut self.auto);
        self.shift.input(down, off, now);
    }

    fn capitals(&self) -> bool {
        self.shift.latch != Latch::Off || self.auto
    }

    /// A lock is for letters, as Caps Lock is.
    fn more(&self) -> bool {
        self.shift.latch == Latch::Once
    }

    /// What A does.
    pub fn press(&mut self, out: &mut Vec<Out>) {
        if let Some(n) = self.chosen {
            return self.pick(n, out);
        }
        let c = key(self.row, self.column, self.capitals(), self.more());
        self.shift.typed();
        self.typed += 1;
        // As phones do it: the space after a finished word comes with the next.
        if self.done.take().is_some() && (c.is_alphanumeric() || "(&#$€£¥".contains(c)) {
            self.text.push(' ');
            out.push(Out::Type(' '));
        }
        self.text.push(c);
        out.push(Out::Type(c));
        self.look();
    }

    fn pick(&mut self, n: usize, out: &mut Vec<Out>) {
        let typed = self.word().to_string();
        // The first is there already, and is only finished.
        if let Some(word) = n.checked_sub(1).and_then(|n| self.words.get(n)).cloned() {
            let same = typed.chars().zip(word.chars()).take_while(|(a, b)| a == b).count();
            out.extend(typed.chars().skip(same).map(|_| Out::Tap(Tap::Backspace)));
            out.extend(word.chars().skip(same).map(Out::Type));
            self.text.truncate(self.text.len() - typed.len());
            self.text.push_str(&word);
        }
        self.typed += 1;
        self.done = Some(typed);
        self.look();
    }

    pub fn space(&mut self, out: &mut Vec<Out>) {
        self.done = None;
        self.text.push(' ');
        out.push(Out::Type(' '));
        self.look();
    }

    pub fn enter(&mut self, out: &mut Vec<Out>) {
        self.done = None;
        self.text.push('\n');
        out.push(Out::Tap(Tap::Enter));
        self.look();
    }

    /// A letter was deleted.
    pub fn deleted(&mut self) {
        self.done = None;
        self.text.pop();
        self.look();
    }

    /// The text cursor may be somewhere else now.
    pub fn moved(&mut self) {
        self.done = None;
        self.text.clear();
        self.look();
    }

    pub fn typing_into(&mut self, private: bool) {
        self.checked = true;
        if self.private != private {
            self.private = private;
            self.moved();
        }
    }

    /// Everything since the last space.
    fn typed_word(&self) -> &str {
        if self.private { "" } else { self.text.rsplit(char::is_whitespace).next().unwrap_or("") }
    }

    /// The word being typed, if it's one that could be suggested for.
    fn word(&self) -> &str {
        let word = self.text.rfind(|c: char| !c.is_ascii_alphabetic() && c != '\'').map_or(0, |i| i + self.text[i..].chars().next().map_or(1, char::len_utf8));
        // Not part of an address, a file or a password-like jumble.
        let joined = self.text[..word].chars().next_back().is_some_and(|c| !c.is_whitespace() && !"(\"-/".contains(c));
        if joined { "" } else { self.text[word..].trim_start_matches('\'') }
    }

    /// After anything changes.
    fn look(&mut self) {
        if self.text.len() > 200 {
            let from = self.text.char_indices().map(|c| c.0).find(|i| self.text.len() - i <= 100).unwrap_or(0);
            self.text.drain(..from);
        }
        self.chosen = None;
        self.words = if self.private { Vec::new() } else { words::suggest(self.word(), WORDS) };
        // The way back from a word that replaced it.
        if let Some(before) = self.done.clone().filter(|b| !b.is_empty() && b != self.word()) {
            self.words.retain(|w| *w != before);
            self.words.insert(0, before);
            self.words.truncate(WORDS);
        }
        let done = self.text.trim_end();
        self.auto = !self.private && (done.len() < self.text.len() || self.done.is_some()) && done.ends_with(['.', '?', '!']);
    }

    pub fn show(&self) -> Typing {
        Typing {
            row: self.row,
            column: self.column,
            capitals: self.capitals(),
            more: self.more(),
            locked: self.shift.latch == Latch::Locked,
            moving: self.moving,
            typed: self.typed,
            private: self.private,
            off: self.private && self.checked,
            word: self.typed_word().into(),
            done: self.done.is_some(),
            words: self.words.clone(),
            chosen: self.chosen,
            hands: Default::default(),
        }
    }
}
