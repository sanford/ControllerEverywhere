//! The spiral you type with: a second copy of this program, which only draws.
//!
//! It never takes focus and clicks go through it. The app starts it once there's
//! a controller, so it opens at once, and tells it what to show a line at a time.

use std::f32::consts::{PI, TAU};
use std::io::{BufRead, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

use ce_core::{NUMBERS, PLACES, SYMBOLS, TURN, Typing, letter};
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

/// The app's side.
#[derive(Default)]
pub struct Spiral {
    child: Option<(Child, Arc<Line>)>,
    tried: Option<Instant>,
    shown: Option<Typing>,
}

impl Spiral {
    /// Starts the other copy if it isn't there, at most every few seconds.
    pub fn ready(&mut self) {
        if self.child.is_some() || self.tried.is_some_and(|t| t.elapsed().as_secs() < 3) {
            return;
        }
        self.tried = Some(Instant::now());
        let child = std::env::current_exe().and_then(|exe| {
            let mut c = Command::new(exe);
            c.arg("--spiral").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
            ce_platform::detach(&mut c);
            c.spawn()
        });
        let mut child = match child {
            Ok(c) => c,
            Err(e) => return eprintln!("no spiral: {e}"),
        };
        let Some(mut pipe) = child.stdin.take() else { return };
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
        self.shown = typing;
        line.set(|n| n.0 = Some(typing.map_or("-".into(), to_line)))
    }
}

impl Drop for Spiral {
    fn drop(&mut self) {
        if let Some((_, line)) = &self.child {
            line.set(|n| n.1 = true);
        }
    }
}

fn to_line(t: Typing) -> String {
    format!("{} {} {} {}", t.place, t.capitals as u8, t.locked as u8, t.typed)
}

fn from_line(line: &str) -> Option<Typing> {
    let n: Vec<u32> = line.split_whitespace().map(|w| w.parse().ok()).collect::<Option<_>>()?;
    let &[place, capitals, locked, typed] = &n[..] else { return None };
    Some(Typing { place: place as usize % PLACES, capitals: capitals != 0, locked: locked != 0, typed })
}

/// On a screen 1080 high.
pub const WIDTH: f32 = 624.0;
pub const HEIGHT: f32 = 710.0;
/// Where the spiral starts, and how much further out a turn takes it.
const START: f32 = 98.0;
const WIDER: f32 = 47.0;
/// Between the pointer and the spiral, so what's being typed into shows.
const GAP: f32 = 36.0;

const GLASS: u32 = 0x17191e;
const CORAL: u32 = 0xFF6B4A;
/// The numbers' part of the spiral, and the symbols'.
const BLUE: u32 = 0x27496f;
const PURPLE: u32 = 0x3f3155;

pub struct Wheel {
    pub typing: Typing,
    pub scale: f32,
    /// Where the light is, easing along the spiral to the letter.
    pub glow: f32,
    /// 1 as a letter is typed, fading.
    pub flash: f32,
    last: Instant,
}

impl Wheel {
    pub fn new(typing: Typing, scale: f32) -> Self {
        Self { typing, scale, glow: typing.place as f32, flash: 0.0, last: Instant::now() }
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
        let (to, all) = (self.typing.place as f32, PLACES as f32);
        let left = (to - self.glow + all / 2.0).rem_euclid(all) - all / 2.0;
        // From the last to the first it would cross everything, so it jumps.
        if still || left.abs() < 0.01 || (to - self.glow).abs() > all / 2.0 {
            self.glow = to;
        } else {
            self.glow += left * (1.0 - (-step * 30.0).exp());
        }
        self.glow != to || self.flash > 0.0
    }
}

/// A place on the spiral, from its middle.
fn on_spiral(place: f32) -> (f32, f32) {
    let (a, r) = (place / TURN as f32 * TAU - PI / 2.0, START + WIDER * place / TURN as f32);
    (r * a.cos(), r * a.sin())
}

fn label(x: f32, y: f32, d: f32, text: impl Into<SharedString>, size: f32) -> Div {
    div().absolute().left(px(x - d / 2.0)).top(px(y - d / 2.0)).size(px(d)).flex().items_center().justify_center().text_size(px(size)).line_height(px(size * 1.2)).child(text.into())
}

/// A button by its place and color on an Xbox controller, and what it does.
fn hint(s: f32, name: &'static str, (back, front): (u32, u32), does: &'static str) -> Div {
    let button = div().font_weight(FontWeight::BOLD);
    let button = button.h(px(22.0 * s)).min_w(px(22.0 * s)).when(name.len() > 1, |b| b.px(px(8.0 * s))).rounded_full().flex().items_center().justify_center().text_size(px(13.0 * s)).bg(rgb(back)).text_color(rgb(front));
    div().flex().items_center().gap(px(6.0 * s)).child(button.child(name)).child(div().text_color(rgb(0xd5d8de)).child(does))
}

impl Render for Wheel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.ease(cx.reduce_motion()) {
            window.request_animation_frame();
        }
        let (t, s, glow, flash) = (self.typing, self.scale, self.glow, self.flash);
        let c = WIDTH / 2.0 * s;
        let mut root = div().size_full().relative().text_color(rgb(0xffffff)).child(
            canvas(
                |_, _, _| {},
                move |bounds: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
                    let at = |(x, y): (f32, f32)| point(bounds.origin.x + px(c + x * s), bounds.origin.y + px(c + y * s));
                    let round = |r: f32, p: (f32, f32), color: Rgba| {
                        let (p, r) = (at(p), px(r * s));
                        fill(Bounds { origin: point(p.x - r, p.y - r), size: size(r * 2.0, r * 2.0) }, color).corner_radii(r)
                    };
                    let edge = WIDTH / 2.0 - 1.0;
                    // A faint edge, to show on a dark window too.
                    window.paint_quad(round(edge, (0.0, 0.0), rgb(0xffffff).alpha(0.22)));
                    window.paint_quad(round(edge - 1.5, (0.0, 0.0), rgb(GLASS)));
                    // The track the letters are on.
                    // Letters, numbers and symbols each in a shade of their own.
                    for (from, to, shade) in [(0, NUMBERS, 0x343841), (NUMBERS, SYMBOLS, BLUE), (SYMBOLS, PLACES, PURPLE)] {
                        let mut track = PathBuilder::stroke(px(38.0 * s));
                        let (from, to) = (from * 6, to * 6);
                        for i in from..=to {
                            let p = at(on_spiral((i as f32 - 3.0) / 6.0));
                            if i == from { track.move_to(p) } else { track.line_to(p) }
                        }
                        if let Ok(track) = track.build() {
                            window.paint_path(track, rgb(shade));
                        }
                    }
                    window.paint_quad(round(22.0 + 4.0 * flash, on_spiral(glow), rgb(CORAL)));
                },
            )
            .absolute()
            .size_full(),
        );
        for i in 0..PLACES {
            let (x, y) = on_spiral(i as f32);
            // Swells as the light comes near.
            let near = (1.0 - (i as f32 - glow).abs()).max(0.0);
            let l = label(c + x * s, c + y * s, 44.0 * s, letter(i, t.capitals).to_string(), (21.0 + 7.0 * near) * s);
            root = root.child(l.font_weight(FontWeight::SEMIBOLD).text_color(if near > 0.5 { rgb(GLASS) } else { rgb(0xffffff) }));
        }
        let layer = t.capitals.then_some(if t.locked { "Capitals locked" } else { "Capitals" });
        // Large in the middle, to read from the couch.
        root = root.child(label(c, c - if layer.is_some() { 8.0 * s } else { 0.0 }, 130.0 * s, letter(t.place, t.capitals).to_string(), (66.0 + 8.0 * flash) * s).font_weight(FontWeight::BOLD));
        if let Some(l) = layer {
            root = root.child(label(c, c + 44.0 * s, 130.0 * s, l, 13.0 * s).text_color(rgb(CORAL)).font_weight(FontWeight::BOLD));
        }
        let row = |hints: [Div; 4]| div().flex().justify_center().gap(px(22.0 * s)).children(hints);
        root.child(
            div().absolute().bottom_0().w_full().flex().justify_center().child(
                div()
                    .h(px(76.0 * s))
                    .px(px(24.0 * s))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(px(7.0 * s))
                    .rounded(px(22.0 * s))
                    .bg(rgb(GLASS))
                    .border_1()
                    .border_color(rgb(0xffffff).alpha(0.22))
                    .text_size(px(16.0 * s))
                    .child(row([
                        hint(s, "A", (0x2f9e44, 0xffffff), "Type"),
                        hint(s, "X", (0x2f7de1, 0xffffff), "Delete"),
                        hint(s, "Y", (0xf6b91a, 0x17191e), "Space"),
                        hint(s, "B", (0xd93a3a, 0xffffff), "Close"),
                    ]))
                    .child(row([hint(s, "LT", (BLUE, 0xffffff), "Numbers"), hint(s, "RT", (PURPLE, 0xffffff), "Symbols"), hint(s, "LB", (0x343841, 0xffffff), "Capitals"), hint(s, "Menu", (0x343841, 0xffffff), "Enter")])),
            ),
        )
    }
}

/// By the shorter side, so there's room beside the pointer on a tall screen.
fn scale(near: &ce_platform::Near) -> f32 {
    (near.height.min(near.room.2 - near.room.0) / 1080.0).clamp(0.7, 2.0)
}

/// Below the pointer, or above it or beside it when there's no room.
fn place(near: &ce_platform::Near, w: f32, h: f32) -> (f32, f32) {
    let ((x, y), (left, top, right, bottom)) = (near.pointer, near.room);
    let inside = |v: f32, from: f32, to: f32| v.min(to).max(from);
    let mid = inside(x - w / 2.0, left, right - w);
    if y + GAP + h <= bottom {
        (mid, y + GAP)
    } else if y - GAP - h >= top {
        (mid, inside(y - GAP - h, top, bottom - h))
    } else {
        let beside = if x + GAP + w <= right { x + GAP } else { x - GAP - w };
        (inside(beside, left, right - w), inside(y - h / 2.0, top, bottom - h))
    }
}

fn open(typing: Typing, cx: &mut App) -> Option<impl Future<Output = Result<WindowHandle<Wheel>>> + use<>> {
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
    Some(cx.open_window(options, move |window, cx| {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
            #[cfg(target_os = "macos")]
            Ok(RawWindowHandle::AppKit(h)) => ce_platform::float(h.ns_view.as_ptr()),
            #[cfg(windows)]
            Ok(RawWindowHandle::Win32(h)) => ce_platform::float(h.hwnd.get() as _),
            _ => {}
        }
        cx.new(|_| Wheel::new(typing, scale))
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
            let mut window: Option<WindowHandle<Wheel>> = None;
            while let Ok(mut typing) = told.recv().await {
                // Only the newest matters.
                while let Ok(newer) = told.try_recv() {
                    typing = newer;
                }
                window = match (window, typing) {
                    (Some(w), Some(t)) => w
                        .update(cx, |wheel, _, cx| {
                            wheel.set(t);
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
    use super::{Typing, from_line, place, to_line};

    #[test]
    fn what_to_show_survives_the_pipe() {
        for place in [0, 67] {
            let t = Typing { place, capitals: true, locked: true, typed: 12 };
            assert_eq!(from_line(&to_line(t)), Some(t));
        }
        assert_eq!(from_line("-"), None);
    }

    #[test]
    fn the_spiral_never_covers_the_pointer_or_leaves_the_screen() {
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
