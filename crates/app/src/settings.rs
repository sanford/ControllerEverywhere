//! The settings window: a second copy of this program, there only while open.
//!
//! Every change is saved as it's made, and the running app picks it up.

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use ce_core::{Action, Button as Pad, Hands};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Theme};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::badge::badges;
use crate::jump::Jumps;
use crate::store::{self, Chosen, DEAD_ZONE, PRECISE, Range, SPEED};

gpui_kit::actions!(settings, [Close, NextTab, LastTab, Leave]);

/// What the window says to the app: to tell it of the next button pressed, and
/// not to after all.
pub const LISTEN: &str = "listen";
const NEVER_MIND: &str = "never mind";
/// The app's own word to the window. Anything else it says is a button's name.
const FRONT: &str = "front";

type Said = std::sync::Arc<dyn Fn(Option<&str>) + Send + Sync>;

/// The app's side: opens the window, or brings the open one to the front.
pub struct Opener(&'static str, Option<Child>, Said);

impl Opener {
    /// `window` is the argument that has this program be that window. `said` is
    /// given each line it says, and `None` when it has gone.
    pub fn new(window: &'static str, said: impl Fn(Option<&str>) + Send + Sync + 'static) -> Self {
        Self(window, None, std::sync::Arc::new(said))
    }

    /// Says something to the window, if it's open.
    pub fn tell(&mut self, line: &str) -> bool {
        self.1.as_mut().and_then(|c| c.stdin.as_mut()).is_some_and(|i| writeln!(i, "{line}").is_ok())
    }

    pub fn is_open(&mut self) -> bool {
        self.1.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }

    pub fn open(&mut self) {
        if let Some(c) = &mut self.1
            && matches!(c.try_wait(), Ok(None))
        {
            ce_platform::let_front(c.id());
            if self.tell(FRONT) {
                return;
            }
        }
        let child = std::env::current_exe().and_then(|exe| Command::new(exe).arg(self.0).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn());
        match child {
            Ok(mut c) => {
                ce_platform::let_front(c.id());
                if let Some(out) = c.stdout.take() {
                    let said = self.2.clone();
                    std::thread::spawn(move || {
                        std::io::BufReader::new(out).lines().map_while(Result::ok).for_each(|line| said(Some(&line)));
                        said(None);
                    });
                }
                self.1 = Some(c);
            }
            Err(e) => eprintln!("{} didn't open: {e}", self.0),
        }
    }
}

/// How long there is to press a button.
const TO_PRESS: std::time::Duration = std::time::Duration::from_secs(10);

/// The window's side. With no app to hear it, nothing comes of it.
fn say(line: &str) {
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{line}").and_then(|_| out.flush());
}

/// The icon's coral, a little darker so that white reads well on it.
const DEEP: u32 = 0xE04E2C;

/// Easy to hit with a stick.
pub const BIG: Pixels = px(44.0);
/// Every tab fits without scrolling.
pub const SIZE: (f32, f32) = (1000.0, 780.0);

struct Row {
    name: &'static str,
    hint: &'static str,
    range: Range,
    get: fn(&mut Chosen) -> &mut f32,
}

const ROWS: [Row; 4] = [
    Row { name: "Pointer speed", hint: "How fast the stick moves the pointer", range: SPEED, get: |c| &mut c.pointer },
    Row { name: "Scroll speed", hint: "How fast pages move", range: SPEED, get: |c| &mut c.scroll },
    Row { name: "Slow speed", hint: "How fast the pointer goes when you slow it", range: PRECISE, get: |c| &mut c.precise },
    Row { name: "Stick dead zone", hint: "Raise it if the pointer drifts, or your hands shake", range: DEAD_ZONE, get: |c| &mut c.dead_zone },
];

/// In the order they're listed, by their names on an Xbox controller.
const BUTTONS: [(Pad, &str); 12] = [
    (Pad::South, "A"),
    (Pad::East, "B"),
    (Pad::West, "X"),
    (Pad::North, "Y"),
    (Pad::LeftShoulder, "LB"),
    (Pad::RightShoulder, "RB"),
    (Pad::LeftTrigger, "Left trigger"),
    (Pad::RightTrigger, "Right trigger"),
    (Pad::LeftStick, "Press left stick"),
    (Pad::RightStick, "Press right stick"),
    (Pad::Back, "View"),
    (Pad::Start, "Menu"),
];
const DPAD: [(Pad, &str); 4] = [(Pad::Up, "D-pad up"), (Pad::Down, "D-pad down"), (Pad::Left, "D-pad left"), (Pad::Right, "D-pad right")];
const PADDLES: [(Pad, &str); 4] = [(Pad::UpperLeftPaddle, "Upper left"), (Pad::UpperRightPaddle, "Upper right"), (Pad::LowerLeftPaddle, "Lower left"), (Pad::LowerRightPaddle, "Lower right")];

fn name(button: Pad) -> &'static str {
    BUTTONS.iter().chain(&DPAD).chain(&PADDLES).find(|b| b.0 == button).map_or("", |b| b.1)
}

fn says(action: Action) -> &'static str {
    match action {
        Action::Click => "Click",
        Action::RightClick => "Right-click",
        Action::MiddleClick => "Middle-click",
        Action::Enter => "Enter",
        Action::Escape => "Escape",
        Action::Delete => "Delete",
        Action::Back => "Go back",
        Action::Forward => "Go forward",
        Action::Launcher if cfg!(target_os = "macos") => "Spotlight",
        Action::Launcher => "Start menu",
        Action::Keyboard => "Open the keyboard",
        Action::Slow => "Slow the pointer",
        Action::ScrollUp => "Scroll up",
        Action::ScrollDown => "Scroll down",
        Action::Up => "Arrow up",
        Action::Down => "Arrow down",
        Action::Left => "Arrow left",
        Action::Right => "Arrow right",
        Action::Nothing => "Nothing",
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    General,
    Buttons,
    Pointer,
    Typing,
}

const TABS: [(Tab, &str); 4] = [(Tab::General, "General"), (Tab::Buttons, "Buttons"), (Tab::Pointer, "Pointer"), (Tab::Typing, "Typing")];

/// What's in place of the list of buttons.
#[derive(Clone, Copy, PartialEq)]
pub enum Changing {
    Dpad,
    One(Pad),
    /// Whichever is pressed next on the controller.
    Pressing,
}

pub struct SettingsWindow {
    path: PathBuf,
    pub chosen: Chosen,
    sliders: Vec<Entity<SliderState>>,
    problem: Option<String>,
    pub tab: Tab,
    pub changing: Option<Changing>,
    /// Why a button stayed as it was.
    kept: Option<String>,
    /// For a button to be pressed.
    waiting: Option<Task<()>>,
    /// `None` where it can't be offered.
    pub at_login: Option<bool>,
    jumps: Jumps,
    /// For light and dark.
    logos: [std::sync::Arc<Image>; 2],
    focus: FocusHandle,
    _heard: Vec<Subscription>,
}

impl SettingsWindow {
    pub fn new(path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut chosen = Chosen::load(&path);
        let sliders: Vec<_> = ROWS
            .iter()
            .map(|r| {
                let v = (r.get)(&mut chosen).clamp(r.range.0, r.range.1);
                cx.new(|_| SliderState::new().min(r.range.0).max(r.range.1).step(r.range.2).default_value(v))
            })
            .collect();
        let heard: Vec<_> = (sliders.iter().enumerate())
            .map(|(i, s)| {
                cx.subscribe(s, move |me: &mut Self, _, e: &SliderEvent, cx| {
                    if let SliderEvent::Change(v) = e {
                        me.choose(i, v.end(), cx);
                    }
                })
            })
            .collect();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let logo = |svg: &[u8]| std::sync::Arc::new(Image::from_bytes(ImageFormat::Svg, svg.to_vec()));
        let logos = [logo(include_bytes!("../../../assets/logo/light.svg")), logo(include_bytes!("../../../assets/logo/dark.svg"))];
        Self { path, chosen, sliders, problem: None, tab: Tab::General, changing: None, kept: None, waiting: None, at_login: ce_platform::starts_at_login(), jumps: Jumps::default(), logos, focus, _heard: heard }
    }

    fn choose(&mut self, row: usize, to: f32, cx: &mut Context<Self>) {
        *(ROWS[row].get)(&mut self.chosen) = to;
        self.save(cx);
    }

    fn start_at_login(&mut self, on: bool, cx: &mut Context<Self>) {
        self.problem = ce_platform::start_at_login(on).err().map(|e| format!("Starting when you sign in: {e}"));
        self.at_login = ce_platform::starts_at_login();
        cx.notify();
    }

    fn update(&mut self, on: bool, cx: &mut Context<Self>) {
        self.chosen.updates = on;
        self.save(cx);
    }

    fn suggest(&mut self, on: bool, cx: &mut Context<Self>) {
        self.chosen.suggest = on;
        self.save(cx);
    }

    fn games(&mut self, on: bool, cx: &mut Context<Self>) {
        self.chosen.games = on;
        self.save(cx);
    }

    fn change(&mut self, to: Option<Changing>, cx: &mut Context<Self>) {
        let pressing = Some(Changing::Pressing);
        if (self.changing == pressing) != (to == pressing) {
            say(if to == pressing { LISTEN } else { NEVER_MIND });
        }
        (self.changing, self.kept) = (to, None);
        self.jumps.forget();
        cx.notify();
    }

    fn turn(&mut self, by: usize, cx: &mut Context<Self>) {
        let at = TABS.iter().position(|t| t.0 == self.tab).unwrap_or(0);
        self.tab = TABS[(at + by) % TABS.len()].0;
        self.change(None, cx);
    }

    /// How to get around in here with a controller.
    fn hints(&self, cx: &mut Context<Self>) -> Div {
        let buttons = self.chosen.buttons();
        let hands = buttons.hands();
        let on = |action| BUTTONS.iter().chain(&DPAD).find(|b| hands.reach(b.0) && buttons.get(b.0) == action).map(|b| b.1);
        let arrows = [Action::Up, Action::Down].into_iter().all(|a| on(a).is_some());
        let move_by = if arrows { "D-pad" } else if hands == Hands::Right { "Right stick" } else { "Left stick" };
        let hint = |names: Vec<&'static str>, does: &'static str| {
            let names = div().min_w(px(96.0)).flex_none().flex().items_center().gap_2().children(names.into_iter().map(|n| badges(1.1, n)));
            div().flex().items_center().gap_2().child(names).child(div().whitespace_nowrap().child(does))
        };
        div()
            .mt_auto()
            .pl_4()
            .pb_2()
            .flex()
            .flex_col()
            .gap_3()
            .text_color(cx.theme().muted_foreground)
            .child(div().text_color(cx.theme().foreground).font_weight(FontWeight::BOLD).child("Navigate Settings"))
            .child(hint(vec![move_by], "Move"))
            .children(on(Action::Click).map(|b| hint(vec![b], "Choose")))
            .children(on(Action::RightClick).filter(|_| self.changing.is_some()).map(|b| hint(vec![b], "Back")))
            .children(Some(self.turning()).filter(|t| !t.is_empty()).map(|t| hint(t, "Switch Tabs")))
    }

    /// The buttons that go through the tabs: whichever go back and forward
    /// elsewhere, since they send this window the same keys.
    fn turning(&self) -> Vec<&'static str> {
        let buttons = self.chosen.buttons();
        let on = |action| BUTTONS.iter().chain(&DPAD).chain(&PADDLES).find(|b| buttons.hands().reach(b.0) && buttons.get(b.0) == action).map(|b| b.1);
        [Action::Back, Action::Forward].into_iter().filter_map(on).collect()
    }

    fn assign(&mut self, button: Pad, action: Action, cx: &mut Context<Self>) {
        let mut buttons = self.chosen.buttons();
        if !buttons.set(button, action) {
            self.kept = Some(format!("Nothing else clicks yet, so {} stays as it is. Choose another button to click first.", name(button)));
            return cx.notify();
        }
        self.chosen.set_buttons(&buttons);
        self.change(self.above(button), cx);
        self.save(cx);
    }

    /// Waits for a button to be pressed on the controller, and goes to it.
    fn press(&mut self, cx: &mut Context<Self>) {
        self.change(Some(Changing::Pressing), cx);
        self.waiting = Some(cx.spawn(async move |me, cx| {
            cx.background_executor().timer(TO_PRESS).await;
            let _ = me.update(cx, |me, cx| {
                if me.changing == Some(Changing::Pressing) {
                    me.change(None, cx);
                    me.kept = Some("No button was pressed.".into());
                }
            });
        }));
    }

    /// The app has said something: a button's name, once one is pressed.
    pub fn heard(&mut self, line: &str, cx: &mut Context<Self>) {
        let Some(button) = Pad::named(line).filter(|_| self.changing == Some(Changing::Pressing)) else { return };
        if self.chosen.buttons().hands().reach(button) {
            return self.change(Some(Changing::One(button)), cx);
        }
        self.change(None, cx);
        self.kept = Some(format!("{} is on the other half, which does nothing while you use one hand.", name(button)));
    }

    /// Back up a page, if this one is about a button.
    fn leave(&mut self, cx: &mut Context<Self>) {
        match self.changing {
            Some(Changing::One(button)) => self.change(self.above(button), cx),
            Some(Changing::Dpad | Changing::Pressing) => self.change(None, cx),
            None => {}
        }
    }

    /// Where a button's choices go back to.
    fn above(&self, button: Pad) -> Option<Changing> {
        (self.chosen.buttons().hands() == Hands::Both && DPAD.iter().any(|d| d.0 == button)).then_some(Changing::Dpad)
    }

    fn hold(&mut self, hands: Hands, cx: &mut Context<Self>) {
        self.chosen.set_hands(hands);
        self.change(None, cx);
        self.save(cx);
    }

    /// One line of a list. Pressed, it goes `to` somewhere. If it only says
    /// something, it's closer to its neighbors, quieter and has no line under it.
    fn line(&self, label: &'static str, does: &'static str, to: Option<Changing>, cx: &mut Context<Self>) -> AnyElement {
        let quiet = cx.theme().muted_foreground;
        let inside = div()
            .w_full()
            .flex()
            .items_center()
            .gap_2()
            .text_base()
            .child(badges(1.1, label).w(px(150.0)).flex_none())
            .child(div().flex_1().font_weight(FontWeight::NORMAL).when(to.is_none(), |d| d.text_color(quiet)).child(does))
            .children(to.map(|_| div().text_color(quiet).text_xl().child("›")));
        let line = div().w_full();
        match to {
            Some(to) => {
                let back = if matches!(to, Changing::One(b) if b.is_paddle()) { " back button" } else { "" };
                line.border_b_1().border_color(cx.theme().border).child(self.jumps.to(Button::new(label).ghost().w_full().h(BIG).px_2().accessibility_label(format!("{label}{back}: {does}. Change")).child(inside).on_click(cx.listener(move |me, _, _, cx| me.change(Some(to), cx)))))
            }
            None => line.child(inside.h(px(38.0)).px_2()),
        }
        .into_any_element()
    }

    /// Every button, or the choices for one.
    fn buttons(&self, cx: &mut Context<Self>) -> Div {
        let chosen = self.chosen.buttons();
        let quiet = cx.theme().muted_foreground;
        let one = |me: &Self, (button, label): (Pad, &'static str), cx: &mut Context<Self>| me.line(label, says(chosen.get(button)), Some(Changing::One(button)), cx);
        let with = BUTTONS.iter().chain(&DPAD).find(|b| chosen.hands().reach(b.0) && chosen.get(b.0) == Action::RightClick).map(|b| b.1);
        let back = |to: Option<Changing>, cx: &mut Context<Self>| {
            let says = if to.is_some() { "D-pad" } else { "All Buttons" };
            let inside = div().flex().items_center().gap_2().child(div().text_xl().pb_1().child("‹")).child(says).children(with.map(|b| badges(1.0, b).pl_1()));
            div().flex().child(self.jumps.to(Button::new("all-buttons").outline().h(BIG).pl_4().pr_5().accessibility_label(says).child(inside).on_click(cx.listener(move |me, _, _, cx| me.change(to, cx)))))
        };
        let page = div().flex().flex_col().gap_4();
        match self.changing {
            None => {
                let hands = chosen.hands();
                let list = |of: &[(Pad, &'static str)], cx: &mut Context<Self>| -> Vec<_> { of.iter().filter(|b| hands.reach(b.0)).map(|b| one(self, *b, cx)).collect() };
                let title = |says: &'static str| div().px_2().pt_5().pb_1().text_lg().font_weight(FontWeight::BOLD).child(says).into_any_element();
                let (sticks, rest) = BUTTONS.split_at(8);
                let (mut left, mut right) = (Vec::new(), Vec::new());
                match hands {
                    Hands::Both => {
                        let arrows = DPAD.iter().all(|d| !self.chosen.buttons.contains_key(&d.1["D-pad ".len()..]));
                        left.extend(list(sticks, cx));
                        left.push(title("Always the same"));
                        left.extend([("Left stick", "Move the pointer"), ("Right stick", "Scroll"), ("View + Menu", "Pause and resume")].map(|(b, does)| self.line(b, does, None, cx)));
                        right.extend(list(rest, cx));
                        right.push(self.line("D-pad", if arrows { "Arrow keys" } else { "Changed" }, Some(Changing::Dpad), cx));
                    }
                    Hands::Left => {
                        left.extend(list(&BUTTONS, cx));
                        left.push(title("Always the same"));
                        left.push(self.line("Left stick", "Move the pointer", None, cx));
                        left.push(self.line("Hold View", "Pause and resume", None, cx));
                        right.extend(list(&DPAD, cx));
                    }
                    Hands::Right => {
                        left.extend(list(&BUTTONS[..4], cx));
                        left.push(title("Always the same"));
                        left.push(self.line("Right stick", "Move the pointer", None, cx));
                        left.push(self.line("Hold Menu", "Pause and resume", None, cx));
                        right.extend(list(&BUTTONS[4..], cx));
                    }
                }
                right.push(title("On the back, if it has them"));
                right.extend(list(&PADDLES, cx));
                let reset = Button::new("reset-buttons").outline().h(BIG).px_5().label("Reset Buttons").on_click(cx.listener(|me, _, _, cx| {
                    let hands = me.chosen.buttons().hands();
                    me.chosen.set_buttons(&ce_core::Buttons::from_saved(hands, &Default::default()));
                    me.change(None, cx);
                    me.save(cx);
                }));
                right.push(div().pt_4().flex().justify_end().child(self.jumps.to(reset)).into_any_element());
                page.child(heading("I hold the controller with"))
                    .child(which_hands(hands, Self::hold, &self.jumps, cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_4()
                            .child(div().flex_1().map(|d| match &self.kept {
                                Some(k) => d.child(k.clone()),
                                None => d.text_color(quiet).child("Choose a button to change what it does."),
                            }))
                            .child(self.jumps.to(Button::new("press").outline().h(BIG).px_5().label("Choose by Pressing It").on_click(cx.listener(|me, _, _, cx| me.press(cx))))),
                    )
                    .child(columns(left, right))
            }
            Some(Changing::Pressing) => page
                .child(heading("Press a button on the controller"))
                .child(div().text_color(quiet).child("Whichever you press, you can then choose what it does."))
                .child(div().pt_2().flex().child(self.jumps.to(Button::new("cancel").outline().h(BIG).px_5().label("Cancel").on_click(cx.listener(|me, _, _, cx| me.change(None, cx)))))),
            Some(Changing::Dpad) => page.child(back(None, cx)).child(badges(1.6, "D-pad")).child(div().w(px(340.0)).children(DPAD.map(|b| one(self, b, cx)))),
            Some(Changing::One(button)) => {
                let now = chosen.get(button);
                let choices = Action::ALL.iter().enumerate().map(|(i, (action, _))| {
                    let (action, b) = (*action, Button::new(("does", i)).h(px(52.0)).w(px(164.0)).label(says(*action)));
                    let b = if action == now { b.primary().accessibility_label(format!("{}, chosen", says(action))) } else { b.outline() };
                    self.jumps.to(b.on_click(cx.listener(move |me, _, _, cx| me.assign(button, action, cx))))
                });
                let choices: Vec<_> = choices.collect();
                let on_the_back = if button.is_paddle() { " back button" } else { "" };
                page.child(back(self.above(button), cx))
                    .child(div().flex().items_center().gap_2().child(badges(1.6, name(button))).child(heading(on_the_back.trim())))
                    .child(div().text_color(quiet).child(if matches!(button, Pad::Back | Pad::Start) { "Choose what it does. View + Menu together always pauses." } else { "Choose what it does." }))
                    .child(div().flex().flex_wrap().gap_3().children(choices))
                    .children(self.kept.clone().map(|k| div().text_color(cx.theme().danger).child(k)))
            }
        }
    }

    /// What the buttons do while typing, which isn't for choosing.
    fn typing(&self, cx: &mut Context<Self>) -> Div {
        type Lines = &'static [(&'static str, &'static str)];
        let hands = self.chosen.buttons().hands();
        let (left, right): (Lines, Lines) = match hands {
            Hands::Both => (
                &[("Left stick", "Move between letters"), ("A", "Type, or select a word"), ("B", "Back, then close"), ("X", "Delete"), ("Y", "Space"), ("LB and RB", "Along the suggestions")],
                &[("Left trigger", "Numbers, and back"), ("Right trigger", "Symbols, and back"), ("Press left stick", "Close"), ("Press right stick", "Capitals. Hold to lock"), ("Menu", "Enter"), ("Hold View", "Move with right stick")],
            ),
            Hands::Left => (
                &[("Left stick", "Move between letters"), ("Left trigger", "Type, or select a word"), ("LB", "Space"), ("View", "Capitals. Hold to lock"), ("Press left stick", "Close")],
                &[("D-pad left", "Delete"), ("D-pad right", "Enter"), ("D-pad down", "Next suggestion"), ("D-pad up", "Previous suggestion")],
            ),
            Hands::Right => (
                &[("Right stick", "Move between letters"), ("Right trigger", "Type, or select a word"), ("RB", "Space"), ("Menu", "Capitals. Hold to lock"), ("Press right stick", "Close")],
                &[("X", "Delete"), ("B", "Enter"), ("A", "Next suggestion"), ("Y", "Previous suggestion")],
            ),
        };
        let lines = |of: Lines, cx: &mut Context<Self>| of.iter().map(|(b, does)| self.line(b, does, None, cx)).collect::<Vec<_>>();
        let (left, right) = (lines(left, cx), lines(right, cx));
        div().flex().flex_col().gap_4().child(heading("While you type")).child(columns(left, right))
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        self.problem = self.chosen.save(&self.path).err().map(|e| format!("Couldn't save: {e}"));
        cx.notify();
    }

    fn set(&mut self, row: usize, to: f32, window: &mut Window, cx: &mut Context<Self>) {
        let (least, most, _) = ROWS[row].range;
        let to = to.clamp(least, most);
        self.sliders[row].update(cx, |s, cx| s.set_value(to, window, cx));
        self.choose(row, to, cx);
    }

    fn row(&self, i: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (row, now) = (&ROWS[i], *(ROWS[i].get)(&mut self.chosen.clone()));
        let step = |id: &'static str, sign: &'static str, says: &str, by: f32, cx: &mut Context<Self>| {
            let b = Button::new((id, i))
                .outline()
                .w(px(56.0))
                .h(BIG)
                .text_2xl()
                .label(sign)
                .accessibility_label(format!("{says} {}", row.name.to_lowercase()))
                .on_click(cx.listener(move |me, _, window, cx| {
                    let now = *(ROWS[i].get)(&mut me.chosen);
                    me.set(i, now + by, window, cx);
                }));
            self.jumps.to(b)
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().flex().justify_between().text_lg().font_weight(FontWeight::SEMIBOLD).child(row.name).child(format!("{now:.0}%")))
            .child(div().text_color(cx.theme().muted_foreground).child(row.hint))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .mt_1()
                    .child(step("less", "−", "Lower", -row.range.2, cx))
                    .child(div().flex_1().child(Slider::new(&self.sliders[i]).accessibility_label(row.name)))
                    .child(step("more", "+", "Raise", row.range.2, cx)),
            )
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let quiet = cx.theme().muted_foreground;
        // The words too: a switch alone is small to hit with a stick.
        self.jumps.start();
        let jumps = self.jumps.clone();
        let switch = |id: &'static str, says: &'static str, on: bool, set: fn(&mut Self, bool, &mut Context<Self>), cx: &mut Context<Self>| {
            let line = div()
                .id(id)
                .flex()
                .items_center()
                .justify_between()
                .h(BIG)
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .on_click(cx.listener(move |me, _, _, cx| set(me, !on, cx)))
                .child(says)
                .child(Switch::new((id, 1usize)).checked(on).accessibility_label(says).on_change(cx.listener(move |me, on: &bool, _, cx| {
                    cx.stop_propagation();
                    set(me, *on, cx);
                })));
            jumps.to(line)
        };
        let updates = switch("updates", "Update automatically", self.chosen.updates, Self::update, cx);
        let about_updates = div().mt(px(-14.0)).pr(px(80.0)).text_color(quiet).child("Asks GitHub for new versions, and installs them while you aren't using the controller. It's the only thing the app goes online for.");
        let suggest = switch("suggest", "Suggest words as you type", self.chosen.suggest, Self::suggest, cx);
        let games = switch("games", "Pause for games", self.chosen.games, Self::games, cx);
        let at_login = self.at_login.map(|on| switch("at-login", "Start when you sign in", on, Self::start_at_login, cx));
        // From macOS 27.3. Only a person can turn it off, and only there.
        let activity = ce_platform::adds_by_hand().then(|| {
            div()
                .flex()
                .items_center()
                .gap_4()
                .pt_1()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child("Hide macOS's Live Activity"))
                        .child(div().text_color(quiet).child("In System Settings, press ⓘ beside ControllerEverywhere, then turn off Live Activity.")),
                )
                .child(jumps.to(Button::new("activity").outline().h(BIG).px_5().label("Open").accessibility_label("Open System Settings to hide the Live Activity").on_click(|_, _, cx| {
                    cx.background_spawn(async { ce_platform::open_privacy(ce_platform::Permission::Accessibility) }).detach();
                })))
        });
        let page = div().flex().flex_col().gap_5();
        let page = match self.tab {
            Tab::General => page.child(heading("General")).child(div().flex().flex_col().gap_3().children(at_login).child(games).child(updates).child(about_updates).children(activity)).child(div().pt_4().text_color(quiet).child(concat!("Version ", env!("CARGO_PKG_VERSION")))),
            Tab::Pointer => {
                let rows: Vec<_> = (0..ROWS.len()).map(|i| self.row(i, cx)).collect();
                let reset = Button::new("reset-pointer").outline().h(BIG).px_5().label("Reset Pointer").on_click(cx.listener(|me, _, window, cx| {
                    let mut first = Chosen::default();
                    for (i, r) in ROWS.iter().enumerate() {
                        me.set(i, *(r.get)(&mut first), window, cx);
                    }
                }));
                page.child(heading("Pointer and scrolling")).children(rows).child(div().flex().justify_end().child(self.jumps.to(reset)))
            }
            Tab::Buttons => page.child(self.buttons(cx)),
            Tab::Typing => page.child(heading("Typing")).child(suggest).child(self.typing(cx)),
        };
        let tabs: Vec<_> = TABS
            .iter()
            .enumerate()
            .map(|(i, (tab, name))| {
                let (tab, on) = (*tab, *tab == self.tab);
                let b = Button::new(("tab", i)).ghost().w_full().h(px(52.0)).px_4().accessibility_label(format!("{name} tab{}", if on { ", open" } else { "" }));
                let b = if on { b.bg(rgb(DEEP)).text_color(white()) } else { b };
                jumps.to(b.child(div().w_full().text_lg().font_weight(FontWeight::SEMIBOLD).child(*name)).on_click(cx.listener(move |me, _, _, cx| {
                    me.tab = tab;
                    me.change(None, cx);
                })))
            })
            .collect();
        div()
            .track_focus(&self.focus)
            .when(self.changing.is_some(), |d| d.key_context(DEEPER))
            .on_action(|_: &Close, _, cx| cx.quit())
            .on_action(cx.listener(|me, _: &Leave, _, cx| me.leave(cx)))
            // B, as it does nearly everywhere else on a controller.
            .on_mouse_down(MouseButton::Right, cx.listener(|me, _, _, cx| me.leave(cx)))
            .on_action(cx.listener(|me, _: &NextTab, _, cx| me.turn(1, cx)))
            .on_action(cx.listener(|me, _: &LastTab, _, cx| me.turn(TABS.len() - 1, cx)))
            .capture_key_down(cx.listener(|me, e: &KeyDownEvent, window, cx| {
                // Before a slider, or there'd be no way off it.
                if matches!(e.keystroke.key.as_str(), "up" | "down") && me.jumps.key(e, window) {
                    me.focus.focus(window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            // Left and right are a slider's own, once it's been chosen.
            .on_key_down(cx.listener(|me, e: &KeyDownEvent, window, cx| {
                if me.jumps.key(e, window) {
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(|me, e: &MouseMoveEvent, _, cx| {
                if me.jumps.moved(e.position) {
                    cx.notify();
                }
            }))
            .size_full()
            .relative()
            .flex()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_base()
            .child(
                div()
                    .w(px(248.0))
                    .h_full()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .border_r_1()
                    .border_color(cx.theme().border)
                    // As wide as the drawing is for its height.
                    .child(img(self.logos[cx.theme().is_dark() as usize].clone()).h(px(21.6)).w(px(216.0)).mt_3().mb_5())
                    .children(tabs)
                    // None of it is so while any button is only being asked for.
                    .children((self.changing != Some(Changing::Pressing)).then(|| self.hints(cx))),
            )
            .child(
                div()
                    .id("page")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .p(px(28.0))
                    .child(page)
                    .children(self.problem.clone().map(|p| div().pt_4().text_color(cx.theme().danger).child(p))),
            )
            .children(self.jumps.ring())
    }
}

fn heading(s: impl Into<SharedString>) -> Div {
    div().text_xl().font_weight(FontWeight::BOLD).child(s.into())
}

fn columns(left: Vec<AnyElement>, right: Vec<AnyElement>) -> Div {
    let column = |of: Vec<AnyElement>| div().flex_1().min_w_0().flex().flex_col().children(of);
    div().flex().gap_6().child(column(left)).child(column(right))
}

/// Both, or one: here and in setup.
pub fn which_hands<V: 'static>(now: Hands, set: fn(&mut V, Hands, &mut Context<V>), jumps: &Jumps, cx: &mut Context<V>) -> Div {
    div().flex().gap_2().children(Hands::ALL.map(|(hands, id)| {
        let says = match hands {
            Hands::Both => "Both hands",
            Hands::Left => "Left hand",
            Hands::Right => "Right hand",
        };
        let b = Button::new(id).w_full().h(BIG).label(says);
        let b = if hands == now { b.primary().accessibility_label(format!("{says}, chosen")) } else { b.outline() };
        jumps.to(b.on_click(cx.listener(move |me, _, _, cx| set(me, hands, cx)))).flex_1()
    }))
}

/// Light or dark as the system is, with the icon's coral.
pub fn look(window: Option<&mut Window>, cx: &mut App) {
    Theme::sync_system_appearance(window, cx);
    coral(cx);
}

pub fn coral(cx: &mut App) {
    Theme::update(cx, |t| {
        t.primary = rgb(0xFF6B4A).into();
        t.slider_bar = rgb(0xFF6B4A).into();
        t.slider_thumb = white();
    });
}

/// On a page about one button, where Escape goes back and doesn't close.
const DEEPER: &str = "OneButton";

/// What the controller's back and forward send. See `Tap` in ce_platform.
fn tab_keys() -> Vec<KeyBinding> {
    let (last, next) = if cfg!(target_os = "macos") { ("cmd-[", "cmd-]") } else { ("back", "forward") };
    vec![KeyBinding::new(last, LastTab, None), KeyBinding::new(next, NextTab, None), KeyBinding::new("escape", Leave, Some(DEEPER))]
}

fn closing_keys() -> Vec<KeyBinding> {
    let keys: &[&str] = if cfg!(target_os = "macos") { &["escape", "cmd-w", "cmd-q"] } else { &["escape", "ctrl-w"] };
    keys.iter().map(|k| KeyBinding::new(k, Close, None)).collect()
}

/// The second copy's whole life.
pub fn run() {
    show("ControllerEverywhere", SIZE, (760.0, 400.0), || {}, SettingsWindow::heard, |window, cx| SettingsWindow::new(store::path(), window, cx));
}

/// A window that is all this copy of the program does. `closed` is when a person
/// closes it, and not when the app goes. `heard` is for what the app says.
pub fn show<V: Render>(title: &'static str, (w, h): (f32, f32), least: (f32, f32), closed: impl Fn() + 'static, heard: fn(&mut V, &str, &mut Context<V>), make: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static) {
    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(move |cx| {
        gpui_kit::init(cx);
        look(None, cx);
        cx.bind_keys(closing_keys());
        cx.bind_keys(tab_keys());
        // Shorter on a TV with big scaling, and then it scrolls.
        let room = cx.primary_display().map_or(px(h), |d| d.bounds().size.height - px(100.0));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(w), px(h).min(room)), cx)),
            window_min_size: Some(size(px(least.0), px(least.1))),
            titlebar: Some(TitlebarOptions { title: Some(title.into()), ..Default::default() }),
            ..Default::default()
        };
        let view = std::rc::Rc::new(std::cell::RefCell::new(None));
        let made = view.clone();
        let opened = gpui_kit::open_window(options, cx, move |window, cx| {
            window.on_window_should_close(cx, move |_, cx| {
                closed();
                cx.quit();
                true
            });
            let view = cx.new(|cx| {
                cx.observe_window_appearance(window, |_, window, cx| look(Some(window), cx)).detach();
                make(window, cx)
            });
            *made.borrow_mut() = Some(view.downgrade());
            view
        });
        let (tell, told) = async_channel::unbounded();
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                let _ = tell.send_blocking(line);
            }
            // The app has gone, and everything is already saved.
            std::process::exit(0);
        });
        cx.spawn(async move |cx| {
            let window = match opened.await {
                Ok((w, _)) => w,
                Err(e) => {
                    eprintln!("no window: {e}");
                    std::process::exit(1);
                }
            };
            cx.update(|cx| cx.activate(true));
            let view = view.borrow_mut().take();
            while let Ok(line) = told.recv().await {
                if line != FRONT {
                    let _ = view.as_ref().map(|v| v.update(cx, |v, cx| heard(v, &line, cx)));
                    continue;
                }
                let _ = window.update(cx, |_, window, cx| {
                    cx.activate(true);
                    window.activate_window();
                });
            }
        })
        .detach();
    });
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;
    use gpui_kit::base::Root;
    use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};

    use super::*;
    // Not GPUI's, which the line above brings along.
    use core::prelude::v1::test;

    fn file(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("ce-{name}-{}", std::process::id())).join("settings.json")
    }

    /// GPUI panics on a key it doesn't know.
    #[test]
    fn the_closing_keys_are_real() {
        assert!(!closing_keys().is_empty() && !tab_keys().is_empty());
    }

    #[gpui_kit::test]
    fn every_setting_is_saved_as_its_changed(cx: &mut TestAppContext) {
        let path = file("window");
        cx.update(gpui_kit::init);
        let mut made = None;
        let window = cx.open_window(size(px(SIZE.0), px(SIZE.1)), |window, cx| {
            let view = cx.new(|cx| SettingsWindow::new(path.clone(), window, cx));
            made = Some(view.clone());
            Root::new(view, window, cx)
        });
        let view = made.unwrap();
        let click = |cx: &mut TestAppContext, label: &str| {
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                let at = window.find_by_label(label).bounds().center();
                window.pointer_move(at, None, cx);
                window.pointer_down(at, MouseButton::Left, cx);
                window.pointer_up(at, MouseButton::Left, cx);
            })
            .unwrap();
            cx.run_until_parked();
        };
        cx.update(|cx| cx.bind_keys(tab_keys()));
        let press = |cx: &mut TestAppContext, key: &str| {
            cx.update_window(window.into(), |_, window, cx| {
                window.key_down(key, false, cx);
                window.key_up(key, cx);
            })
            .unwrap();
            cx.run_until_parked();
        };
        // From a controller, and round from one end to the other.
        let (last, next) = if cfg!(target_os = "macos") { ("cmd-[", "cmd-]") } else { ("back", "forward") };
        for (key, there) in [(next, "Buttons tab, open"), (next, "Pointer tab, open"), (last, "Buttons tab, open"), (last, "General tab, open"), (last, "Typing tab, open"), (next, "General tab, open")] {
            press(cx, key);
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                window.find_by_label(there);
            })
            .unwrap();
        }
        click(cx, "Pointer tab");
        // The D-pad goes to a control and stays till the pointer leaves it.
        let on = |cx: &mut TestAppContext, label: &str| {
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                let (control, ring) = (window.find_by_label(label).bounds(), view.read(cx).jumps.on().expect("a ring"));
                assert!(ring.contains(&control.center()), "{label}: {ring:?} {control:?}");
            })
            .unwrap()
        };
        for (key, there) in [("right", "Lower pointer speed"), ("right", "Raise pointer speed"), ("down", "Raise scroll speed"), ("left", "Lower scroll speed"), ("left", "Typing tab"), ("up", "Pointer tab, open")] {
            press(cx, key);
            on(cx, there);
        }
        // What had the keyboard's attention goes away when it's chosen.
        click(cx, "Buttons tab");
        click(cx, "Y: Nothing. Change");
        press(cx, "down");
        assert!(view.read_with(cx, |v, _| v.jumps.on().is_some()), "after a button");
        click(cx, "Nothing, chosen");
        press(cx, "down");
        assert!(view.read_with(cx, |v, _| v.jumps.on().is_some()), "after what it does");
        // Every way back: from the D-pad's page, and from one of its arrows.
        let right_click = |cx: &mut TestAppContext| {
            cx.update_window(window.into(), |_, window, cx| {
                let at = gpui_kit::point(px(600.0), px(700.0));
                window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Right, position: at, click_count: 1, ..Default::default() }), cx);
            })
            .unwrap();
            cx.run_until_parked();
        };
        for way in 0..3 {
            click(cx, "D-pad: Arrow keys. Change");
            click(cx, "D-pad up: Arrow up. Change");
            for label in ["D-pad", "All Buttons"] {
                assert!(view.read_with(cx, |v, _| v.changing.is_some()));
                match way {
                    0 => click(cx, label),
                    1 => press(cx, "escape"),
                    _ => right_click(cx),
                }
            }
            assert!(view.read_with(cx, |v, _| v.changing.is_none()), "way {way}");
        }
        // Pressing a button goes to it, and it's only listened for when asked.
        let hear = |cx: &mut TestAppContext, line: &str| view.update(cx, |v, cx| v.heard(line, cx));
        hear(cx, "east");
        assert!(view.read_with(cx, |v, _| v.changing.is_none()));
        for (line, to) in [("east", Changing::One(Pad::East)), ("up", Changing::One(Pad::Up)), ("lower-left-paddle", Changing::One(Pad::LowerLeftPaddle))] {
            click(cx, "Choose by Pressing It");
            hear(cx, "front page");
            assert!(view.read_with(cx, |v, _| v.changing == Some(Changing::Pressing)));
            hear(cx, line);
            assert!(view.read_with(cx, |v, _| v.changing == Some(to)), "{line}");
            view.update(cx, |v, cx| v.change(None, cx));
        }
        click(cx, "Choose by Pressing It");
        click(cx, "Cancel");
        assert!(view.read_with(cx, |v, _| v.changing.is_none() && v.kept.is_none()));
        click(cx, "Choose by Pressing It");
        cx.executor().advance_clock(TO_PRESS);
        cx.run_until_parked();
        assert!(view.read_with(cx, |v, _| v.changing.is_none() && v.kept.is_some()));
        click(cx, "Pointer tab");
        for row in &ROWS {
            let name = row.name.to_lowercase();
            let was = *(row.get)(&mut Chosen::load(&path));
            click(cx, &format!("Raise {name}"));
            assert_eq!(*(row.get)(&mut Chosen::load(&path)), was + row.range.2, "{name}");
            click(cx, &format!("Lower {name}"));
            click(cx, &format!("Lower {name}"));
            assert_eq!(*(row.get)(&mut Chosen::load(&path)), was - row.range.2, "{name}");
        }
        click(cx, "Reset Pointer");
        assert_eq!(Chosen::load(&path), Chosen::default());
        click(cx, "Typing tab");
        click(cx, "Suggest words as you type");
        assert!(!Chosen::load(&path).suggest);
        click(cx, "General tab");
        click(cx, "Pause for games");
        assert!(Chosen::load(&path).updates);
        click(cx, "Update automatically");
        assert!(!Chosen::load(&path).updates);
        assert!(!Chosen::load(&path).games);
        click(cx, "Buttons tab");
        click(cx, "Y: Nothing. Change");
        click(cx, "Open the keyboard");
        click(cx, "D-pad: Arrow keys. Change");
        click(cx, "D-pad up: Arrow up. Change");
        click(cx, "Escape");
        click(cx, "All Buttons");
        let on = |b| Chosen::load(&path).buttons().get(b);
        assert_eq!((on(Pad::North), on(Pad::Up)), (Action::Keyboard, Action::Escape));
        // The last one that clicks stays.
        click(cx, "Right trigger: Click. Change");
        click(cx, "Nothing");
        click(cx, "A: Click. Change");
        click(cx, "Nothing");
        assert_eq!((on(Pad::RightTrigger), on(Pad::South)), (Action::Nothing, Action::Click));
        click(cx, "All Buttons");
        // Each way of holding it keeps its own.
        click(cx, "Left hand");
        assert_eq!((on(Pad::LeftTrigger), on(Pad::South)), (Action::Click, Action::Nothing));
        click(cx, "D-pad left: Go back. Change");
        click(cx, "Escape");
        assert_eq!(on(Pad::Left), Action::Escape);
        click(cx, "Right hand");
        assert_eq!(on(Pad::Left), Action::Nothing);
        click(cx, "Left hand");
        assert_eq!(on(Pad::Left), Action::Escape);
        click(cx, "Both hands");
        assert_eq!(on(Pad::North), Action::Keyboard);
        // Only for the way it's held now.
        click(cx, "Reset Buttons");
        assert_eq!((on(Pad::North), on(Pad::Up)), (Action::Nothing, Action::Up));
        click(cx, "Left hand");
        assert_eq!(on(Pad::Left), Action::Escape);
        assert!(!Chosen::load(&path).games, "that's another tab's");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
