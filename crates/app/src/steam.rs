//! Notices Steam turning the same controller into a mouse and keyboard, which
//! moves everything twice, and says how to stop it.
//!
//! It goes by what Steam does, not how it's set up: what moves the pointer or
//! presses keys only while the controller is used is coming from the controller.

use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::jump::Jumps;
use crate::settings::{self, BIG, Close};
use crate::store::{self, Chosen};

/// Steam's own link to its page about controllers.
const PAGE: &str = "steam://open/settings/controller";
pub const SIZE: (f32, f32) = (680.0, 500.0);

/// A moment something else moved or pressed counts once, however much it did.
const MOMENT: Duration = Duration::from_millis(100);
/// How many of them, all while the controller was used.
const ENOUGH: u32 = 8;
/// How long after letting go of the controller it's still from the controller.
const TAIL: Duration = Duration::from_millis(400);
/// How long it has to have stopped for.
const STOPPED: Duration = Duration::from_millis(600);
/// And how long after that to go on looking, for what isn't.
const AFTER: Duration = Duration::from_secs(3);
/// This many moments of use with nothing from Steam, and it's been put right.
const QUIET: u32 = 300;

/// Whether it's happening twice.
#[derive(Default)]
pub struct Twice {
    used: Option<Duration>,
    moment: Duration,
    during: u32,
    quiet: u32,
    twice: bool,
}

impl Twice {
    /// Whether to be looking at all. Nobody using the controller is nothing to see.
    pub fn looking(&self, now: Duration) -> bool {
        self.used.is_some_and(|at| now.saturating_sub(at) < TAIL + AFTER)
    }

    /// `using`: the controller is doing something for us. `others`: something
    /// else has moved or pressed since the last call.
    pub fn look(&mut self, using: bool, others: bool, now: Duration) -> bool {
        if using {
            self.used = Some(now);
        }
        if now.saturating_sub(self.moment) < MOMENT && !(others && self.quiet > 0) {
            return self.twice;
        }
        let Some(used) = self.used else { return self.twice };
        let from_it = now.saturating_sub(used) < TAIL;
        match (others, from_it) {
            (true, true) => (self.during, self.quiet) = (self.during + 1, 0),
            // A person at a remote desktop, say, or a program that types.
            (true, false) => self.during = 0,
            (false, true) => self.quiet += 1,
            // It stopped when the controller did, so it came from the controller.
            // Nobody's in the middle of anything now, either.
            (false, false) => {
                self.twice |= self.during >= ENOUGH && now.saturating_sub(used) > TAIL + STOPPED;
                return self.twice;
            }
        }
        self.moment = now;
        if self.quiet >= QUIET {
            *self = Self { used: self.used, moment: now, ..Self::default() };
        }
        self.twice
    }

    /// Steam has gone.
    pub fn forget(&mut self) {
        *self = Self::default();
    }
}

pub struct SteamToo {
    path: std::path::PathBuf,
    jumps: Jumps,
    focus: FocusHandle,
}

impl SteamToo {
    pub fn new(path: std::path::PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self { path, jumps: Jumps::default(), focus }
    }

    fn never(&mut self, cx: &mut Context<Self>) {
        let chosen = Chosen { steam: false, ..Chosen::load(&self.path) };
        if let Err(e) = chosen.save(&self.path) {
            eprintln!("couldn't save: {e}");
        }
        cx.quit();
    }
}

impl Render for SteamToo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.jumps.start();
        let theme = cx.theme();
        let quiet = theme.muted_foreground;
        let step = |n: &'static str, says: &'static [(&'static str, bool)]| {
            let words = says.iter().fold((String::new(), Vec::new()), |(mut all, mut bold), (s, strong)| {
                let from = all.len();
                all.push_str(s);
                if *strong {
                    bold.push((from..all.len(), HighlightStyle { font_weight: Some(FontWeight::BOLD), ..Default::default() }));
                }
                (all, bold)
            });
            div().flex().gap_3().text_lg().child(div().w(px(20.0)).flex_none().font_weight(FontWeight::BOLD).child(n)).child(div().flex_1().min_w_0().child(StyledText::new(words.0).with_highlights(words.1)))
        };
        let button = |id: &'static str, says: &'static str| Button::new(id).h(BIG).px_5().label(says);
        let never = button("never", "Don't Tell Me Again").outline().on_click(cx.listener(|me, _, _, cx| me.never(cx)));
        let later = button("later", "Close").outline().on_click(|_, _, cx| cx.quit());
        let open = button("open", "Open Steam's Settings").primary().on_click(|_, _, cx| cx.open_url(PAGE));
        div()
            .id("steam")
            .track_focus(&self.focus)
            .on_action(|_: &Close, _, cx| cx.quit())
            .capture_key_down(cx.listener(|me, e: &KeyDownEvent, window, cx| {
                if me.jumps.key(e, window) {
                    cx.stop_propagation();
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
            .flex_col()
            .p(px(36.0))
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                div()
                    .id("words")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(div().text_3xl().line_height(relative(1.2)).font_weight(FontWeight::BOLD).child("Steam is using your controller too"))
                    .child(div().text_lg().text_color(quiet).child("So one press can do two things. Steam can leave the desktop to ControllerEverywhere, and your games keep their own controller settings."))
                    .child(step("1", &[("Choose ", false), ("Open Steam's Settings", true), (" below. It opens at ", false), ("Controller", true), (".", false)]))
                    .child(step("2", &[("Under ", false), ("Non-Game Controller Layouts", true), (", find ", false), ("Desktop Layout", true), (" and choose ", false), ("Edit", true), (".", false)]))
                    .child(step("3", &[("Choose the gear, then ", false), ("Disable Steam Input", true), (".", false)]))
                    .child(div().text_color(quiet).child("Quitting Steam when you aren't playing works too.")),
            )
            .child(div().flex().gap_3().pt_5().child(self.jumps.to(never)).child(div().flex_1()).child(self.jumps.to(later)).child(self.jumps.to(open)))
            .children(self.jumps.ring())
    }
}

/// The window's copy's whole life.
pub fn run() {
    settings::show("ControllerEverywhere", SIZE, (560.0, 400.0), || {}, |_, _, _| {}, |window, cx| SteamToo::new(store::path(), window, cx));
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    /// Every 8 ms for this long, from `from`. Something else moves every
    /// `every` ms, or never.
    fn go(t: &mut Twice, from: u64, long: u64, using: bool, every: Option<u64>) -> (bool, u64) {
        let mut said = false;
        for ms in (from..from + long).step_by(8) {
            said = t.look(using, every.is_some_and(|e| ms % e < 8), Duration::from_millis(ms));
        }
        (said, from + long)
    }

    #[test]
    fn steam_moving_with_the_controller_is_noticed() {
        let mut t = Twice::default();
        assert!(!t.looking(Duration::ZERO), "nobody has touched it");
        let (said, at) = go(&mut t, 1000, 2000, true, Some(8));
        assert!(!said, "not in the middle of using it");
        let (said, at) = go(&mut t, at, 1200, false, None);
        assert!(said, "it stopped with the controller");
        assert!(go(&mut t, at, 10_000, false, None).0, "and it stays said while nobody uses it");
    }

    #[test]
    fn a_press_now_and_then_is_enough_in_time() {
        let mut t = Twice::default();
        let at = go(&mut t, 0, 10_000, true, Some(800)).1;
        assert!(go(&mut t, at, 1200, false, None).0);
    }

    #[test]
    fn nothing_else_moving_says_nothing() {
        let mut t = Twice::default();
        let (said, at) = go(&mut t, 0, 60_000, true, None);
        assert!(!said && t.looking(Duration::from_millis(at)));
        assert!(!t.looking(Duration::from_millis(at + 5000)), "and it stops looking");
    }

    #[test]
    fn a_remote_mouse_that_moves_anyway_isnt_steam() {
        let mut t = Twice::default();
        let mut at = 0;
        for _ in 0..20 {
            at = go(&mut t, at, 500, true, Some(8)).1;
            let (said, then) = go(&mut t, at, 2500, false, Some(8));
            assert!(!said);
            at = then;
        }
    }

    #[test]
    fn putting_it_right_is_noticed() {
        let mut t = Twice::default();
        let at = go(&mut t, 0, 2000, true, Some(8)).1;
        let (said, at) = go(&mut t, at, 1200, false, None);
        assert!(said);
        let (said, at) = go(&mut t, at, 5000, true, None);
        assert!(said, "a layout can leave one stick alone");
        assert!(!go(&mut t, at, 40_000, true, None).0);
    }
}
