//! The petals you type with: a second copy of this program, which only draws.
//!
//! It never takes focus and clicks go through it. The app starts it once there's
//! a controller, so it opens at once, and tells it what to show a line at a time.

use std::f32::consts::{PI, TAU};
use std::io::{BufRead, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

use ce_core::{Typing, letter};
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
pub struct Petals {
    child: Option<(Child, Arc<Line>)>,
    tried: Option<Instant>,
    shown: Option<Typing>,
}

impl Petals {
    /// Starts the other copy if it isn't there, at most every few seconds.
    pub fn ready(&mut self) {
        if self.child.is_some() || self.tried.is_some_and(|t| t.elapsed().as_secs() < 3) {
            return;
        }
        self.tried = Some(Instant::now());
        let child = std::env::current_exe().and_then(|exe| {
            let mut c = Command::new(exe);
            c.arg("--petals").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
            ce_platform::detach(&mut c);
            c.spawn()
        });
        let mut child = match child {
            Ok(c) => c,
            Err(e) => return eprintln!("no petals: {e}"),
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

    /// Whether they can be seen, if they're wanted.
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

impl Drop for Petals {
    fn drop(&mut self) {
        if let Some((_, line)) = &self.child {
            line.set(|n| n.1 = true);
        }
    }
}

fn to_line(t: Typing) -> String {
    let yes = |b: bool| b as u8;
    format!("{} {} {} {} {} {} {} {} {}", t.stick.0, t.stick.1, t.petal.unwrap_or(8), yes(t.capitals), yes(t.symbols), yes(t.locked), t.typed, t.last.0, t.last.1)
}

fn from_line(line: &str) -> Option<Typing> {
    let n: Vec<f32> = line.split_whitespace().map(|w| w.parse().ok()).collect::<Option<_>>()?;
    let &[x, y, petal, capitals, symbols, locked, typed, p, s] = &n[..] else { return None };
    Some(Typing { stick: (x, y), petal: Some(petal as usize).filter(|p| *p < 8), capitals: capitals != 0.0, symbols: symbols != 0.0, locked: locked != 0.0, typed: typed as u32, last: (p as usize, s as usize) })
}

/// On a screen 1080 high.
pub const WIDTH: f32 = 500.0;
pub const HEIGHT: f32 = 552.0;
const INNER: f32 = 84.0;
const OUTER: f32 = 246.0;
/// Between the pointer and the petals, so what's being typed into shows.
const GAP: f32 = 36.0;

const GLASS: u32 = 0x17191e;
const CORAL: u32 = 0xFF6B4A;
/// The face buttons, left, top, right and bottom, in Xbox's colors.
const FACE: [(u32, u32); 4] = [(0x2f7de1, 0xffffff), (0xf6b91a, 0x17191e), (0xd93a3a, 0xffffff), (0x2f9e44, 0xffffff)];
const AROUND: [(f32, f32); 4] = [(-1.0, 0.0), (0.0, -1.0), (1.0, 0.0), (0.0, 1.0)];

pub struct Wheel {
    pub typing: Typing,
    pub scale: f32,
    /// 0 to 1 for each petal, easing towards the chosen one.
    pub lift: [f32; 8],
    /// 1 as a letter is typed, fading.
    pub flash: f32,
    last: Instant,
}

impl Wheel {
    pub fn new(typing: Typing, scale: f32) -> Self {
        Self { typing, scale, lift: [0.0; 8], flash: 0.0, last: Instant::now() }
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
        let ease = if still { 1.0 } else { 1.0 - (-step * 24.0).exp() };
        self.flash = if self.flash < 0.01 { 0.0 } else { self.flash * (1.0 - step * 9.0).max(0.0) };
        let mut moving = self.flash > 0.0;
        for (i, l) in self.lift.iter_mut().enumerate() {
            let to = if self.typing.petal == Some(i) { 1.0 } else { 0.0 };
            *l += (to - *l) * ease;
            if (to - *l).abs() < 0.005 {
                *l = to;
            }
            moving |= *l != to;
        }
        moving
    }
}

fn at(c: Point<Pixels>, r: f32, a: f32) -> Point<Pixels> {
    point(c.x + px(r * a.cos()), c.y + px(r * a.sin()))
}

fn angle(petal: usize) -> f32 {
    petal as f32 * TAU / 8.0 - PI / 2.0
}

fn petal(c: Point<Pixels>, i: usize, inner: f32, outer: f32) -> Option<gpui_kit::Path> {
    // The same gap all the way along.
    let edge = |r: f32| TAU / 16.0 - 3.0 / r;
    let mid = angle(i);
    let mut b = PathBuilder::fill();
    b.move_to(at(c, outer, mid - edge(outer)));
    b.arc_to(point(px(outer), px(outer)), px(0.), false, true, at(c, outer, mid + edge(outer)));
    b.line_to(at(c, inner, mid + edge(inner)));
    b.arc_to(point(px(inner), px(inner)), px(0.), false, false, at(c, inner, mid - edge(inner)));
    b.close();
    b.build().ok()
}

/// A letter, on its button's color as far as `lit`.
fn key(x: f32, y: f32, s: f32, text: impl Into<SharedString>, size: f32, slot: usize, lit: f32) -> Div {
    let d = 36.0 * s;
    let (back, front) = FACE[slot];
    div()
        .absolute()
        .left(px(x - d / 2.0))
        .top(px(y - d / 2.0))
        .size(px(d))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(size * s))
        .font_weight(FontWeight::SEMIBOLD)
        .bg(rgb(back).alpha(lit))
        .text_color(if lit > 0.5 { rgb(front) } else { rgb(0xffffff) })
        .child(text.into())
}

impl Render for Wheel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.ease(cx.reduce_motion()) {
            window.request_animation_frame();
        }
        let (t, s, lift, flash) = (self.typing, self.scale, self.lift, self.flash);
        let c = (WIDTH / 2.0 * s, WIDTH / 2.0 * s);
        let mut root = div().size_full().relative().child(
            canvas(
                |_, _, _| {},
                move |bounds: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
                    let c = point(bounds.origin.x + px(c.0), bounds.origin.y + px(c.1));
                    for (i, l) in lift.iter().enumerate() {
                        let outer = (OUTER - 10.0 + 8.0 * l) * s;
                        // A faint edge, to show on a dark window too.
                        if let Some(p) = petal(c, i, (INNER - 1.5) * s, outer + 1.5) {
                            window.paint_path(p, rgb(0xffffff).alpha(0.22));
                        }
                        if let Some(p) = petal(c, i, INNER * s, outer) {
                            window.paint_path(p, rgb(GLASS).alpha(0.94));
                        }
                        if *l > 0.01
                            && let Some(p) = petal(c, i, INNER * s, outer)
                        {
                            window.paint_path(p, rgb(0xffffff).alpha(0.16 * l));
                        }
                    }
                    let round = |r: f32, at: Point<Pixels>, color: Rgba| fill(Bounds { origin: point(at.x - px(r), at.y - px(r)), size: size(px(r * 2.0), px(r * 2.0)) }, color).corner_radii(px(r));
                    window.paint_quad(round((INNER - 8.0) * s, c, rgb(GLASS).alpha(0.94)));
                    // Where the stick points.
                    let (x, y) = t.stick;
                    let far = x.hypot(y);
                    if far > 0.12 {
                        let r = (INNER - 17.0) * s * far.min(1.0) / far;
                        window.paint_quad(round(6.0 * s, point(c.x + px(x * r), c.y + px(y * r)), rgb(CORAL)));
                    }
                },
            )
            .absolute()
            .size_full(),
        );
        for (i, l) in lift.iter().enumerate() {
            let a = angle(i);
            let r = (INNER + OUTER) / 2.0 + 6.0 + 4.0 * l;
            let spread = 27.0 + 5.0 * l;
            for (slot, (dx, dy)) in AROUND.iter().enumerate() {
                let hit = if t.last == (i, slot) { flash } else { 0.0 };
                let (x, y) = (c.0 + (r * a.cos() + dx * spread) * s, c.1 + (r * a.sin() + dy * spread) * s);
                root = root.child(key(x, y, s, letter(i, slot, t.capitals, t.symbols).to_string(), 23.0 + 3.0 * l + 6.0 * hit, slot, *l));
            }
        }
        // With the stick at rest the same buttons do these.
        if t.petal.is_none() {
            for (slot, says) in ["⌫", "×", "×", "␣"].into_iter().enumerate() {
                let (dx, dy) = AROUND[slot];
                root = root.child(key(c.0 + dx * 34.0 * s, c.1 + dy * 34.0 * s, s, says, 19.0, slot, 1.0));
            }
        }
        let layer = match (t.symbols, t.capitals, t.locked) {
            (true, _, true) => Some("Symbols locked"),
            (_, true, true) => Some("Capitals locked"),
            (true, _, _) => Some("Symbols"),
            (_, true, _) => Some("Capitals"),
            _ => None,
        };
        let says = |key: &'static str, does: &'static str| div().flex().gap(px(5.0 * s)).child(div().font_weight(FontWeight::BOLD).child(key)).child(div().text_color(rgb(0xc9ccd3)).child(does));
        let line = match layer {
            Some(l) => div().font_weight(FontWeight::BOLD).text_color(rgb(CORAL)).child(l),
            None => div().flex().gap(px(16.0 * s)).children([says("LB", "Delete"), says("RB", "Space"), says("LT", "123"), says("RT", "ABC"), says("Menu", "Enter")]),
        };
        root.child(
            div().absolute().bottom_0().w_full().flex().justify_center().child(
                div().px(px(16.0 * s)).py(px(7.0 * s)).rounded_full().bg(rgb(GLASS).alpha(0.94)).border_1().border_color(rgb(0xffffff).alpha(0.22)).text_size(px(15.0 * s)).text_color(rgb(0xffffff)).child(line),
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
        for petal in [None, Some(0), Some(7)] {
            let t = Typing { stick: (-0.123, 1.0), petal, capitals: true, symbols: false, locked: true, typed: 12, last: (7, 3) };
            assert_eq!(from_line(&to_line(t)), Some(t));
        }
        assert_eq!(from_line("-"), None);
    }

    #[test]
    fn the_petals_never_cover_the_pointer_or_leave_the_screen() {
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
