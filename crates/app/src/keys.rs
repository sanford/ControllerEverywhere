//! The keyboard on the screen: a second copy of this program, which only draws.
//!
//! It never takes focus, even when it's clicked, which it only passes on. The
//! app starts it once there's
//! a controller, so it opens at once, and tells it what to show a line at a time.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

use ce_core::{COLUMNS, Click, NUMBERS, ROWS, Typing, WORDS, key};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

/// The newest line for the other copy. A thread writes it, so that one being
/// slow never holds up the pointer.
#[derive(Default)]
struct Line {
    next: Mutex<(Option<String>, bool)>,
    changed: Condvar,
}

impl Line {
    fn set(&self, change: impl FnOnce(&mut (Option<String>, bool))) -> bool {
        let mut n = self.next.lock().unwrap_or_else(|e| e.into_inner());
        change(&mut n);
        self.changed.notify_one();
        !n.1
    }
}

/// What the other copy says.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Said {
    Click(Click),
    /// The screen it opened on, then its left, top, right and bottom there.
    At(u64, (f32, f32, f32, f32)),
}

fn say(what: Said) {
    // The app has gone if this fails, and this copy is about to.
    let _ = writeln!(std::io::stdout(), "{}", said_line(what));
}

fn said_line(what: Said) -> String {
    let click = match what {
        Said::At(screen, (l, t, r, b)) => return format!("at {screen} {l} {t} {r} {b}"),
        Said::Click(c) => c,
    };
    match click {
        Click::Key(row, column) => format!("key {row} {column}"),
        Click::Word(n) => format!("word {n}"),
        Click::Press => "press".into(),
        Click::Space => "space".into(),
        Click::Enter => "enter".into(),
        Click::Delete(down) => format!("delete {}", down as u8),
        Click::Capitals => "capitals".into(),
        Click::Along(on) => format!("along {}", on as u8),
        Click::Jump(row) => format!("jump {row}"),
        Click::Back => "back".into(),
        Click::Close => "close".into(),
    }
}

fn from_said(line: &str) -> Option<Said> {
    let words: Vec<&str> = line.split(' ').collect();
    let n = |i: usize| words.get(i)?.parse::<usize>().ok();
    let row = |i| n(i).filter(|r| *r < ROWS);
    let f = |i: usize| words.get(i)?.parse::<f32>().ok();
    Some(Said::Click(match words[0] {
        "at" => return Some(Said::At(words.get(1)?.parse().ok()?, (f(2)?, f(3)?, f(4)?, f(5)?))),
        "key" => Click::Key(row(1)?, n(2)?),
        "word" => Click::Word(n(1)?),
        "press" => Click::Press,
        "space" => Click::Space,
        "enter" => Click::Enter,
        "delete" => Click::Delete(n(1)? == 1),
        "capitals" => Click::Capitals,
        "along" => Click::Along(n(1)? == 1),
        "jump" => Click::Jump(row(1)?),
        "back" => Click::Back,
        "close" => Click::Close,
        _ => return None,
    }))
}

/// The app's side.
#[derive(Default)]
pub struct Keyboard {
    child: Option<(Child, Arc<Line>)>,
    said: Option<Receiver<Said>>,
    at: Option<(u64, (f32, f32, f32, f32))>,
    tried: Option<Instant>,
    shown: Option<Typing>,
}

impl Keyboard {
    /// Starts the other copy if it isn't there, at most every few seconds.
    pub fn ready(&mut self) {
        if self.child.is_some() || self.tried.is_some_and(|t| t.elapsed().as_secs() < 3) {
            return;
        }
        self.tried = Some(Instant::now());
        let child = std::env::current_exe().and_then(|exe| {
            let mut c = Command::new(exe);
            c.arg("--keys").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
            ce_platform::detach(&mut c);
            c.spawn()
        });
        let mut child = match child {
            Ok(c) => c,
            Err(e) => return eprintln!("no keyboard: {e}"),
        };
        let Some(mut pipe) = child.stdin.take() else { return };
        if let Some(out) = child.stdout.take() {
            let (tell, said) = std::sync::mpsc::channel();
            std::thread::spawn(move || BufReader::new(out).lines().map_while(Result::ok).filter_map(|l| from_said(&l)).try_for_each(|s| tell.send(s)));
            self.said = Some(said);
        }
        let line = Arc::new(Line::default());
        let from = line.clone();
        std::thread::spawn(move || {
            loop {
                let mut n = from.next.lock().unwrap_or_else(|e| e.into_inner());
                while n.0.is_none() && !n.1 {
                    n = from.changed.wait(n).unwrap_or_else(|e| e.into_inner());
                }
                let Some(say) = n.0.take() else { return };
                drop(n);
                if writeln!(pipe, "{say}").is_err() {
                    from.set(|n| n.1 = true);
                    return;
                }
            }
        });
        self.child = Some((child, line));
    }

    /// What's been clicked on it since the last time.
    pub fn clicks(&mut self) -> Vec<Click> {
        let (at, mut clicks) = (&mut self.at, Vec::new());
        for s in self.said.iter().flat_map(|s| s.try_iter()) {
            match s {
                Said::At(screen, place) => *at = Some((screen, place)),
                Said::Click(c) => clicks.push(c),
            }
        }
        // Any from before it opened are about the last time.
        if self.shown.is_some() { clicks } else { Vec::new() }
    }

    /// Whether the pointer is on it.
    pub fn under(&self, near: &ce_platform::Near) -> bool {
        let (x, y) = near.pointer;
        self.shown.is_some() && self.at.is_some_and(|(screen, (l, t, r, b))| screen == near.screen && x >= l && x < r && y >= t && y < b)
    }

    /// Whether it can be seen, if it's wanted.
    pub fn show(&mut self, typing: Option<Typing>) -> bool {
        if let Some((child, _)) = &mut self.child
            && !matches!(child.try_wait(), Ok(None))
        {
            self.child = None;
        }
        let Some((_, line)) = &self.child else {
            self.shown = None;
            return typing.is_none();
        };
        if self.shown == typing {
            return true;
        }
        if typing.is_none() {
            self.at = None;
        }
        let say = typing.as_ref().map_or("-".into(), to_line);
        self.shown = typing;
        line.set(|n| n.0 = Some(say))
    }
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        if let Some((_, line)) = &self.child {
            line.set(|n| n.1 = true);
        }
    }
}

/// Words have no tabs in them.
fn to_line(t: &Typing) -> String {
    let b = |b: bool| b as usize;
    let mut line = format!("{} {} {} {} {} {} {} {} {} {}\t{}", t.row, t.column, b(t.capitals), b(t.more), b(t.locked), t.typed, b(t.private), b(t.off), b(t.done), t.chosen.unwrap_or(WORDS + 1), t.word);
    for w in &t.words {
        line += "\t";
        line += w;
    }
    line
}

fn from_line(line: &str) -> Option<Typing> {
    let mut parts = line.split('\t');
    let n: Vec<usize> = parts.next()?.split(' ').map(|w| w.parse().ok()).collect::<Option<_>>()?;
    let &[row, column, capitals, more, locked, typed, private, off, done, chosen] = &n[..] else { return None };
    let (word, words) = (parts.next()?.into(), parts.map(String::from).collect::<Vec<_>>());
    let chosen = Some(chosen).filter(|c| *c <= words.len());
    Some(Typing { row, column, capitals: capitals != 0, more: more != 0, locked: locked != 0, typed: typed as u32, private: private != 0, off: off != 0, done: done != 0, word, words, chosen })
}

/// On a screen 1080 high.
pub const WIDTH: f32 = 960.0;
pub const HEIGHT: f32 = 340.0;
/// Beside the letters, where the buttons that go there are shown.
const SIDE: f32 = 64.0;
const ACROSS: f32 = (WIDTH - 2.0 * SIDE) / COLUMNS as f32;
const DOWN: f32 = 52.0;
/// Where the letters start, below the words.
const TOP: f32 = 78.0;
/// From the edge of the screen.
const GAP: f32 = 20.0;

const GLASS: u32 = 0x17191e;
const CORAL: u32 = 0xFF6B4A;
const GRAY: u32 = 0x3a3f49;
const WHITE: u32 = 0xffffff;

pub struct Board {
    pub typing: Typing,
    pub scale: f32,
    /// Where the light is, easing to the letter.
    light: (f32, f32),
    /// How lit each row is, easing.
    rows: [f32; ROWS],
    /// 1 as a letter is typed, fading.
    flash: f32,
    last: Instant,
}

impl Board {
    pub fn new(typing: Typing, scale: f32) -> Self {
        let mut me = Self { light: (0.0, 0.0), rows: [0.0; ROWS], typing, scale, flash: 0.0, last: Instant::now() };
        me.ease(true);
        me
    }

    fn set(&mut self, typing: Typing) {
        if typing.typed != self.typing.typed {
            self.flash = 1.0;
        }
        self.typing = typing;
    }

    /// Moves the animation on. False once it has settled.
    fn ease(&mut self, still: bool) -> bool {
        let step = self.last.elapsed().as_secs_f32().min(0.05);
        self.last = Instant::now();
        self.flash = (self.flash - step * 7.0).max(0.0);
        let (to, by) = ((self.typing.column as f32, self.typing.row as f32), 1.0 - (-step * 32.0).exp());
        let ease = |v: &mut f32, to: f32, jump: bool| {
            *v = if still || jump || (to - *v).abs() < 0.01 { to } else { *v + (to - *v) * by };
            *v != to
        };
        // Round from one end to the other, it doesn't sweep over the rest.
        let far = (to.0 - self.light.0).abs() > 6.0;
        let mut moving = ease(&mut self.light.0, to.0, far) | ease(&mut self.light.1, to.1, far);
        for (i, r) in self.rows.iter_mut().enumerate() {
            moving |= ease(r, if self.typing.chosen.is_none() && i == self.typing.row { 1.0 } else { 0.0 }, false);
        }
        moving || self.flash > 0.0
    }
}

/// A button's name on an Xbox controller, in its color.
fn button(s: f32, name: &'static str, (back, front): (u32, u32)) -> Div {
    let d = px(24.0 * s);
    div().h(d).min_w(d).when(name.len() > 1, |b| b.px(px(9.0 * s))).rounded_full().flex().flex_none().items_center().justify_center().text_size(px(14.0 * s)).font_weight(FontWeight::BOLD).bg(rgb(back)).text_color(rgb(front)).child(name)
}

/// A bumper or trigger, shaped like one and quieter than what can be typed.
fn shoulder(s: f32, name: &'static str, does: Click) -> impl IntoElement {
    let (round, square) = (px(13.0 * s), px(4.0 * s));
    let (left, right) = match name {
        "LB" => (round, square),
        "RB" => (square, round),
        _ => (round, round),
    };
    div()
        .w(px(36.0 * s))
        .h(px(if name.ends_with('B') { 20.0 } else { 26.0 } * s))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_tl(left)
        .rounded_tr(right)
        .rounded_bl(square)
        .rounded_br(square)
        .bg(rgb(0x2b2f37))
        .text_size(px(12.0 * s))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(0xa9afba))
        .child(name)
        .id(name)
        .hover(|d| d.bg(rgb(GRAY)).text_color(rgb(WHITE)))
        .on_mouse_down(MouseButton::Left, move |_, _, _| say(Said::Click(does)))
}

impl Render for Board {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.ease(cx.reduce_motion()) {
            window.request_animation_frame();
        }
        let (t, s, light, flash) = (&self.typing, self.scale, self.light, self.flash);
        let faint = |a: f32| rgb(WHITE).alpha(a);
        let mut root = div().group("keyboard").relative().size_full().rounded(px(26.0 * s)).bg(rgb(GLASS).alpha(0.97)).border_1().border_color(faint(0.22)).text_color(rgb(WHITE));
        if t.chosen.is_none() {
            let (w, h) = ((ACROSS - 8.0 + 6.0 * flash) * s, (DOWN - 4.0 + 6.0 * flash) * s);
            let (x, y) = ((SIDE + ACROSS * (light.0 + 0.5)) * s, (TOP + DOWN * (light.1 + 0.5)) * s);
            root = root.child(div().absolute().left(px(x - w / 2.0)).top(px(y - h / 2.0)).w(px(w)).h(px(h)).rounded(px(14.0 * s)).bg(rgb(CORAL)));
        }
        for (row, &lit) in self.rows.iter().enumerate() {
            for column in 0..COLUMNS {
                let on = t.chosen.is_none() && (row, column) == (t.row, t.column);
                let size = if on { 36.0 } else { 26.0 + 3.0 * lit };
                root = root.child(
                    div()
                        .id(row * COLUMNS + column)
                        .rounded(px(14.0 * s))
                        .hover(|d| d.bg(faint(0.14)).text_color(rgb(if on { GLASS } else { WHITE })))
                        .on_mouse_down(MouseButton::Left, move |_, _, _| say(Said::Click(Click::Key(row, column))))
                        .absolute()
                        .left(px((SIDE + ACROSS * column as f32) * s))
                        .top(px((TOP + DOWN * row as f32) * s))
                        .w(px(ACROSS * s))
                        .h(px(DOWN * s))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(size * s))
                        .line_height(px(size * 1.2 * s))
                        .font_weight(if on { FontWeight::BOLD } else { FontWeight::SEMIBOLD })
                        .text_color(if on { rgb(GLASS).into() } else { Hsla::from(faint(0.5 + 0.5 * lit)) })
                        .child(key(row, column, t.capitals, t.more).to_string()),
                );
            }
        }
        for (i, name) in ["LT", "RT"].into_iter().enumerate() {
            let y = TOP + DOWN * (NUMBERS + i) as f32;
            root = root.child(div().absolute().left_0().top(px(y * s)).w(px(SIDE * s)).h(px(DOWN * s)).flex().items_center().justify_center().child(shoulder(s, name, Click::Jump(NUMBERS + i))));
        }
        // The word as it's typed, then what could come of it.
        let chip = |n: usize| {
            let on = t.chosen == Some(n);
            div().id(("word", n)).when(!on, |d| d.hover(|d| d.bg(faint(0.14)))).on_mouse_down(MouseButton::Left, move |_, _, _| say(Said::Click(Click::Word(n)))).h(px(44.0 * s)).px(px(16.0 * s)).flex().items_center().rounded(px(14.0 * s)).whitespace_nowrap().when(on, |d| d.bg(rgb(CORAL)).text_color(rgb(GLASS)))
        };
        let mut words = div().flex_1().min_w_0().overflow_hidden().flex().items_center().gap(px(6.0 * s)).text_size(px(24.0 * s)).font_weight(FontWeight::SEMIBOLD);
        if t.off {
            words = words.child(div().font_weight(FontWeight::NORMAL).text_size(px(18.0 * s)).text_color(faint(0.7)).child("Suggestions are off here"));
        }
        if !t.word.is_empty() {
            words = words.child(chip(0).flex_none().border_1().border_color(if t.done && t.chosen != Some(0) { faint(0.3) } else { rgb(CORAL) }).child(ending(&t.word)));
        }
        for (i, w) in t.words.iter().enumerate() {
            words = words.child(chip(i + 1).child(w.clone()));
        }
        // Only while a mouse is over the keyboard. Not in a circle, or it would
        // look like the X button.
        let close = div()
            .id("close")
            .absolute()
            .top(px((TOP + (DOWN - 44.0) / 2.0) * s))
            .right(px((SIDE - 44.0) / 2.0 * s))
            .size(px(44.0 * s))
            .invisible()
            .group_hover("keyboard", |d| d.visible())
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(14.0 * s))
            .text_size(px(30.0 * s))
            .line_height(px(30.0 * s))
            .pb(px(4.0 * s))
            .text_color(faint(0.75))
            .hover(|d| d.bg(faint(0.16)).text_color(rgb(WHITE)))
            .active(|d| d.bg(faint(0.26)))
            .child("×")
            // As the button comes up, or that would land on whatever is behind.
            .on_click(|_, _, _| say(Said::Click(Click::Close)));
        root = root.child(close).child(
            div().absolute().top(px(14.0 * s)).left_0().w_full().px(px(14.0 * s)).h(px(52.0 * s)).flex().items_center().gap(px(12.0 * s)).child(shoulder(s, "LB", Click::Along(false))).child(words).child(shoulder(s, "RB", Click::Along(true))),
        );
        let hint = |name, color, does: &'static str| {
            div().id(does).h(px(36.0 * s)).px(px(10.0 * s)).rounded(px(12.0 * s)).hover(|d| d.bg(faint(0.14)).text_color(rgb(WHITE))).flex().items_center().gap(px(7.0 * s)).child(button(s, name, color)).child(does)
        };
        let press = |d: Stateful<Div>, click| d.on_mouse_down(MouseButton::Left, move |_, _, _| say(Said::Click(click)));
        let capitals = if t.locked { "Capitals locked" } else { "Capitals" };
        root.child(
            div().absolute().bottom(px(8.0 * s)).w_full().flex().justify_center().gap(px(4.0 * s)).text_size(px(17.0 * s)).text_color(faint(0.85)).children([
                press(hint("A", (0x2f9e44, WHITE), if t.chosen.is_some() { "Select" } else { "Type" }), Click::Press),
                // Held, it goes on deleting: the app sees the mouse button come up.
                press(hint("X", (0x2f7de1, WHITE), "Delete"), Click::Delete(true)),
                press(hint("Y", (0xf6b91a, GLASS), "Space"), Click::Space),
                hint("B", (0xd93a3a, WHITE), if t.chosen.is_some() { "Back" } else { "Close" }).on_click(|_, _, _| say(Said::Click(Click::Back))),
                press(hint("Press left stick", if t.capitals { (CORAL, GLASS) } else { (GRAY, WHITE) }, capitals), Click::Capitals),
                press(hint("Menu", (GRAY, WHITE), "Enter"), Click::Enter),
            ]),
        )
    }
}

/// The end of a long address, which is the part being typed.
fn ending(word: &str) -> String {
    let n = word.chars().count();
    if n <= 28 { word.into() } else { word.chars().skip(n - 27).fold("…".into(), |s, c| s + c.encode_utf8(&mut [0; 4])) }
}

/// Smaller where it wouldn't fit across.
fn scale(near: &ce_platform::Near) -> f32 {
    (near.height / 1080.0).clamp(0.7, 2.0).min((near.room.2 - near.room.0 - 2.0 * GAP) / WIDTH)
}

/// Along the bottom, or the top while the pointer is down there.
fn place(near: &ce_platform::Near, w: f32, h: f32) -> (f32, f32) {
    let (left, top, right, bottom) = near.room;
    let low = bottom - GAP - h;
    ((left + right - w) / 2.0, if near.pointer.1 > low - 60.0 { top + GAP } else { low })
}

fn open(typing: Typing, cx: &mut App) -> Option<impl Future<Output = Result<WindowHandle<Board>>> + use<>> {
    let near = ce_platform::near_pointer()?;
    let scale = scale(&near);
    let (w, h) = (WIDTH * scale, HEIGHT * scale);
    let (x, y) = place(&near, w, h);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds { origin: point(px(x), px(y)), size: size(px(w), px(h)) })),
        display_id: Some(DisplayId::new(near.screen)),
        titlebar: None,
        window_background: WindowBackgroundAppearance::Transparent,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        inactive_frame_interval: None,
        ..Default::default()
    };
    say(Said::At(near.screen, (x, y, x + w, y + h)));
    Some(cx.open_window(options, move |window, cx| {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
            #[cfg(target_os = "macos")]
            Ok(RawWindowHandle::AppKit(h)) => ce_platform::float(h.ns_view.as_ptr()),
            #[cfg(windows)]
            Ok(RawWindowHandle::Win32(h)) => ce_platform::float(h.hwnd.get() as _),
            _ => {}
        }
        cx.new(|_| Board::new(typing, scale))
    }))
}

/// The second copy's whole life.
pub fn run() {
    let app = gpui_kit::application();
    // On a Mac, an app with no Dock icon that isn't brought to the front.
    #[cfg(target_os = "macos")]
    let app = app.with_windowing(WindowingRequest::Headless);
    app.with_quit_mode(QuitMode::Explicit).run(|cx| {
        ce_platform::stay_responsive();
        let (tell, told) = async_channel::unbounded();
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                let _ = tell.send_blocking(from_line(&line));
            }
            // The app has gone.
            std::process::exit(0);
        });
        cx.spawn(async move |cx| {
            let mut window: Option<WindowHandle<Board>> = None;
            while let Ok(mut typing) = told.recv().await {
                // Only the newest matters.
                while let Ok(newer) = told.try_recv() {
                    typing = newer;
                }
                window = match (window, typing) {
                    (Some(w), Some(t)) => w
                        .update(cx, |board, _, cx| {
                            board.set(t);
                            cx.notify();
                        })
                        .is_ok()
                        .then_some(w),
                    (Some(w), None) => {
                        let _ = w.update(cx, |_, window, _| window.remove_window());
                        None
                    }
                    (None, Some(t)) => match cx.update(|cx| open(t, cx)) {
                        Some(opening) => match opening.await {
                            Ok(w) => Some(w),
                            // The app sees this copy end, and stops typing.
                            Err(_) => std::process::exit(1),
                        },
                        None => std::process::exit(1),
                    },
                    (None, None) => None,
                };
            }
        })
        .detach();
    });
}

#[cfg(test)]
mod tests {
    use super::{Click, Said, Typing, from_line, from_said, place, said_line, to_line};

    #[test]
    fn what_to_show_survives_the_pipe() {
        let words = vec!["the".into(), "I'm".into()];
        for (word, words, chosen) in [("th", words.clone(), None), ("th", words.clone(), Some(0)), ("th", words, Some(2)), ("a@b", vec![], Some(0)), ("", vec![], None)] {
            let t = Typing { row: 3, column: 12, capitals: true, more: false, locked: true, typed: 12, private: false, off: true, done: true, word: word.into(), words, chosen };
            assert_eq!(from_line(&to_line(&t)), Some(t));
        }
        assert_eq!(from_line("-"), None);
        let clicks = [Click::Key(3, 12), Click::Word(4), Click::Press, Click::Space, Click::Enter, Click::Delete(true), Click::Delete(false), Click::Capitals, Click::Along(true), Click::Jump(2), Click::Back, Click::Close];
        for s in clicks.map(Said::Click).into_iter().chain([Said::At(7, (-1920.0, 0.5, 3.0, 4.25))]) {
            assert_eq!(from_said(&said_line(s)), Some(s));
        }
        assert!(["", "key 4 0", "key", "jump x"].iter().all(|l| from_said(l).is_none()));
    }

    #[test]
    fn the_keyboard_never_covers_the_pointer_or_leaves_the_screen() {
        for (w, h) in [(1920.0, 1080.0), (1280.0, 720.0), (1512.0, 982.0), (1080.0, 1920.0)] {
            // A second screen, which needn't start at nothing.
            for (left, top) in [(0.0, 0.0), (-1920.0, 200.0)] {
                for i in 0..=20 {
                    for j in 0..=20 {
                        let pointer = (left + w * i as f32 / 20.0, top + h * j as f32 / 20.0);
                        let near = ce_platform::Near { screen: 0, pointer, room: (left, top, left + w, top + h - 48.0), height: h };
                        let s = super::scale(&near);
                        let (pw, ph) = (super::WIDTH * s, super::HEIGHT * s);
                        let (x, y) = place(&near, pw, ph);
                        assert!(x >= left && y >= top && x + pw <= left + w + 0.1 && y + ph <= top + h - 47.9, "{near:?} {x},{y}");
                        let over = pointer.0 > x && pointer.0 < x + pw && pointer.1 > y && pointer.1 < y + ph;
                        assert!(!over, "{near:?} {x},{y}");
                    }
                }
            }
        }
    }
}
