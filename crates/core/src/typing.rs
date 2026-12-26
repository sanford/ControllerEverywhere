//! Typing with a spiral: turn either stick to a letter, and A types it.

use std::f32::consts::{PI, TAU};
use std::time::Duration;

/// Everything on a US keyboard, clockwise from the top and outwards. All of it
/// shows all the time.
const ALL: &str = "abcdefghijklmnopqrstuvwxyz.,?!'-@_1234567890\":;/()&#$%+=*<>[]{}\\|^~`";
pub const PLACES: usize = 68;
/// How many to a turn.
pub const TURN: usize = 17;
/// Where the numbers start, and the symbols after them.
pub const NUMBERS: usize = 34;
pub const SYMBOLS: usize = 44;

/// What a place on the spiral types.
pub fn letter(place: usize, capitals: bool) -> char {
    let c = ALL.as_bytes()[place % PLACES] as char;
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

/// A button that works held, tapped for one letter, or tapped twice to lock.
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

/// What the spiral should look like.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Typing {
    pub place: usize,
    pub capitals: bool,
    /// Whether they stay that way.
    pub locked: bool,
    /// How many letters so far.
    pub typed: u32,
}

#[derive(Default)]
pub(crate) struct Spiral {
    /// Stays where it is when the stick is let go, so A types it either way.
    place: usize,
    out: bool,
    /// Where to go back to, after a jump.
    before: usize,
    /// The d-pad held: which way, and when it next steps.
    stepping: Option<(isize, Duration)>,
    pub capitals: Shift,
    typed: u32,
}

impl Spiral {
    /// Each direction has a place on every turn. The nearest one along the
    /// spiral is meant, so winding round goes on from one turn to the next.
    pub fn aim(&mut self, (x, y): (f32, f32), dead: f32) {
        let enough = if self.out { dead.max(0.35) } else { (dead + 0.1).max(0.5) };
        self.out = x.hypot(y) > enough;
        if !self.out {
            return;
        }
        let to = (y.atan2(x) + PI / 2.0).rem_euclid(TAU) / TAU * TURN as f32;
        let from = self.place as f32;
        // Just before the top is also just before the first place.
        let near = (-1..(PLACES / TURN) as isize).map(|turn| to + (turn * TURN as isize) as f32);
        let Some(to) = near.filter(|p| *p > -0.5 && *p < PLACES as f32 - 0.5).min_by(|a, b| (a - from).abs().total_cmp(&(b - from).abs())) else { return };
        // A little past halfway, so it doesn't flicker between two.
        if (to - from).abs() > 0.65 {
            self.place = to.round() as usize;
        }
    }

    /// To where those start, or back from them.
    pub fn jump(&mut self, to: usize) {
        let end = if to == NUMBERS { SYMBOLS } else { PLACES };
        if (to..end).contains(&self.place) {
            self.place = self.before;
        } else {
            if self.place < NUMBERS {
                self.before = self.place;
            }
            self.place = to;
        }
    }

    pub fn step(&mut self, by: isize, again: Duration) {
        self.place = (self.place as isize + by).rem_euclid(PLACES as isize) as usize;
        self.stepping = Some((by, again));
    }

    pub fn stop(&mut self) {
        self.stepping = None;
    }

    pub fn tick(&mut self, now: Duration, every: Duration) {
        if let Some((by, at)) = self.stepping
            && now >= at
        {
            self.step(by, now + every);
        }
    }

    pub fn press(&mut self) -> char {
        let c = letter(self.place, self.capitals.on());
        if c.is_ascii_alphabetic() {
            self.capitals.typed();
        }
        self.typed += 1;
        c
    }

    pub fn show(&self) -> Typing {
        Typing { place: self.place, capitals: self.capitals.on(), locked: self.capitals.latch == Latch::Locked, typed: self.typed }
    }
}
