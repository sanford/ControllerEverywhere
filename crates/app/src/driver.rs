//! The thread that turns the controller into pointer and keys.

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use ce_core::{Button, Engine, Hands, Hold, Input, Out};
use ce_input::Controllers;
use ce_platform::{Focus, Others, Output, Quiet};

use crate::games::Games;
use crate::guard::Guard;
use crate::keys::Keyboard;
use crate::steam::Twice;
use crate::store::{self, Watch};

/// What the menu bar icon shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub allowed: bool,
    /// A Steam controller is here, and macOS won't let us read it yet.
    pub deaf: bool,
    pub paused: bool,
    /// What it paused for by itself.
    pub game: Option<String>,
    pub pads: Vec<String>,
    pub hands: Hands,
    /// Steam is moving things with the same controller.
    pub steam: bool,
    pub problem: Option<String>,
}

impl Status {
    /// There's something to allow before it works.
    pub fn needs(&self) -> bool {
        self.problem.is_none() && (!self.allowed || self.deaf && self.pads.is_empty())
    }
}

pub enum Ask {
    TogglePause,
    /// Tell of the next button pressed, and have it do nothing.
    Listen(bool),
    Quit,
}

/// When the controller was last used, for what has to wait till it isn't.
pub struct Used(std::sync::Mutex<Instant>);

impl Default for Used {
    fn default() -> Self {
        Self(Instant::now().into())
    }
}

impl Used {
    fn now(&self) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
    }

    pub fn long_ago(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).elapsed() > if cfg!(debug_assertions) { Duration::from_secs(5) } else { Duration::from_secs(5 * 60) }
    }
}

/// While something moves, and while nothing does.
const BUSY: Duration = Duration::from_millis(4);
const IDLE: Duration = Duration::from_millis(8);
const NO_PAD: Duration = Duration::from_millis(50);
/// How long the keyboard waits to learn where the text is.
const A_MOMENT: Duration = Duration::from_millis(200);

pub fn run(asks: Receiver<Ask>, dry: bool, used: &Used, heard: impl Fn(Button), tell: impl Fn(Status)) {
    let mut guard = Guard::start(dry);
    let quiet = Quiet::start();
    let (mut keyboard, mut focus, mut opened) = (Keyboard::default(), Focus::default(), None);
    let mut pads = match Controllers::new(ce_platform::may_listen()) {
        Ok(c) => c,
        Err(e) => return tell(Status { allowed: true, problem: Some(format!("Controllers can't be read: {e}")), ..Default::default() }),
    };
    let (mut watch, mut chosen) = Watch::new(store::path());
    let mut games = Games::new(store::path().with_file_name("games.json"));
    let (mut engine, mut output) = (Engine::new(chosen.settings()), Output::new());
    let mut held: Vec<Hold> = Vec::new();
    let start = Instant::now();
    let (mut said, mut allowed, mut checked) = (None, dry || ce_platform::allowed(), Instant::now());
    let mut listens = ce_platform::may_listen();
    let (mut others, mut twice, mut steam) = (Others::default(), Twice::default(), false);
    let mut listening = ce_platform::Listening::default();
    let mut deaf = !listens && ce_platform::steam_controller();
    loop {
        while let Ok(ask) = asks.try_recv() {
            match ask {
                Ask::TogglePause => engine.pause(!engine.paused(), None),
                Ask::Listen(on) => engine.listen(on),
                Ask::Quit => {
                    engine.release_all();
                    act(&mut engine, &mut output, &pads, allowed, dry);
                    guard.say(std::iter::empty());
                    return;
                }
            }
        }
        if let Some(new) = watch.look() {
            chosen = new;
            engine.settings = chosen.settings();
        }
        let now = start.elapsed();
        pads.poll(|i| {
            match &i {
                Input::Connected { name, .. } => println!("connected: {name}"),
                Input::Disconnected { .. } => println!("a controller disconnected"),
                Input::Button { .. } => used.now(),
                _ => {}
            }
            engine.input(i, now);
        });
        if let Some(button) = engine.heard() {
            heard(button);
        }
        for click in keyboard.clicks() {
            engine.clicked(click, now);
        }
        let mouse = engine.typing().is_some() && ce_platform::mouse_down();
        if engine.click_held() && !mouse {
            engine.click_ended(now);
        }
        engine.tick(now);
        // Paused, somebody is in a game, or wants it to stay paused.
        if engine.busy() || (engine.paused() && engine.pads().next().is_some()) || engine.typing().is_some() {
            used.now();
        }
        if engine.pads().next().is_some()
            && let Some(pause) = games.look(engine.paused(), chosen.games)
        {
            engine.pause(pause, None);
            engine.pad_ids().for_each(|pad| buzz(&pads, pad, pause));
        }
        if engine.pads().next().is_some() {
            keyboard.ready();
        }
        let typing = engine.typing();
        let on = focus.look(typing.is_some());
        if let Some(on) = on {
            engine.typing_into(on.private);
        }
        for way in engine.shoves() {
            keyboard.shove(way);
        }
        // A click anywhere else may have moved the text cursor.
        if mouse && ce_platform::near_pointer().is_some_and(|n| !keyboard.under(&n)) {
            engine.text_moved();
        }
        // It opens clear of the text, which can take a moment to find.
        opened = typing.is_some().then(|| opened.unwrap_or(now));
        let finding = !keyboard.open() && on.is_none_or(|on| on.text.is_none()) && !cfg!(target_os = "macos") && opened.is_some_and(|at| now - at < A_MOMENT);
        let clear_of = || on.and_then(|on| ce_platform::near(on.text?)).or_else(ce_platform::near_pointer);
        if !finding && !keyboard.show(typing, clear_of) {
            // Nobody can type with a keyboard they can't see.
            engine.stop_typing();
        }
        // Told of a press before it's sent, and of a release after, so dying
        // at any point in between still gets it let go.
        guard.say(engine.held().chain(held.iter().copied()));
        act(&mut engine, &mut output, &pads, allowed, dry);
        output.settle();
        held = engine.held().collect();
        guard.say(held.iter().copied());
        let moved = others.moved();
        let using = allowed && !engine.paused() && engine.busy();
        let steam_too = twice.look(using, steam && moved, now);
        others.set(steam && !engine.paused() && twice.looking(now));
        if checked.elapsed() > Duration::from_secs(if allowed && !deaf { 5 } else { 1 }) {
            (allowed, checked) = (dry || ce_platform::allowed(), Instant::now());
            steam = !dry && Others::steam();
            if !steam {
                twice.forget();
            }
            if !listens {
                listens = if deaf { listening.look() } else { ce_platform::may_listen() };
                if listens {
                    pads.read_steam();
                }
                deaf = !listens && ce_platform::steam_controller();
            }
        }
        let status = Status { allowed, deaf, paused: engine.paused(), game: games.pausing(), pads: engine.pads().map(String::from).collect(), hands: engine.settings.buttons.hands(), steam: steam_too, problem: None };
        if said.as_ref() != Some(&status) {
            // Windows gets its own controller navigation back whenever we're not driving.
            quiet.set(!status.paused && !status.pads.is_empty());
            tell(status.clone());
            said = Some(status);
        }
        std::thread::sleep(if engine.busy() {
            BUSY
        } else if engine.pads().next().is_some() {
            IDLE
        } else {
            NO_PAD
        });
    }
}

/// One long buzz for off, a short one for on.
fn buzz(pads: &Controllers, pad: ce_core::PadId, paused: bool) {
    pads.rumble(pad, 0.5, if paused { 350 } else { 120 });
}

fn act(engine: &mut Engine, output: &mut Output, pads: &Controllers, allowed: bool, dry: bool) {
    for out in engine.take() {
        if let Out::Paused { pad, paused } = out {
            println!("{}", if paused { "paused" } else { "resumed" });
            if let Some(pad) = pad {
                buzz(pads, pad, paused);
            }
        }
        if dry {
            // What's typed is nobody else's business.
            println!("{}", if matches!(out, Out::Type(_)) { "Type".into() } else { format!("{out:?}") });
        }
        if !allowed || dry {
            continue;
        }
        match out {
            Out::Move { dx, dy } => output.move_by(dx, dy),
            Out::Scroll { dx, dy } => output.scroll(dx, dy),
            Out::Hold { what, down } => output.hold(what, down),
            Out::Repeat(what) => output.repeat(what),
            Out::Tap(what) => output.tap(what),
            Out::Type(c) => output.type_char(c),
            Out::Paused { .. } => {}
        }
    }
}
