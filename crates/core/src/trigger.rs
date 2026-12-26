//! A trigger that learns its real range.
//!
//! Some never get near the end: an Elite 2 with its trigger stops closed can
//! top out at 12%. Others rest a little above zero.

/// Below this it's at rest.
const REST: f32 = 0.055;
/// The first pull counts from here, before anything is known.
const LEAST: f32 = 0.08;

#[derive(Default)]
pub struct Trigger {
    value: f32,
    /// How far it's known to go.
    top: f32,
    /// How far this pull has got.
    pull: f32,
    down: bool,
    /// Whether this pull has counted.
    counted: bool,
    /// Pulls in a row that didn't get far enough, and the furthest of them.
    missed: (u32, f32),
}

impl Trigger {
    fn threshold(&self) -> f32 {
        (self.top * 0.35).max(LEAST)
    }

    /// Whether it went down or up.
    pub fn input(&mut self, v: f32) -> Option<bool> {
        self.value = v;
        self.pull = self.pull.max(v);
        self.top = self.top.max(v);
        let was = self.down;
        self.down = if was { v > self.threshold() * 0.6 } else { v >= self.threshold() };
        self.counted |= self.down;
        if v <= REST {
            // Back at rest. Two short pulls in a row mean it now stops sooner.
            if self.counted {
                self.missed = (0, 0.0);
            } else if self.pull >= LEAST {
                self.missed = (self.missed.0 + 1, self.missed.1.max(self.pull));
                if self.missed.0 >= 2 {
                    self.top = self.missed.1;
                    self.missed = (0, 0.0);
                }
            }
            (self.pull, self.counted) = (0.0, false);
        }
        (self.down != was).then_some(self.down)
    }

    /// From 0 to 1 over the range it really has.
    pub fn amount(&self) -> f32 {
        if self.value <= REST { 0.0 } else { ((self.value - REST) / (self.top - REST).max(0.05)).clamp(0.0, 1.0) }
    }
}
