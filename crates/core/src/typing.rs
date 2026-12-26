//! Typing with petals: the left stick points at one, and the button in the
//! same place as a letter types it.

use std::f32::consts::{PI, TAU};
use std::time::Duration;

use crate::Button;

/// Clockwise from the top. In each: left, top, right, bottom, as the buttons are.
const LETTERS: [[char; 4]; 8] = [
    ['a', 'b', 'c', 'd'],
    ['e', 'f', 'g', 'h'],
    ['i', 'j', 'k', 'l'],
    ['m', 'n', 'o', 'p'],
    ['q', 'r', 's', 't'],
    ['u', 'v', 'w', 'x'],
    ['y', 'z', ',', '.'],
    ['?', '!', '\'', '-'],
];
const SYMBOLS: [[char; 4]; 8] = [
    ['1', '2', '3', '4'],
    ['5', '6', '7', '8'],
    ['9', '0', '+', '='],
    ['@', '#', '$', '%'],
    ['&', '*', '_', '-'],
    ['(', ')', '[', ']'],
    ['/', '\\', ':', ';'],
    ['"', '<', '>', '|'],
];
const MORE: [[char; 4]; 8] = [
    ['£', '€', '¥', '¢'],
    ['°', '§', '©', '®'],
    ['±', '×', '÷', '≠'],
    ['`', '^', '~', '•'],
    ['–', '—', '…', '·'],
    ['{', '}', '«', '»'],
    ['¿', '¡', '“', '”'],
    ['‘', '’', '™', '¶'],
];

/// What a place on a petal types.
pub fn letter(petal: usize, slot: usize, capitals: bool, symbols: bool) -> char {
    let c = match (symbols, capitals) {
        (false, _) => LETTERS,
        (true, false) => SYMBOLS,
        (true, true) => MORE,
    }[petal % 8][slot % 4];
    if capitals { c.to_ascii_uppercase() } else { c }
}

/// The place on a petal that a button types.
pub fn slot(b: Button) -> Option<usize> {
    [Button::West, Button::North, Button::East, Button::South].iter().position(|x| *x == b)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Latch {
    #[default]
    Off,
    /// For the next letter.
    Once,
    Locked,
}

/// A trigger that works held, tapped for one letter, or tapped twice to lock.
#[derive(Clone, Copy, Default)]
pub(crate) struct Shift {
    since: Option<Duration>,
    used: bool,
    latch: Latch,
}

const A_TAP: Duration = Duration::from_millis(400);

impl Shift {
    pub fn input(&mut self, down: bool, now: Duration) {
        if down {
            (self.since, self.used) = (Some(now), false);
        } else if let Some(since) = self.since.take()
            && !self.used
            && now.saturating_sub(since) < A_TAP
        {
            self.latch = match self.latch {
                Latch::Off => Latch::Once,
                Latch::Once => Latch::Locked,
                Latch::Locked => Latch::Off,
            };
        }
    }

    pub fn on(&self) -> bool {
        self.since.is_some() || self.latch != Latch::Off
    }

    fn typed(&mut self) {
        self.used = true;
        if self.latch == Latch::Once {
            self.latch = Latch::Off;
        }
    }
}

/// What the petals should look like.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Typing {
    pub stick: (f32, f32),
    pub petal: Option<usize>,
    pub capitals: bool,
    pub symbols: bool,
    /// Whether they stay that way.
    pub locked: bool,
    /// How many letters so far, and where the last one was.
    pub typed: u32,
    pub last: (usize, usize),
}

/// Thumbs let go a little before they press.
const LINGER: Duration = Duration::from_millis(120);

#[derive(Default)]
pub(crate) struct Petals {
    petal: Option<usize>,
    /// When the stick was last out at a petal.
    seen: Duration,
    pub capitals: Shift,
    pub symbols: Shift,
    typed: u32,
    last: (usize, usize),
}

impl Petals {
    pub fn aim(&mut self, (x, y): (f32, f32), dead: f32, now: Duration) {
        // Harder to leave than to enter, so a petal doesn't flicker at the edge.
        let out = if self.petal.is_some() { dead.max(0.35) } else { (dead + 0.1).max(0.5) };
        if x.hypot(y) > out {
            let turn = (y.atan2(x) + PI / 2.0).rem_euclid(TAU);
            let off = |i: usize| (turn - i as f32 * TAU / 8.0 + PI).rem_euclid(TAU) - PI;
            if !self.petal.is_some_and(|i| off(i).abs() < TAU / 16.0 + 0.12) {
                self.petal = Some((turn / (TAU / 8.0)).round() as usize % 8);
            }
            self.seen = now;
        } else if now.saturating_sub(self.seen) > LINGER {
            self.petal = None;
        }
    }

    /// What that place types, if the stick is at a petal.
    pub fn press(&mut self, slot: usize) -> Option<char> {
        let petal = self.petal?;
        let c = letter(petal, slot, self.capitals.on(), self.symbols.on());
        self.capitals.typed();
        self.symbols.typed();
        self.typed += 1;
        self.last = (petal, slot);
        Some(c)
    }

    pub fn show(&self, stick: (f32, f32)) -> Typing {
        Typing {
            stick,
            petal: self.petal,
            capitals: self.capitals.on(),
            symbols: self.symbols.on(),
            locked: self.capitals.latch == Latch::Locked || self.symbols.latch == Latch::Locked,
            typed: self.typed,
            last: self.last,
        }
    }
}
