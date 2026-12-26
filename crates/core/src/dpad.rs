//! One direction at a time.
//!
//! A deep press on some d-pads also touches a neighbour, which can even
//! outlast the direction meant. So the first one counts until it's let go,
//! and another takes over only after being held alone for a while.

use std::collections::BTreeSet;
use std::time::Duration;

use crate::Button;

const ALONE: Duration = Duration::from_millis(80);

#[derive(Default)]
pub struct Dpad {
    held: BTreeSet<Button>,
    current: Option<Button>,
    /// Told to the engine. Lags `current` until the next turn.
    told: Option<Button>,
    alone: Option<(Button, Duration)>,
}

impl Dpad {
    pub fn input(&mut self, b: Button, down: bool, now: Duration) {
        if down {
            if self.held.is_empty() {
                self.current = Some(b);
            }
            self.held.insert(b);
        } else {
            self.held.remove(&b);
            if self.current == Some(b) {
                self.current = None;
            }
        }
        let only = if self.current.is_none() && self.held.len() == 1 { self.held.first().copied() } else { None };
        self.alone = only.map(|b| match self.alone {
            Some((was, since)) if was == b => (b, since),
            _ => (b, now),
        });
    }

    pub fn waiting(&self) -> bool {
        self.alone.is_some()
    }

    pub fn told(&self) -> Option<Button> {
        self.told
    }

    pub fn turn(&mut self, now: Duration) -> Vec<(Button, bool)> {
        if let Some((b, since)) = self.alone
            && now.saturating_sub(since) >= ALONE
        {
            self.current = Some(b);
            self.alone = None;
        }
        let was = std::mem::replace(&mut self.told, self.current);
        if was == self.current {
            return Vec::new();
        }
        was.map(|b| (b, false)).into_iter().chain(self.current.map(|b| (b, true))).collect()
    }
}
