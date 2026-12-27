//! What each button has been chosen to do.

use std::collections::BTreeMap;

use crate::{Button, Hold, Tap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Click,
    RightClick,
    MiddleClick,
    Enter,
    Escape,
    Delete,
    Back,
    Forward,
    /// The Start menu, or Spotlight.
    Launcher,
    /// Opens the keyboard, or closes it.
    Keyboard,
    /// Slows the pointer while it's held.
    Slow,
    /// For as long as it's held.
    ScrollUp,
    ScrollDown,
    Up,
    Down,
    Left,
    Right,
    Nothing,
}

/// Which hands hold the controller. With one, everything is on that half, and
/// the other half does nothing until it's chosen to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hands {
    #[default]
    Both,
    Left,
    Right,
}

impl Hands {
    /// With the names they're saved by, which mustn't change.
    pub const ALL: [(Hands, &'static str); 3] = [(Hands::Both, "both"), (Hands::Left, "left"), (Hands::Right, "right")];

    /// Whether a button is within reach.
    pub fn reach(self, button: Button) -> bool {
        use Button::*;
        match self {
            Hands::Both => true,
            Hands::Left => matches!(button, LeftTrigger | LeftShoulder | LeftStick | Up | Down | Left | Right | Back | UpperLeftPaddle | LowerLeftPaddle),
            Hands::Right => matches!(button, RightTrigger | RightShoulder | RightStick | North | South | West | East | Start | UpperRightPaddle | LowerRightPaddle),
        }
    }

    /// With one hand, held to pause and to resume.
    pub fn pauses(self) -> Option<Button> {
        match self {
            Hands::Both => None,
            Hands::Left => Some(Button::Back),
            Hands::Right => Some(Button::Start),
        }
    }

    /// The left hand's button in the same place as the right's, so that the two
    /// layouts are one.
    pub(crate) fn as_left(self, button: Button) -> Option<Button> {
        use Button::*;
        if !self.reach(button) {
            return None;
        }
        Some(match button {
            RightTrigger => LeftTrigger,
            RightShoulder => LeftShoulder,
            RightStick => LeftStick,
            North => Up,
            South => Down,
            West => Left,
            East => Right,
            Start => Back,
            UpperRightPaddle => UpperLeftPaddle,
            LowerRightPaddle => LowerLeftPaddle,
            b => b,
        })
    }

    fn usual(self, button: Button) -> Action {
        if self == Hands::Both {
            return BUTTONS.iter().find(|b| b.0 == button).map_or(Action::Nothing, |b| b.2);
        }
        match self.as_left(button) {
            Some(Button::LeftTrigger | Button::UpperLeftPaddle) => Action::Click,
            Some(Button::LeftShoulder) => Action::RightClick,
            // Two ways, since pressing the stick is a challenge for some.
            Some(Button::LeftStick | Button::LowerLeftPaddle) => Action::Keyboard,
            Some(Button::Up) => Action::ScrollUp,
            Some(Button::Down) => Action::ScrollDown,
            Some(Button::Left) => Action::Back,
            Some(Button::Right) => Action::Enter,
            Some(Button::Back) => Action::Escape,
            _ => Action::Nothing,
        }
    }
}

/// How an action behaves.
pub(crate) enum Does {
    /// For as long as the button is down.
    Hold(Hold),
    Tap(Tap),
    Keyboard,
    /// Nothing to send. Slowing and scrolling are looked up as time passes.
    Quiet,
}

impl Action {
    /// With the names they're saved by, which mustn't change.
    pub const ALL: [(Action, &'static str); 18] = [
        (Action::Click, "click"),
        (Action::RightClick, "right-click"),
        (Action::MiddleClick, "middle-click"),
        (Action::Enter, "enter"),
        (Action::Escape, "escape"),
        (Action::Delete, "delete"),
        (Action::Back, "back"),
        (Action::Forward, "forward"),
        (Action::Launcher, "launcher"),
        (Action::Keyboard, "keyboard"),
        (Action::Slow, "slow"),
        (Action::Nothing, "nothing"),
        (Action::Up, "up"),
        (Action::Down, "down"),
        (Action::Left, "left"),
        (Action::Right, "right"),
        (Action::ScrollUp, "scroll-up"),
        (Action::ScrollDown, "scroll-down"),
    ];

    pub(crate) fn does(self) -> Does {
        match self {
            Action::Click => Does::Hold(Hold::LeftClick),
            Action::RightClick => Does::Hold(Hold::RightClick),
            Action::MiddleClick => Does::Hold(Hold::MiddleClick),
            Action::Enter => Does::Hold(Hold::Enter),
            Action::Delete => Does::Hold(Hold::Backspace),
            Action::Up => Does::Hold(Hold::Up),
            Action::Down => Does::Hold(Hold::Down),
            Action::Left => Does::Hold(Hold::Left),
            Action::Right => Does::Hold(Hold::Right),
            Action::Escape => Does::Tap(Tap::Escape),
            Action::Back => Does::Tap(Tap::Back),
            Action::Forward => Does::Tap(Tap::Forward),
            Action::Launcher => Does::Tap(Tap::Launcher),
            Action::Keyboard => Does::Keyboard,
            Action::Slow | Action::ScrollUp | Action::ScrollDown | Action::Nothing => Does::Quiet,
        }
    }
}

/// Those that can be changed, with the names they're saved by, which mustn't
/// change, and what each does to start with.
const BUTTONS: [(Button, &str, Action); 20] = [
    (Button::South, "south", Action::Click),
    (Button::East, "east", Action::RightClick),
    (Button::West, "west", Action::Enter),
    (Button::North, "north", Action::Nothing),
    (Button::LeftShoulder, "left-shoulder", Action::Back),
    (Button::RightShoulder, "right-shoulder", Action::Forward),
    (Button::LeftTrigger, "left-trigger", Action::Slow),
    (Button::RightTrigger, "right-trigger", Action::Click),
    (Button::LeftStick, "left-stick", Action::Keyboard),
    (Button::RightStick, "right-stick", Action::MiddleClick),
    (Button::Back, "view", Action::Escape),
    (Button::Start, "menu", Action::Launcher),
    (Button::Up, "up", Action::Up),
    (Button::Down, "down", Action::Down),
    (Button::Left, "left", Action::Left),
    (Button::Right, "right", Action::Right),
    (Button::UpperLeftPaddle, "upper-left-paddle", Action::Click),
    (Button::UpperRightPaddle, "upper-right-paddle", Action::RightClick),
    (Button::LowerLeftPaddle, "lower-left-paddle", Action::Keyboard),
    (Button::LowerRightPaddle, "lower-right-paddle", Action::Enter),
];

impl Button {
    /// The name it's saved by.
    pub fn name(self) -> &'static str {
        BUTTONS.iter().find(|b| b.0 == self).map_or("", |b| b.1)
    }

    pub fn named(name: &str) -> Option<Button> {
        BUTTONS.iter().find(|b| b.1 == name).map(|b| b.0)
    }

    /// On the back, where only some controllers have any.
    pub fn is_paddle(self) -> bool {
        matches!(self, Button::UpperLeftPaddle | Button::UpperRightPaddle | Button::LowerLeftPaddle | Button::LowerRightPaddle)
    }
}

/// Something within reach on every controller always clicks, or there'd be no way to put it
/// right without a mouse.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Buttons {
    hands: Hands,
    changed: BTreeMap<Button, Action>,
}

impl Buttons {
    pub fn hands(&self) -> Hands {
        self.hands
    }

    pub fn get(&self, button: Button) -> Action {
        self.changed.get(&button).copied().unwrap_or_else(|| self.hands.usual(button))
    }

    /// Whether it could be: the last one that clicks has to stay.
    pub fn set(&mut self, button: Button, action: Action) -> bool {
        if !BUTTONS.iter().any(|b| b.0 == button) {
            return false;
        }
        let was = self.clone();
        if action == self.hands.usual(button) {
            self.changed.remove(&button);
        } else {
            self.changed.insert(button, action);
        }
        let clicks = self.clicks();
        if !clicks {
            *self = was;
        }
        clicks
    }

    fn clicks(&self) -> bool {
        BUTTONS.iter().any(|b| !b.0.is_paddle() && self.hands.reach(b.0) && self.get(b.0) == Action::Click)
    }

    /// Only what's been changed.
    pub fn saved(&self) -> BTreeMap<String, String> {
        let name = |a: Action| Action::ALL.iter().find(|x| x.0 == a).map(|x| x.1.to_string());
        BUTTONS.iter().filter_map(|b| Some((b.1.to_string(), name(*self.changed.get(&b.0)?)?))).collect()
    }

    /// Leaves out what it doesn't know.
    pub fn from_saved(hands: Hands, saved: &BTreeMap<String, String>) -> Self {
        let all = saved.iter().filter_map(|(button, action)| {
            let button = BUTTONS.iter().find(|b| b.1 == button)?.0;
            Some((button, Action::ALL.iter().find(|a| a.1 == action)?.0))
        });
        // Together, since the click may have moved from one to another.
        let mut buttons = Self { hands, changed: all.filter(|(b, a)| *a != hands.usual(*b)).collect() };
        if !buttons.clicks() {
            buttons.changed.remove(&match hands {
                Hands::Both => Button::South,
                Hands::Left => Button::LeftTrigger,
                Hands::Right => Button::RightTrigger,
            });
        }
        buttons
    }
}
