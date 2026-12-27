//! What each controller input does.
//!
//! Input and the time go in, [`Out`] comes out. Nothing here talks to an
//! operating system or reads a clock, so a recording replays the same way
//! every time, everywhere.

mod buttons;
mod dpad;
mod keys;
mod trigger;
mod words;

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use buttons::Does;
pub use buttons::{Action, Buttons, Hands};
use dpad::Dpad;
use keys::{Keys, Way};
pub use keys::{COLUMNS, Click, NUMBERS, ROWS, SYMBOLS, Typing, WORDS, key};
use trigger::Trigger;

pub type PadId = u32;
/// Stands in for a controller when a mouse holds something on the keyboard.
const MOUSE: PadId = PadId::MAX;

/// By position, not by label: Nintendo's B and Xbox's A are both `South`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Button {
    South,
    East,
    West,
    North,
    Back,
    Start,
    Guide,
    LeftStick,
    RightStick,
    LeftShoulder,
    RightShoulder,
    Up,
    Down,
    Left,
    Right,
    LeftTrigger,
    RightTrigger,
    UpperRightPaddle,
    UpperLeftPaddle,
    LowerRightPaddle,
    LowerLeftPaddle,
    Touchpad,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    LeftX,
    /// Down is positive, as on screen.
    LeftY,
    RightX,
    RightY,
    LeftTrigger,
    RightTrigger,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Connected { pad: PadId, name: String },
    Disconnected { pad: PadId },
    Button { pad: PadId, button: Button, down: bool },
    /// Sticks from -1 to 1, triggers from 0 to 1.
    Axis { pad: PadId, axis: Axis, value: f32 },
}

/// Something that stays down for as long as its button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Hold {
    LeftClick,
    RightClick,
    MiddleClick,
    Enter,
    Up,
    Down,
    Left,
    Right,
    Backspace,
}

impl Hold {
    pub const ALL: [Hold; 9] = [Hold::LeftClick, Hold::RightClick, Hold::MiddleClick, Hold::Enter, Hold::Up, Hold::Down, Hold::Left, Hold::Right, Hold::Backspace];

    fn repeats(self) -> bool {
        matches!(self, Hold::Up | Hold::Down | Hold::Left | Hold::Right | Hold::Backspace)
    }
}

/// Something done once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap {
    Escape,
    /// Back and forward in a browser or file window.
    Back,
    Forward,
    /// The Start menu, or Spotlight.
    Launcher,
    Enter,
    Backspace,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Out {
    /// In points on a screen 1080 high. The platform scales it.
    Move { dx: f32, dy: f32 },
    /// Likewise. Down and right are positive.
    Scroll { dx: f32, dy: f32 },
    Hold { what: Hold, down: bool },
    /// A key still down, sent again as a keyboard would.
    Repeat(Hold),
    Tap(Tap),
    /// Whatever the keyboard layout.
    Type(char),
    /// Said on the controller itself, by rumble.
    Paused { pad: Option<PadId>, paused: bool },
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub dead_zone: f32,
    /// Points a second with the stick all the way over.
    pub pointer_speed: f32,
    /// How much faster it gets when the stick stays all the way over.
    pub boost: f32,
    pub scroll_speed: f32,
    /// What's left of the pointer's speed with the left trigger all the way in.
    pub precise: f32,
    pub repeat_after: Duration,
    pub repeat_every: Duration,
    /// Words, while typing.
    pub suggest: bool,
    pub buttons: Buttons,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dead_zone: 0.15,
            pointer_speed: 1500.0,
            boost: 1.6,
            scroll_speed: 1800.0,
            precise: 0.25,
            repeat_after: Duration::from_millis(400),
            repeat_every: Duration::from_millis(45),
            suggest: true,
            buttons: Buttons::default(),
        }
    }
}

#[derive(Default)]
struct Pad {
    name: String,
    left: (f32, f32),
    right: (f32, f32),
    left_trigger: Trigger,
    right_trigger: Trigger,
    dpad: Dpad,
    down: BTreeSet<Button>,
    /// Back and Start, once they've paused or resumed: letting go does nothing.
    spent: BTreeSet<Button>,
    /// The keyboard has just opened or closed: what the sticks do waits for them
    /// to rest.
    resting: bool,
    /// The right stick moved the keyboard, and doesn't again until it's let back.
    shoved: bool,
    /// Nor does it scroll until it rests.
    settling: bool,
    /// With one hand, when the button that pauses went down.
    pausing: Option<Duration>,
}

impl Pad {
    /// The stick that moves the pointer, and the light on the keyboard.
    fn points(&self, hands: Hands) -> (f32, f32) {
        if hands == Hands::Right { self.right } else { self.left }
    }
}

#[derive(Default)]
pub struct Engine {
    pub settings: Settings,
    pads: BTreeMap<PadId, Pad>,
    paused: bool,
    /// The controller that's typing. Any others carry on as usual.
    typing: Option<(PadId, Keys)>,
    /// What's held, and by which buttons. Let go once the last one is.
    held: BTreeMap<Hold, BTreeSet<(PadId, Button)>>,
    repeat: Option<(Hold, Duration)>,
    all_the_way: Option<Duration>,
    /// A mouse is holding down Capitals on the keyboard.
    capitals_clicked: bool,
    /// Where the keyboard was told to go: across, then down.
    shoves: Vec<(i8, i8)>,
    /// The next button pressed is only to be told of.
    listening: bool,
    heard: Option<Button>,
    /// Since when a button has been scrolling.
    scrolling: Option<Duration>,
    last: Duration,
    out: Vec<Out>,
}

/// With one hand, how long its button is held to pause.
const TO_PAUSE: Duration = Duration::from_secs(1);

fn tilt(v: (f32, f32), dead: f32) -> (f32, f32, f32) {
    let m = v.0.hypot(v.1);
    if m <= dead {
        return (0.0, 0.0, 0.0);
    }
    (v.0 / m, v.1 / m, ((m - dead) / (0.97 - dead)).min(1.0))
}

impl Engine {
    pub fn new(settings: Settings) -> Self {
        Self { settings, ..Default::default() }
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    /// The names of the controllers connected.
    pub fn pads(&self) -> impl Iterator<Item = &str> {
        self.pads.values().map(|p| p.name.as_str())
    }

    pub fn pad_ids(&self) -> impl Iterator<Item = PadId> {
        self.pads.keys().copied()
    }

    /// What's held down now, for whoever has to let go if this can't.
    pub fn held(&self) -> impl Iterator<Item = Hold> {
        self.held.keys().copied()
    }

    /// What to show of the keyboard, while it's open.
    pub fn typing(&self) -> Option<Typing> {
        self.typing.as_ref().map(|(_, keys)| Typing { hands: self.settings.buttons.hands(), ..keys.show() })
    }

    /// Whether what's being typed into is private, a password box for one.
    /// Nothing is suggested until it's known.
    pub fn typing_into(&mut self, private: bool) {
        if let Some((_, keys)) = &mut self.typing {
            keys.typing_into(private || !self.settings.suggest);
        }
    }

    /// Something else may have moved the text cursor.
    pub fn text_moved(&mut self) {
        if let Some((_, keys)) = &mut self.typing {
            keys.moved();
        }
    }

    pub fn stop_typing(&mut self) {
        self.capitals_clicked = false;
        if let Some((pad, _)) = self.typing.take() {
            self.release_all();
            if let Some(p) = self.pads.get_mut(&pad) {
                p.resting = true;
            }
        }
    }

    /// Whether it needs turning often: something is moving, or about to.
    pub fn busy(&self) -> bool {
        let dead = self.settings.dead_zone;
        self.repeat.is_some()
            || self.scrolling.is_some()
            || self.pads.values().any(|p| p.dpad.waiting() || (!self.paused && (p.left.0.hypot(p.left.1) > dead || p.right.0.hypot(p.right.1) > dead)))
    }

    /// Ways the keyboard was moved since the last call: -1, 0 or 1 across, then
    /// down.
    pub fn shoves(&mut self) -> Vec<(i8, i8)> {
        std::mem::take(&mut self.shoves)
    }

    /// Has the next button pressed do nothing but be `heard`.
    pub fn listen(&mut self, on: bool) {
        (self.listening, self.heard) = (on, None);
    }

    pub fn heard(&mut self) -> Option<Button> {
        self.heard.take()
    }

    /// Everything decided since the last call.
    pub fn take(&mut self) -> Vec<Out> {
        std::mem::take(&mut self.out)
    }

    pub fn pause(&mut self, paused: bool, pad: Option<PadId>) {
        if self.paused != paused {
            self.paused = paused;
            self.stop_typing();
            self.release_all();
            self.out.push(Out::Paused { pad, paused });
        }
    }

    pub fn release_all(&mut self) {
        self.repeat = None;
        self.all_the_way = None;
        for what in std::mem::take(&mut self.held).into_keys() {
            self.out.push(Out::Hold { what, down: false });
        }
    }

    pub fn input(&mut self, input: Input, now: Duration) {
        match input {
            Input::Connected { pad, name } => {
                self.forget(pad);
                self.pads.insert(pad, Pad { name, ..Default::default() });
            }
            Input::Disconnected { pad } => self.forget(pad),
            Input::Button { pad, button, down } => {
                let Some(p) = self.pads.get_mut(&pad) else { return };
                if matches!(button, Button::Up | Button::Down | Button::Left | Button::Right) {
                    p.dpad.input(button, down, now);
                    self.dpad(pad, now);
                } else {
                    self.button(pad, button, down, now);
                }
            }
            Input::Axis { pad, axis, value } => {
                let Some(p) = self.pads.get_mut(&pad) else { return };
                let value = if value.is_finite() { value.clamp(-1.0, 1.0) } else { 0.0 };
                match axis {
                    Axis::LeftX => p.left.0 = value,
                    Axis::LeftY => p.left.1 = value,
                    Axis::RightX => p.right.0 = value,
                    Axis::RightY => p.right.1 = value,
                    Axis::LeftTrigger => {
                        if let Some(down) = p.left_trigger.input(value) {
                            self.button(pad, Button::LeftTrigger, down, now);
                        }
                    }
                    Axis::RightTrigger => {
                        if let Some(down) = p.right_trigger.input(value) {
                            self.button(pad, Button::RightTrigger, down, now);
                        }
                    }
                }
            }
        }
    }

    fn forget(&mut self, pad: PadId) {
        if self.typing.as_ref().is_some_and(|t| t.0 == pad) {
            self.stop_typing();
        }
        if let Some(p) = self.pads.remove(&pad) {
            for b in p.down.into_iter().chain(p.dpad.told()) {
                self.let_go(pad, b);
            }
        }
    }

    fn dpad(&mut self, pad: PadId, now: Duration) {
        let Some(p) = self.pads.get_mut(&pad) else { return };
        for (button, down) in p.dpad.turn(now) {
            self.button(pad, button, down, now);
        }
    }

    fn button(&mut self, pad: PadId, button: Button, down: bool, now: Duration) {
        let Some(p) = self.pads.get_mut(&pad) else { return };
        let changed = if down { p.down.insert(button) } else { p.down.remove(&button) };
        if !changed {
            return;
        }
        if down && self.listening {
            // Letting go of it does nothing either.
            p.spent.insert(button);
            (self.listening, self.heard) = (false, Some(button));
            return;
        }
        if down && p.down.contains(&Button::Back) && p.down.contains(&Button::Start) && matches!(button, Button::Back | Button::Start) {
            p.spent.extend([Button::Back, Button::Start]);
            return self.pause(!self.paused, Some(pad));
        }
        let spent = !down && p.spent.remove(&button);
        let hands = self.settings.buttons.hands();
        if hands.pauses() == Some(button) {
            // Capitals, while typing, and holding it locks them.
            p.pausing = (down && self.typing.as_ref().is_none_or(|t| t.0 != pad)).then_some(now);
        }
        if !down {
            self.let_go(pad, button);
        }
        if self.paused || spent {
            return;
        }
        if let Some((by, keys)) = &mut self.typing
            && *by == pad
        {
            let way = match button {
                Button::Left => Some(Way::Left),
                Button::Right => Some(Way::Right),
                Button::Up => Some(Way::Up),
                Button::Down => Some(Way::Down),
                _ => None,
            };
            let action = self.settings.buttons.get(button);
            let one = if hands == Hands::Both { None } else { hands.as_left(button).filter(|b| !b.is_paddle()) };
            if let Some(button_there) = one {
                match button_there {
                    Button::LeftTrigger if down => keys.press(&mut self.out),
                    Button::LeftShoulder if down => keys.space(&mut self.out),
                    Button::Up if down => keys.along(false),
                    Button::Down if down => keys.along(true),
                    Button::Left if down => self.erase(pad, button, now),
                    Button::Right if down => keys.enter(&mut self.out),
                    Button::Back => keys.shift(down, now),
                    Button::LeftStick if down && action == Action::Keyboard => self.stop_typing(),
                    _ => {}
                }
                return;
            }
            // The other half, resting on something.
            if hands != Hands::Both && !button.is_paddle() {
                return;
            }
            match button {
                _ if way.is_some() => way.into_iter().for_each(|w| keys.dpad(w, down, now)),
                Button::South if down => keys.press(&mut self.out),
                Button::North if down => keys.space(&mut self.out),
                Button::West if down => self.erase(pad, button, now),
                Button::East if down => {
                    if !keys.back() {
                        self.stop_typing();
                    }
                }
                Button::LeftShoulder if down => keys.along(false),
                Button::RightShoulder if down => keys.along(true),
                Button::LeftTrigger if down => keys.jump(NUMBERS),
                Button::RightTrigger if down => keys.jump(SYMBOLS),
                Button::RightStick => keys.shift(down, now),
                Button::LeftStick if down && action == Action::Keyboard => self.stop_typing(),
                Button::Start if !down => keys.enter(&mut self.out),
                Button::Back if !down => self.out.push(Out::Tap(Tap::Escape)),
                // What they were chosen for, as near as typing has. So a thumb
                // can stay on the stick.
                _ if button.is_paddle() => match action {
                    Action::Click if down => keys.press(&mut self.out),
                    Action::RightClick if down => keys.space(&mut self.out),
                    Action::Enter if down => keys.enter(&mut self.out),
                    Action::Delete if down => self.erase(pad, button, now),
                    Action::Keyboard if down => self.stop_typing(),
                    Action::Up => keys.dpad(Way::Up, down, now),
                    Action::Down => keys.dpad(Way::Down, down, now),
                    Action::Left => keys.dpad(Way::Left, down, now),
                    Action::Right => keys.dpad(Way::Right, down, now),
                    _ => {}
                },
                _ => {}
            }
        } else {
            self.usual(pad, button, down, now);
        }
    }

    fn start_typing(&mut self, pad: PadId) {
        // Not another's, who is in the middle of a word.
        if self.typing.is_none() {
            self.release_all();
            self.typing = Some((pad, Keys::default()));
            // Pressing a stick pushes it a little too.
            if let Some(p) = self.pads.get_mut(&pad) {
                p.resting = true;
                p.pausing = None;
            }
        }
    }

    fn erase(&mut self, pad: PadId, button: Button, now: Duration) {
        if let Some((_, keys)) = &mut self.typing {
            keys.deleted();
            self.hold(Hold::Backspace, pad, button, now);
        }
    }

    /// A mouse on the keyboard, which types as whoever opened it.
    pub fn clicked(&mut self, click: Click, now: Duration) {
        if click == Click::Delete(false) {
            return self.let_go(MOUSE, Button::West);
        }
        let Some((_, keys)) = &mut self.typing else { return };
        match click {
            Click::Key(row, column) => {
                keys.to(row, column);
                keys.press(&mut self.out);
            }
            Click::Word(n) => {
                if keys.choose(n) {
                    keys.press(&mut self.out);
                }
            }
            Click::Press => keys.press(&mut self.out),
            Click::Space => keys.space(&mut self.out),
            Click::Enter => keys.enter(&mut self.out),
            Click::Delete(_) => self.erase(MOUSE, Button::West, now),
            Click::Capitals(down) => {
                self.capitals_clicked = down;
                keys.shift(down, now);
            }
            Click::Along(on) => keys.along(on),
            Click::Jump(row) => keys.jump(row),
            Click::Back => {
                if !keys.back() {
                    self.stop_typing();
                }
            }
            Click::Close => self.stop_typing(),
        }
    }

    /// Lets go of whatever a mouse was holding down on the keyboard.
    pub fn click_ended(&mut self, now: Duration) {
        for what in [Click::Delete(false), Click::Capitals(false)] {
            self.clicked(what, now);
        }
    }

    /// Whether a mouse is holding something down on the keyboard.
    pub fn click_held(&self) -> bool {
        self.capitals_clicked || self.held.values().any(|by| by.contains(&(MOUSE, Button::West)))
    }

    fn hold(&mut self, what: Hold, pad: PadId, button: Button, now: Duration) {
        let by = self.held.entry(what).or_default();
        let first = by.is_empty();
        by.insert((pad, button));
        if first {
            self.out.push(Out::Hold { what, down: true });
        }
        if what.repeats() {
            self.repeat = Some((what, now + self.settings.repeat_after));
        }
    }

    /// What a button does when it isn't typing.
    fn usual(&mut self, pad: PadId, button: Button, down: bool, now: Duration) {
        // Each is half of pausing, so they wait to be let go.
        let waits = matches!(button, Button::Back | Button::Start);
        if down == waits {
            return;
        }
        match self.settings.buttons.get(button).does() {
            Does::Hold(what) => {
                self.hold(what, pad, button, now);
                if waits {
                    self.let_go(pad, button);
                }
            }
            Does::Tap(t) => self.out.push(Out::Tap(t)),
            Does::Keyboard => self.start_typing(pad),
            Does::Quiet => {}
        }
    }

    fn let_go(&mut self, pad: PadId, button: Button) {
        // By what it holds, since that depends on whether it was typing.
        let Some((&what, by)) = self.held.iter_mut().find(|(_, by)| by.contains(&(pad, button))) else { return };
        by.remove(&(pad, button));
        if by.is_empty() {
            self.held.remove(&what);
            if self.repeat.is_some_and(|r| r.0 == what) {
                self.repeat = None;
            }
            self.out.push(Out::Hold { what, down: false });
        }
    }

    /// Moves on to `now`: the pointer, scrolling and key repeats.
    pub fn tick(&mut self, now: Duration) {
        // A long gap (the computer slept) must not become a long jump.
        let dt = now.saturating_sub(self.last).min(Duration::from_millis(50)).as_secs_f32();
        self.last = now;
        for pad in self.pads.keys().copied().collect::<Vec<_>>() {
            self.dpad(pad, now);
        }
        for (id, p) in &mut self.pads {
            if let (Some(since), Some(button)) = (p.pausing, self.settings.buttons.hands().pauses())
                && now.saturating_sub(since) >= TO_PAUSE
            {
                p.pausing = None;
                p.spent.insert(button);
                let id = *id;
                self.pause(!self.paused, Some(id));
                break;
            }
        }
        if self.paused {
            self.scrolling = None;
            return;
        }
        if let Some((what, at)) = self.repeat
            && now >= at
        {
            self.out.push(Out::Repeat(what));
            if what == Hold::Backspace
                && let Some((_, keys)) = &mut self.typing
            {
                keys.deleted();
            }
            self.repeat = Some((what, now + self.settings.repeat_every));
        }
        let s = &self.settings;
        let hands = s.buttons.hands();
        for p in self.pads.values_mut() {
            p.resting &= p.left.0.hypot(p.left.1).max(p.right.0.hypot(p.right.1)) > s.dead_zone;
        }
        if let Some((pad, keys)) = &mut self.typing
            && let Some(p) = self.pads.get_mut(pad)
        {
            keys.shift.tick(now);
            keys.aim(if p.resting { (0.0, 0.0) } else { p.points(hands) }, s.dead_zone, now);
            let holding = hands == Hands::Both && p.down.contains(&Button::Back) && !p.down.contains(&Button::Start);
            keys.holding(holding, now);
            let (x, y) = p.right;
            let far = x.hypot(y);
            if holding {
                p.settling = true;
                if far < 0.35 {
                    p.shoved = false;
                } else if far > 0.6 && !p.shoved {
                    p.shoved = true;
                    // So that letting go isn't Escape.
                    p.spent.insert(Button::Back);
                    // Eight ways, each as wide.
                    let way = |v: f32| if v.abs() > far * 0.383 { v.signum() as i8 } else { 0 };
                    self.shoves.push((way(x), way(y)));
                }
            }
        }
        for p in self.pads.values_mut() {
            p.settling &= p.down.contains(&Button::Back) || p.right.0.hypot(p.right.1) > s.dead_zone;
        }
        let typing = self.typing.as_ref().map(|t| t.0);
        let slowed = |p: &Pad| {
            let by = p.down.iter().filter(|b| s.buttons.get(**b) == Action::Slow).map(|b| if matches!(b, Button::LeftTrigger | Button::RightTrigger) { 0.0 } else { 1.0 });
            let pulled = [(Button::LeftTrigger, &p.left_trigger), (Button::RightTrigger, &p.right_trigger)].into_iter().filter(|(b, _)| s.buttons.get(*b) == Action::Slow).map(|(_, t)| t.amount());
            by.chain(pulled).fold(0.0, f32::max)
        };
        // With several controllers, the stick pushed furthest is the one meant.
        let most = |of: &dyn Fn(PadId, &Pad) -> (f32, f32)| {
            self.pads.iter().map(|(id, p)| (tilt(of(*id, p), s.dead_zone), slowed(p))).fold(((0.0, 0.0, 0.0), 0.0), |a, b| if b.0.2 > a.0.2 { b } else { a })
        };
        let ((x, y, t), slow) = most(&|id, p| if p.resting || typing == Some(id) { (0.0, 0.0) } else { p.points(hands) });
        let ((sx, sy, st), _) = most(&|_, p| if p.resting || p.settling || hands != Hands::Both { (0.0, 0.0) } else { p.right });
        if t > 0.0 {
            // Fine near the middle, quick at the edge, quicker if it stays there.
            let since = if t > 0.95 && slow == 0.0 { Some(*self.all_the_way.get_or_insert(now)) } else { None };
            self.all_the_way = since;
            let ramp = since.map_or(0.0, |at| ((now - at).as_secs_f32() - 0.25).clamp(0.0, 0.5) / 0.5);
            let v = s.pointer_speed * t * t * (1.0 + (s.boost - 1.0) * ramp) * (1.0 - (1.0 - s.precise) * slow);
            self.out.push(Out::Move { dx: x * v * dt, dy: y * v * dt });
        } else {
            self.all_the_way = None;
        }
        if st > 0.0 {
            // A thumb pushing up is never quite straight.
            let (sx, sy) = if sx.abs() < sy.abs() * 0.5 { (0.0, sy) } else if sy.abs() < sx.abs() * 0.5 { (sx, 0.0) } else { (sx, sy) };
            let v = s.scroll_speed * st * st;
            self.out.push(Out::Scroll { dx: sx * v * dt, dy: sy * v * dt });
        }
        // While typing, only the back buttons still scroll.
        let scrolls = |a: Action| self.pads.iter().any(|(id, p)| p.down.iter().any(|b| s.buttons.get(*b) == a && !p.spent.contains(b) && (typing != Some(*id) || b.is_paddle())));
        let way = f32::from(scrolls(Action::ScrollDown)) - f32::from(scrolls(Action::ScrollUp));
        if way == 0.0 {
            self.scrolling = None;
        } else {
            // A tap moves a little, and holding gets quicker.
            let since = *self.scrolling.get_or_insert(now);
            let v = s.scroll_speed * (0.25 + 0.5 * (now.saturating_sub(since).as_secs_f32() / 1.5).min(1.0));
            self.out.push(Out::Scroll { dx: 0.0, dy: way * v * dt });
        }
    }
}

#[cfg(test)]
mod tests;
