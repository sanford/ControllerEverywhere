//! The settings window: a second copy of this program, there only while open.
//!
//! Every change is saved as it's made, and the running app picks it up.

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use gpui_kit::component::button::Button;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Theme};
use gpui_kit::*;

use crate::store::{self, Chosen, DEAD_ZONE, PRECISE, Range, SPEED};

gpui_kit::actions!(settings, [Close]);

/// The app's side: opens the window, or brings the open one to the front.
pub struct Opener(&'static str, Option<Child>);

impl Opener {
    /// `window` is the argument that has this program be that window.
    pub fn new(window: &'static str) -> Self {
        Self(window, None)
    }

    pub fn open(&mut self) {
        if let Some(c) = &mut self.1
            && matches!(c.try_wait(), Ok(None))
        {
            ce_platform::let_front(c.id());
            if c.stdin.as_mut().is_some_and(|i| writeln!(i, "front").is_ok()) {
                return;
            }
        }
        let child = std::env::current_exe().and_then(|exe| Command::new(exe).arg(self.0).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn());
        match child {
            Ok(c) => {
                ce_platform::let_front(c.id());
                self.1 = Some(c);
            }
            Err(e) => eprintln!("{} didn't open: {e}", self.0),
        }
    }
}

/// Easy to hit with a stick.
pub const BIG: Pixels = px(44.0);
/// Everything fits without scrolling.
pub const HEIGHT: f32 = if cfg!(target_os = "macos") { 1024.0 } else { 928.0 };

struct Row {
    name: &'static str,
    hint: &'static str,
    range: Range,
    get: fn(&mut Chosen) -> &mut f32,
}

const ROWS: [Row; 4] = [
    Row { name: "Pointer speed", hint: "How fast the left stick moves the pointer", range: SPEED, get: |c| &mut c.pointer },
    Row { name: "Scroll speed", hint: "How fast the right stick scrolls", range: SPEED, get: |c| &mut c.scroll },
    Row { name: "Slow speed", hint: "The pointer's speed while you hold the left trigger", range: PRECISE, get: |c| &mut c.precise },
    Row { name: "Stick dead zone", hint: "Raise it if the pointer drifts, or your hands shake", range: DEAD_ZONE, get: |c| &mut c.dead_zone },
];

const BUTTONS: [(&str, &str); 15] = [
    ("Left stick", "Move the pointer"),
    ("Right stick", "Scroll"),
    ("A or right trigger", "Click, or hold to drag"),
    ("B", "Right-click"),
    ("X", "Enter"),
    ("Left trigger", "Slow the pointer"),
    ("D-pad", "Arrow keys"),
    ("LB and RB", "Back and forward"),
    ("Press left stick", "Open the keyboard"),
    ("Press right stick", "Middle-click"),
    ("View", "Escape"),
    ("Menu", if cfg!(target_os = "macos") { "Spotlight" } else { "Start menu" }),
    ("View + Menu", "Pause and resume"),
    ("Upper back buttons", "Click and right-click"),
    ("Lower back buttons", "Keyboard and Enter"),
];

pub struct SettingsWindow {
    path: PathBuf,
    chosen: Chosen,
    sliders: Vec<Entity<SliderState>>,
    problem: Option<String>,
    /// `None` where it can't be offered.
    pub at_login: Option<bool>,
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
        Self { path, chosen, sliders, problem: None, at_login: ce_platform::starts_at_login(), logos, focus, _heard: heard }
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

    fn suggest(&mut self, on: bool, cx: &mut Context<Self>) {
        self.chosen.suggest = on;
        self.save(cx);
    }

    fn games(&mut self, on: bool, cx: &mut Context<Self>) {
        self.chosen.games = on;
        self.save(cx);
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
            Button::new((id, i))
                .outline()
                .w(px(56.0))
                .h(BIG)
                .text_2xl()
                .label(sign)
                .accessibility_label(format!("{says} {}", row.name.to_lowercase()))
                .on_click(cx.listener(move |me, _, window, cx| {
                    let now = *(ROWS[i].get)(&mut me.chosen);
                    me.set(i, now + by, window, cx);
                }))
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
        let heading = |s: &'static str| div().text_xl().font_weight(FontWeight::BOLD).child(s);
        let rows: Vec<_> = (0..ROWS.len()).map(|i| self.row(i, cx)).collect();
        let reset = Button::new("reset").outline().h(BIG).px_5().label("Reset to Defaults").on_click(cx.listener(|me, _, window, cx| {
            let mut first = Chosen::default();
            for (i, r) in ROWS.iter().enumerate() {
                me.set(i, *(r.get)(&mut first), window, cx);
            }
            me.suggest(first.suggest, cx);
            me.games(first.games, cx);
        }));
        let buttons = BUTTONS.iter().map(|(button, does)| {
            div().flex().gap_4().py_2().border_b_1().border_color(cx.theme().border).child(div().w(px(160.0)).flex_none().font_weight(FontWeight::SEMIBOLD).child(*button)).child(div().text_color(quiet).child(*does))
        });
        let buttons: Vec<_> = buttons.collect();
        // The words too: a switch alone is small to hit with a stick.
        let switch = |id: &'static str, says: &'static str, on: bool, set: fn(&mut Self, bool, &mut Context<Self>), cx: &mut Context<Self>| {
            div()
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
                })))
        };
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
                .child(Button::new("activity").outline().h(BIG).px_5().label("Open").accessibility_label("Open System Settings to hide the Live Activity").on_click(|_, _, cx| {
                    cx.background_spawn(async { ce_platform::open_privacy(ce_platform::Permission::Accessibility) }).detach();
                }))
        });
        let switches = div().mt(px(-6.0)).flex().flex_col().gap_1().children(at_login).child(games).child(suggest).children(activity);
        div()
            .id("settings")
            .track_focus(&self.focus)
            .on_action(|_: &Close, _, cx| cx.quit())
            .size_full()
            .overflow_y_scroll()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_base()
            .child(
                div()
                    .flex()
                    .justify_center()
                    .pt(px(28.0))
                    // As wide as the drawing is for its height.
                    .child(img(self.logos[cx.theme().is_dark() as usize].clone()).h(px(56.0)).w(px(560.0))),
            )
            .child(
                div()
                    .flex()
                    .gap(px(48.0))
                    .p(px(32.0))
                    .child(
                        div().flex_1().min_w_0().flex().flex_col().gap_5().child(switches).child(heading("Speed and feel")).children(rows).child(div().flex().justify_end().child(reset)).children(self.problem.clone().map(|p| div().text_color(cx.theme().danger).child(p))),
                    )
                    .child(div().w(px(360.0)).flex_none().flex().flex_col().child(div().pb_3().child(heading("What the buttons do"))).children(buttons)),
            )
    }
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

fn closing_keys() -> Vec<KeyBinding> {
    let keys: &[&str] = if cfg!(target_os = "macos") { &["escape", "cmd-w", "cmd-q"] } else { &["escape", "ctrl-w"] };
    keys.iter().map(|k| KeyBinding::new(k, Close, None)).collect()
}

/// The second copy's whole life.
pub fn run() {
    show("ControllerEverywhere", (920.0, HEIGHT), (760.0, 400.0), || {}, |window, cx| SettingsWindow::new(store::path(), window, cx));
}

/// A window that is all this copy of the program does. `closed` is when a person
/// closes it, and not when the app goes.
pub fn show<V: Render>(title: &'static str, (w, h): (f32, f32), least: (f32, f32), closed: impl Fn() + 'static, make: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static) {
    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(move |cx| {
        gpui_kit::init(cx);
        look(None, cx);
        cx.bind_keys(closing_keys());
        // Shorter on a TV with big scaling, and then it scrolls.
        let room = cx.primary_display().map_or(px(h), |d| d.bounds().size.height - px(100.0));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(w), px(h).min(room)), cx)),
            window_min_size: Some(size(px(least.0), px(least.1))),
            titlebar: Some(TitlebarOptions { title: Some(title.into()), ..Default::default() }),
            ..Default::default()
        };
        let opened = gpui_kit::open_window(options, cx, |window, cx| {
            window.on_window_should_close(cx, move |_, cx| {
                closed();
                cx.quit();
                true
            });
            cx.new(|cx| {
                cx.observe_window_appearance(window, |_, window, cx| look(Some(window), cx)).detach();
                make(window, cx)
            })
        });
        let (tell, told) = async_channel::unbounded();
        std::thread::spawn(move || {
            for _ in std::io::stdin().lock().lines().map_while(Result::ok) {
                let _ = tell.send_blocking(());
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
            while told.recv().await.is_ok() {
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
        assert!(!closing_keys().is_empty());
    }

    #[gpui_kit::test]
    fn every_setting_is_saved_as_its_changed(cx: &mut TestAppContext) {
        let path = file("window");
        cx.update(gpui_kit::init);
        let window = cx.open_window(size(px(920.0), px(HEIGHT)), |window, cx| {
            let view = cx.new(|cx| SettingsWindow::new(path.clone(), window, cx));
            Root::new(view, window, cx)
        });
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
        for row in &ROWS {
            let name = row.name.to_lowercase();
            let was = *(row.get)(&mut Chosen::load(&path));
            click(cx, &format!("Raise {name}"));
            assert_eq!(*(row.get)(&mut Chosen::load(&path)), was + row.range.2, "{name}");
            click(cx, &format!("Lower {name}"));
            click(cx, &format!("Lower {name}"));
            assert_eq!(*(row.get)(&mut Chosen::load(&path)), was - row.range.2, "{name}");
        }
        click(cx, "Suggest words as you type");
        assert!(!Chosen::load(&path).suggest);
        click(cx, "Pause for games");
        assert!(!Chosen::load(&path).games);
        click(cx, "Reset to Defaults");
        assert_eq!(Chosen::load(&path), Chosen::default());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
