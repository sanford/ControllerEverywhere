//! Setting up, the first time: a few pages in one window, after SuperCapture's.
//! Welcome; what macOS makes a person allow, if anything's still off; then the
//! buttons to start with. It's a third copy of this program, like settings.
//!
//! Allow opens System Settings at its list, and this window becomes a small guide
//! beside it. macOS tells no one when that list changes, so it's looked at again
//! every second.
//!
//! macOS 27.3 never adds an app like ours to the Accessibility list by itself, and
//! takes no app dragged into it, from Finder either. Its + button offers those that
//! asked lately. Then come five warnings to press OK on, which the guide says to
//! expect.

use std::path::{Path, PathBuf};
use std::time::Duration;

use ce_core::Hands;
use ce_platform::Permission;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _};
use gpui_kit::*;

use crate::jump::Jumps;
use crate::one;
use crate::settings::{self, BIG, Close};

/// There from the first start, or from pressing Allow, until setup is done or
/// closed. macOS can quit the app and open it again partway, and it goes on from
/// there, to say it worked.
const GOING: &str = "setting-up";
/// What it says: how far the first time has got, or that it isn't the first.
const FIRST: &str = "welcome";
const BEGUN: &str = "begun";
const LATER: &str = "later";
const LOOK_EVERY: Duration = Duration::from_secs(1);
const PRIVACY: &str = "https://www.controllereverywhere.com/privacy";
const SOURCE: &str = "https://github.com/sanford/ControllerEverywhere";
pub const SIZE: (f32, f32) = (880.0, 600.0);
/// As the guide beside System Settings.
pub const SMALL: (f32, f32) = (400.0, 766.0);
const INK: u32 = 0x17181C;
const CORAL: u32 = 0xFF6B4A;

pub fn begin(folder: &Path) {
    let _ = std::fs::write(folder.join(GOING), FIRST);
}

pub fn going(folder: &Path) -> bool {
    folder.join(GOING).exists()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Welcome,
    Permissions,
    Ready,
}

struct Row {
    what: Permission,
    on: bool,
}

pub struct Setup {
    folder: PathBuf,
    pages: Vec<Page>,
    at: usize,
    rows: [Row; 2],
    /// One is connected, so the second row matters.
    steam: bool,
    listening: ce_platform::Listening,
    /// As Ready shows it, and made so at the end. `None` where it can't be offered.
    login: Option<bool>,
    /// The row it's being a guide for, with System Settings open.
    guide: Option<usize>,
    /// On macOS 27.3 and later: see `ce_platform::adds_by_hand`.
    by_hand: bool,
    /// Our window, where there's a real one.
    view: Option<*mut std::ffi::c_void>,
    problem: Option<String>,
    hands: Hands,
    jumps: Jumps,
    icon: std::sync::Arc<Image>,
    /// For on coral.
    name: std::sync::Arc<Image>,
    focus: FocusHandle,
    _looking: Task<()>,
}

fn is_on(what: Permission) -> bool {
    match what {
        Permission::Accessibility => ce_platform::allowed(),
        Permission::InputMonitoring => ce_platform::may_listen(),
    }
}

/// Where to start, and what's to come.
fn pages(going: Option<&str>, all_on: bool) -> (Vec<Page>, usize) {
    let mut pages = vec![Page::Welcome];
    if !all_on {
        pages.push(Page::Permissions);
    }
    pages.push(Page::Ready);
    // Opened later for a permission alone, or started again after one.
    let at = usize::from(going != Some(FIRST));
    (pages, at)
}

impl Setup {
    pub fn new(folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let rows = [Permission::Accessibility, Permission::InputMonitoring].map(|what| Row { what, on: is_on(what) });
        let going = std::fs::read_to_string(folder.join(GOING)).ok();
        let steam = ce_platform::steam_controller();
        let (pages, at) = pages(going.as_deref(), rows[0].on && (rows[1].on || !steam));
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let looking = cx.spawn(async move |me, cx| {
            loop {
                cx.background_executor().timer(LOOK_EVERY).await;
                if me.update(cx, |me: &mut Self, cx| me.look(cx)).is_err() {
                    break;
                }
            }
        });
        Self {
            folder,
            pages,
            at,
            rows,
            steam,
            listening: ce_platform::Listening::default(),
            // On to begin with. Later, as it is.
            login: ce_platform::starts_at_login().map(|on| on || matches!(going.as_deref(), Some(FIRST | BEGUN))),
            guide: None,
            by_hand: ce_platform::adds_by_hand(),
            view: view(window),
            problem: None,
            hands: crate::store::Chosen::load(&crate::store::path()).buttons().hands(),
            jumps: Jumps::default(),
            icon: std::sync::Arc::new(Image::from_bytes(ImageFormat::Svg, include_bytes!("../../../assets/icon/app.svg").to_vec())),
            name: std::sync::Arc::new(Image::from_bytes(ImageFormat::Svg, include_bytes!("../../../assets/logo/name-white.svg").to_vec())),
            focus,
            _looking: looking,
        }
    }

    /// For pictures of it.
    #[allow(dead_code)]
    pub fn pose(&mut self, page: Page, on: [bool; 2], steam: bool, guide: Option<usize>) {
        self.pages = vec![Page::Welcome, Page::Permissions, Page::Ready];
        self.at = self.pages.iter().position(|p| *p == page).unwrap_or(0);
        for (row, on) in self.rows.iter_mut().zip(on) {
            row.on = on;
        }
        self.guide = guide;
        self.steam = steam;
        self.login = Some(true);
        self.hands = Hands::Both;
        self._looking = Task::ready(());
    }

    /// Everything this computer needs, with the controllers it has now.
    fn all_on(&self) -> bool {
        self.rows[0].on && (self.rows[1].on || !self.steam)
    }

    fn page(&self) -> Page {
        self.pages[self.at]
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        for row in &mut self.rows {
            // Only looked into with a Steam controller here to need it.
            let on = is_on(row.what) || row.what == Permission::InputMonitoring && self.steam && self.listening.look();
            if on != row.on {
                row.on = on;
                cx.notify();
            }
        }
        let steam = ce_platform::steam_controller();
        if steam != self.steam {
            self.steam = steam;
            cx.notify();
        }
        // Plugged in just now, after the page about it was passed or left out.
        if !self.all_on() && !self.pages.contains(&Page::Permissions) {
            self.pages.insert(1, Page::Permissions);
            self.at = self.at.min(1);
        }
        if self.guide.is_some_and(|i| self.rows[i].on) {
            self.guide_for(None, cx);
        }
    }

    /// Small and beside System Settings, or back to its pages.
    fn guide_for(&mut self, guide: Option<usize>, cx: &mut Context<Self>) {
        self.guide = guide;
        cx.notify();
        let Some(view) = self.view else { return };
        // Moving it calls GPUI back at once, which can't be from inside this.
        cx.spawn(async move |_, _| {
            // SAFETY: our own window, open until this program ends, on its thread.
            unsafe { ce_platform::set_beside(view, if guide.is_some() { SMALL } else { SIZE }, guide.is_some()) };
        })
        .detach();
    }

    fn allow(&mut self, i: usize, cx: &mut Context<Self>) {
        remember(&self.folder);
        let what = self.rows[i].what;
        cx.background_spawn(async move { ce_platform::ask_permission(what) }).detach();
        self.guide_for(Some(i), cx);
    }

    fn go(&mut self, to: usize, cx: &mut Context<Self>) {
        self.at = to.min(self.pages.len() - 1);
        self.jumps.forget();
        if std::fs::read_to_string(self.folder.join(GOING)).is_ok_and(|g| g != LATER) {
            let _ = std::fs::write(self.folder.join(GOING), if self.at == 0 { FIRST } else { BEGUN });
        }
        cx.notify();
    }

    /// The app again, for a permission it only gets when it starts.
    fn start_again(&mut self, cx: &mut Context<Self>) {
        let Some(bundle) = bundle() else {
            self.problem = Some("Quit ControllerEverywhere from the menu bar, then open it again.".into());
            return cx.notify();
        };
        remember(&self.folder);
        let mut again = std::process::Command::new("/bin/sh");
        again.args(["-c", "sleep 2; exec /usr/bin/open \"$0\""]).arg(bundle).stdin(std::process::Stdio::null());
        ce_platform::detach(&mut again);
        if again.spawn().is_ok() {
            // Which ends this window too.
            one::ask(&self.folder, one::Asked::Quit);
        }
    }

    fn hold(&mut self, hands: Hands, cx: &mut Context<Self>) {
        let path = crate::store::path();
        let mut chosen = crate::store::Chosen::load(&path);
        chosen.set_hands(hands);
        match chosen.save(&path) {
            Ok(()) => (self.hands, self.problem) = (hands, None),
            Err(e) => self.problem = Some(format!("Couldn't save: {e}")),
        }
        cx.notify();
    }

    fn finish(&mut self, then_settings: bool, cx: &mut Context<Self>) {
        if let Some(on) = self.login
            && ce_platform::starts_at_login() != Some(on)
            && let Err(e) = ce_platform::start_at_login(on)
        {
            // Said once, and then it's let go.
            self.problem = Some(format!("Starting when you sign in: {e}"));
            self.login = None;
            return cx.notify();
        }
        if then_settings {
            one::ask(&self.folder, one::Asked::Settings);
        }
        self.close(cx);
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        done(&self.folder);
        cx.quit();
    }

    fn row(&self, i: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let row = &self.rows[i];
        let (name, about) = match row.what {
            Permission::Accessibility => ("Accessibility", "The app moves the pointer and types, so macOS will ask for your approval."),
            Permission::InputMonitoring => ("Input Monitoring", "Your Steam controller acts as a mouse, so macOS will ask for your approval."),
        };
        let quiet = cx.theme().muted_foreground;
        let end = if row.on {
            div().h(BIG).flex().items_center().font_weight(FontWeight::SEMIBOLD).text_color(cx.theme().success).child("✓ On").into_any_element()
        } else {
            Button::new(("allow", i)).outline().h(BIG).px_5().label("Allow").accessibility_label(format!("Allow {name}")).on_click(cx.listener(move |me, _, _, cx| me.allow(i, cx))).into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(div().flex_1().min_w_0().child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(name)).child(div().text_color(quiet).child(about)))
                    .child(end),
            )
    }

    fn words(&self, cx: &mut Context<Self>) -> Div {
        let quiet = cx.theme().muted_foreground;
        let heading = |s: &'static str| div().text_3xl().line_height(relative(1.2)).font_weight(FontWeight::BOLD).child(s);
        let lead = |s: &'static str| div().text_lg().text_color(quiet).child(s);
        let body = div().flex().flex_col().gap_4();
        match self.page() {
            Page::Welcome => body.child(heading("Use your whole computer with a game controller.")).child(lead("Point, click, scroll and type, in every app. When a game starts, it steps aside.")),
            Page::Permissions => body
                .child(heading("To enable ControllerEverywhere:"))
                .child(lead("Press Allow, and a guide shows you what to turn on in System Settings."))
                .child(self.row(0, cx))
                .children(self.steam.then(|| self.row(1, cx))),
            Page::Ready => {
                let login = self.login.map(|on| {
                    div()
                        .id("login")
                        .flex()
                        .items_center()
                        .justify_between()
                        .h(BIG)
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .cursor_pointer()
                        .on_click(cx.listener(move |me, _, _, cx| {
                            me.login = Some(!on);
                            cx.notify();
                        }))
                        .child("Start when you sign in")
                        .child(Switch::new("login-switch").checked(on).accessibility_label("Start when you sign in").on_change(cx.listener(|me, on: &bool, _, cx| {
                            cx.stop_propagation();
                            me.login = Some(*on);
                            cx.notify();
                        })))
                });
                let icon = if cfg!(target_os = "macos") { "To change settings or see what each button does, click the controller icon in the menu bar." } else { "To change settings or see what each button does, click the controller icon near the clock." };
                body.child(heading("✓ You're ready")).child(lead(if self.hands == Hands::Right { "The right stick should now let you move the pointer." } else { "The left stick should now let you move the pointer." }))
                    .child(lead(icon))
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child("I hold the controller with"))
                    .child(settings::which_hands(self.hands, Self::hold, &self.jumps, cx))
                    .children(login)
                    .child(div().text_color(quiet).child("It updates itself automatically, and goes online only for that. You can turn it off in settings."))
            }
        }
    }

    fn art(&self, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let card = || div().w_full().p_5().rounded_xl().bg(theme.background).border_1().border_color(theme.border).shadow_md();
        match self.page() {
            Page::Welcome => img(self.icon.clone()).size(px(220.0)).into_any_element(),
            Page::Permissions => {
                let ink = rgb(INK);
                let link = |id: &'static str, says: &'static str, to: &'static str| div().id(id).cursor_pointer().underline().font_weight(FontWeight::SEMIBOLD).child(says).on_click(move |_, _, cx| cx.open_url(to));
                let says = match (self.all_on(), self.rows[0].on) {
                    (true, _) => "✓ You're all set.",
                    (_, true) => "✓ Accessibility is on. One more, for your Steam controller.",
                    _ => "Waiting for permissions to be enabled…",
                };
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_between()
                    .text_center()
                    // White is too faint to read at this size on coral.
                    .text_color(ink)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(img(self.icon.clone()).size(px(132.0)))
                            // As wide as the drawing is for its height.
                            .child(img(self.name.clone()).w(px(271.0)).h(px(31.0))),
                    )
                    .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child(says))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .text_sm()
                            .child("ControllerEverywhere runs privately on your computer. No trackers, and no record of what you press or type.")
                            .child(div().flex().justify_center().gap_5().child(link("privacy", "Privacy policy", PRIVACY)).child(link("source", "Source code", SOURCE))),
                    )
                    .into_any_element()
            }
            Page::Ready => {
                let buttons = match self.hands {
                    Hands::Both => [("Left stick", "Move the pointer"), ("Right stick", "Scroll"), ("A", "Click"), ("Press left stick", "Open the keyboard"), ("View + Menu", "Pause and resume")],
                    Hands::Left => [("Left stick", "Move the pointer"), ("D-pad up and down", "Scroll"), ("Left trigger", "Click"), ("Press left stick", "Open the keyboard"), ("Hold View", "Pause and resume")],
                    Hands::Right => [("Right stick", "Move the pointer"), ("Y and A", "Scroll"), ("Right trigger", "Click"), ("Press right stick", "Open the keyboard"), ("Hold Menu", "Pause and resume")],
                };
                card()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .children(buttons.map(|(button, does)| div().flex().flex_col().gap_1().child(crate::badge::badges(1.2, button)).child(div().text_color(theme.muted_foreground).child(does))))
                    .into_any_element()
            }
        }
    }
}

/// This app, to put in System Settings' list. Not there when run from a build.
fn bundle() -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?;
    me.ancestors().nth(3).filter(|b| b.extension().is_some_and(|e| e == "app")).map(PathBuf::from)
}

fn view(window: &Window) -> Option<*mut std::ffi::c_void> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::AppKit(h) => Some(h.ns_view.as_ptr()),
        _ => None,
    }
}

/// Beside System Settings, while something's being turned on there.
impl Setup {
    /// The app's line there, switched on.
    fn picture(&self) -> Div {
        div()
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_2()
            .rounded_lg()
            .bg(rgb(0xF1F2F4))
            .child(img(self.icon.clone()).size(px(28.0)))
            .child(div().flex_1().text_sm().font_weight(FontWeight::MEDIUM).child("ControllerEverywhere"))
            // As macOS draws one that's on.
            .child(div().w(px(40.0)).h(px(24.0)).p(px(2.0)).flex().justify_end().rounded_full().bg(rgb(0x0A7AFF)).child(div().size(px(20.0)).rounded_full().bg(white())))
    }

    /// The menu under +, with the line to choose.
    fn menu(&self) -> Div {
        let line = || div().px_3().py_1().text_sm();
        div()
            .py_1()
            .rounded_lg()
            .bg(rgb(0xF1F2F4))
            .child(line().child("Choose App…"))
            .child(line().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(rgb(0x5B5F66)).child("Recently Requested"))
            .child(line().mx_1().px_2().flex().items_center().gap_2().rounded_md().bg(rgb(0x0A64D8)).text_color(white()).child(img(self.icon.clone()).size(px(20.0)).flex_none()).child("ControllerEverywhere"))
    }

    fn guide(&self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let accessibility = self.rows[i].what == Permission::Accessibility;
        let step = |n: usize, says: &'static str, more: Option<AnyElement>| {
            div()
                .flex()
                .gap_3()
                .child(div().size(px(26.0)).flex_none().flex().items_center().justify_center().rounded_full().bg(rgb(INK)).text_color(white()).text_sm().font_weight(FontWeight::BOLD).child(n.to_string()))
                .child(div().flex_1().min_w_0().flex().flex_col().gap_2().child(says).children(more))
        };
        let steps = if accessibility && self.by_hand {
            vec![
                step(1, "Press + under the list, then choose ControllerEverywhere.", Some(self.menu().into_any_element())),
                step(2, "Press Override System Protections.", None),
                step(3, "A stop sign lists five warnings. Press OK on each.", Some(div().text_sm().text_color(rgb(0x5B5F66)).child("macOS shows the same warnings for any app that asks for this. ControllerEverywhere never looks at your photos, messages or browsing.").into_any_element())),
                step(4, "Press Allow System & App Protection Override.", None),
            ]
        } else {
            vec![step(1, "Find ControllerEverywhere in the list.", None), step(2, "Turn on its switch.", Some(self.picture().into_any_element()))]
        };
        // Whatever's hidden behind the title is there to be scrolled to.
        div()
            .id("guide")
            .track_focus(&self.focus)
            .on_action(cx.listener(|me, _: &Close, _, cx| me.guide_for(None, cx)))
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_4()
            .p_5()
            .bg(rgb(CORAL))
            .text_color(rgb(INK))
            .child(div().flex().justify_center().child(img(self.name.clone()).w(px(236.0)).h(px(27.0))))
            .child(div().text_center().text_lg().font_weight(FontWeight::BOLD).child("In System Settings:"))
            .child(div().flex().flex_col().gap_4().p_4().rounded_xl().bg(white()).children(steps))
            .child(div().text_center().text_sm().child("If macOS asks to quit and reopen ControllerEverywhere, that's OK."))
            .child(div().flex_1())
            .child(div().text_center().font_weight(FontWeight::SEMIBOLD).child("Waiting for permissions to be enabled…"))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(Button::new("guide-back").h(BIG).px_5().label("Back").on_click(cx.listener(|me, _, _, cx| me.guide_for(None, cx))))
                    // Some permissions only reach an app that starts after them.
                    .child(Button::new("again").h(BIG).px_5().label("It's On, Start Again").on_click(cx.listener(|me, _, _, cx| me.start_again(cx)))),
            )
            .into_any_element()
    }
}

/// So that the app, quit from here on, opens setup again.
fn remember(folder: &Path) {
    if !going(folder) {
        let _ = std::fs::write(folder.join(GOING), LATER);
    }
}

/// Finished with, however: it doesn't open by itself again.
fn done(folder: &Path) {
    let _ = std::fs::remove_file(folder.join(GOING));
}

impl Render for Setup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(i) = self.guide {
            return self.guide(i, cx);
        }
        self.jumps.start();
        let (page, at) = (self.page(), self.at);
        let words = self.words(cx);
        let art = self.art(cx);
        let button = |id: &'static str, says: &'static str| Button::new(id).h(BIG).px_5().label(says);
        let back = (at > 0).then(|| button("back", "Back").outline().on_click(cx.listener(move |me, _, _, cx| me.go(at - 1, cx))));
        let other = match page {
            Page::Welcome => None,
            Page::Permissions if self.all_on() => None,
            // Any other controller works already.
            Page::Permissions if self.rows[0].on => Some(button("skip", "Skip").outline().on_click(cx.listener(move |me, _, _, cx| me.go(at + 1, cx)))),
            Page::Permissions => Some(button("later", "Set Up Later").outline().on_click(cx.listener(|me, _, _, cx| me.close(cx)))),
            Page::Ready => Some(button("settings", "Open Settings").outline().on_click(cx.listener(|me, _, _, cx| me.finish(true, cx)))),
        };
        let next = match page {
            Page::Welcome => button("next", "Get Started").on_click(cx.listener(move |me, _, _, cx| me.go(at + 1, cx))),
            Page::Permissions => button("next", "Continue").disabled(!self.all_on()).on_click(cx.listener(move |me, _, _, cx| me.go(at + 1, cx))),
            Page::Ready => button("next", "Done").on_click(cx.listener(|me, _, _, cx| me.finish(false, cx))),
        };
        let theme = cx.theme();
        let dashes = (0..self.pages.len()).map(|i| div().w(px(28.0)).h(px(4.0)).rounded_full().bg(if i <= at { theme.primary } else { theme.border }));
        div()
            .id("setup")
            .track_focus(&self.focus)
            .on_action(cx.listener(|me, _: &Close, _, cx| me.close(cx)))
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
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_base()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .p(px(36.0))
                    .child(div().id("words").flex_1().min_h_0().overflow_y_scroll().child(words).children(self.problem.clone().map(|p| div().mt_4().text_color(theme.danger).child(p))))
                    .child(div().flex().gap_3().pt_5().children(back.map(|b| self.jumps.to(b))).child(div().flex_1()).children(other.map(|b| self.jumps.to(b))).child(self.jumps.to(next.primary())))
                    .child(div().flex().gap_1p5().pt_6().children(dashes)),
            )
            .child(div().w(px(340.0)).flex_none().h_full().p(px(32.0)).flex().items_center().justify_center().bg(rgb(CORAL)).child(art))
            .children(self.jumps.ring())
            .into_any_element()
    }
}

/// The third copy's whole life.
pub fn run() {
    let folder = crate::store::folder();
    let closed = folder.clone();
    settings::show("Set Up ControllerEverywhere", SIZE, (760.0, 480.0), move || done(&closed), |_, _, _| {}, move |window, cx| Setup::new(folder, window, cx));
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn quitting_partway_is_remembered() {
        let folder = std::env::temp_dir().join(format!("ce-setup-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert!(!going(&folder));
        remember(&folder);
        assert_eq!(std::fs::read_to_string(folder.join(GOING)).unwrap(), LATER);
        // The first time keeps its place.
        begin(&folder);
        remember(&folder);
        assert_eq!(std::fs::read_to_string(folder.join(GOING)).unwrap(), FIRST);
        done(&folder);
        assert!(!going(&folder));
        std::fs::remove_dir_all(folder).unwrap();
        // Both allowed by then: the last page, which says so.
        let (pages, at) = pages(Some(LATER), true);
        assert_eq!(pages[at], Page::Ready);
    }

    #[test]
    fn it_starts_where_its_needed() {
        use Page::*;
        assert_eq!(pages(Some("welcome"), false), (vec![Welcome, Permissions, Ready], 0));
        // Windows, or a Mac that already allows it.
        assert_eq!(pages(Some("welcome"), true), (vec![Welcome, Ready], 0));
        // Started again after allowing the last of them.
        assert_eq!(pages(Some("begun"), true), (vec![Welcome, Ready], 1));
        assert_eq!(pages(Some("begun"), false), (vec![Welcome, Permissions, Ready], 1));
        // From the menu bar, months later.
        assert_eq!(pages(None, false), (vec![Welcome, Permissions, Ready], 1));
    }
}
