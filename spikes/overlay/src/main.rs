//! Phase 0.3 probe: a see-through petal menu over whatever app is in front.
//!
//! It must never take focus, and clicks must pass through it.
//! Left stick points at a petal; A picks it. Hold View/Back for a second to
//! quit. Every half second it checks which app is in front, and says so if
//! that ever becomes this one.
//!
//!   overlay [seconds] [--let-windows-react]    default 120
//!
//! Windows turns controller presses into "gamepad keys" that move around its
//! own menus. This swallows them while it runs, unless told not to.

use std::f32::consts::{PI, TAU};
use std::ffi::CStr;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, PathBuilder, Pixels, Point, Render, Window, WindowBackgroundAppearance, WindowBounds,
    WindowKind, WindowOptions, canvas, div, point, prelude::*, px, rgb, size,
};
use sdl3_sys::everything::*;

const SIDE: f32 = 520.0;
const INNER: f32 = 78.0;
const OUTER: f32 = 240.0;
const PETALS: [&str; 8] = ["Keyboard", "Volume", "Apps", "Copy", "Paste", "Undo", "Media", "Settings"];

/// Keeps Windows' own menus from also reacting to the controller.
///
/// Needs no admin rights and changes no settings: it ends with the program.
/// It can't see keys going to a window that runs as administrator.
#[cfg(target_os = "windows")]
mod quiet {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// VK_GAMEPAD_A to VK_GAMEPAD_RIGHT_THUMBSTICK_LEFT.
    const FIRST: u32 = 0xC3;
    const COUNT: usize = 0xDA - 0xC3 + 1;
    static SEEN: [AtomicU32; COUNT] = [const { AtomicU32::new(0) }; COUNT];
    static LET_THROUGH: AtomicBool = AtomicBool::new(false);

    unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            // SAFETY: Windows passes this struct for HC_ACTION.
            let vk = unsafe { (*(l as *const KBDLLHOOKSTRUCT)).vkCode };
            if let Some(n) = vk.checked_sub(FIRST).and_then(|i| SEEN.get(i as usize)) {
                if w as u32 == WM_KEYDOWN || w as u32 == WM_SYSKEYDOWN {
                    n.fetch_add(1, Relaxed);
                }
                if !LET_THROUGH.load(Relaxed) {
                    return 1;
                }
            }
        }
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, w, l) }
    }

    /// On a thread of its own, so a slow frame never delays anyone's typing.
    pub fn start(let_through: bool) {
        LET_THROUGH.store(let_through, Relaxed);
        std::thread::spawn(|| unsafe {
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), GetModuleHandleW(std::ptr::null()), 0);
            println!("watching for gamepad keys: {}", !hook.is_null());
            let mut m: MSG = std::mem::zeroed();
            while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {}
        });
    }

    pub fn report() {
        let what = if LET_THROUGH.load(Relaxed) { "seen and let through" } else { "stopped" };
        let keys: Vec<_> = SEEN.iter().enumerate().map(|(i, n)| (i, n.load(Relaxed))).filter(|k| k.1 > 0).collect();
        println!("gamepad keys {what}: {}", keys.iter().map(|k| k.1).sum::<u32>());
        for (i, n) in keys {
            println!("  0x{:X}: {n}", FIRST as usize + i);
        }
    }
}

struct Menu {
    stick: (f32, f32),
    chosen: Option<usize>,
    /// 0 to 1 for each petal, easing towards the chosen one.
    lift: [f32; 8],
    said: String,
    back_since: Option<Instant>,
    last: Instant,
    started: Instant,
    limit: Duration,
    frames: u32,
    slowest: Duration,
    front: String,
    took_focus: u32,
    checked: Instant,
}

#[cfg(target_os = "macos")]
fn front_app() -> (String, bool) {
    use objc2_app_kit::{NSRunningApplication, NSWorkspace};
    let front = NSWorkspace::sharedWorkspace().frontmostApplication();
    let name = front.as_ref().and_then(|a| a.localizedName()).map(|n| n.to_string()).unwrap_or_default();
    let ours = front.is_some_and(|a| a.processIdentifier() == NSRunningApplication::currentApplication().processIdentifier());
    (name, ours)
}
#[cfg(target_os = "windows")]
fn front_app() -> (String, bool) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    // SAFETY: plain queries; the buffer and its length match.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return ("unknown".into(), false);
        }
        let (mut path, mut len) = ([0u16; 1024], 1024);
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) != 0;
        CloseHandle(process);
        let path = String::from_utf16_lossy(&path[..if ok { len as usize } else { 0 }]);
        (path.rsplit('\\').next().unwrap_or_default().into(), pid == std::process::id())
    }
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn front_app() -> (String, bool) {
    ("unknown".into(), false)
}

/// GPUI has no setting for this on macOS, so it's asked of the window itself.
#[cfg(target_os = "macos")]
fn let_clicks_through(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
    let RawWindowHandle::AppKit(h) = handle.as_raw() else { return };
    // SAFETY: GPUI's live view, used on the main thread it was made on.
    let view = unsafe { h.ns_view.cast::<objc2_app_kit::NSView>().as_ref() };
    if let Some(w) = view.window() {
        w.setIgnoresMouseEvents(true);
        println!("clicks pass through: {}, can take focus now: {}", w.ignoresMouseEvents(), w.isKeyWindow());
    }
}
/// Nor on Windows, where a click on the window would also bring it to the front.
#[cfg(target_os = "windows")]
fn let_clicks_through(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
    let RawWindowHandle::Win32(h) = handle.as_raw() else { return };
    let hwnd = h.hwnd.get() as *mut core::ffi::c_void;
    let want = WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE;
    // SAFETY: GPUI's live window, used on the thread it was made on.
    unsafe {
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, GetWindowLongPtrW(hwnd, GWL_EXSTYLE) | want as isize);
        SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        // GPUI leaves a title bar style on, which draws a thin line along the top.
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) & !(WS_CAPTION as isize) | WS_POPUP as isize;
        SetWindowLongPtrW(hwnd, GWL_STYLE, style);
        SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        let now = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        println!("clicks pass through: {}, can take focus now: {}", now & want == want, GetForegroundWindow() == hwnd);
    }
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn let_clicks_through(_: &Window) {}

impl Menu {
    /// Reads the controller and moves the animation on. False when it's over.
    fn tick(&mut self) -> bool {
        let now = Instant::now();
        let step = now - self.last;
        self.last = now;
        unsafe {
            let mut e = SDL_Event::default();
            while SDL_PollEvent(&mut e) {
                match SDL_EventType(e.r#type) {
                    SDL_EVENT_QUIT => return false,
                    SDL_EVENT_GAMEPAD_ADDED => {
                        let g = SDL_OpenGamepad(e.gdevice.which);
                        if !g.is_null() {
                            println!("Controller: {}", CStr::from_ptr(SDL_GetGamepadName(g)).to_string_lossy());
                        }
                    }
                    SDL_EVENT_GAMEPAD_REMOVED => self.stick = (0.0, 0.0),
                    SDL_EVENT_GAMEPAD_AXIS_MOTION => {
                        let v = e.gaxis.value as f32 / 32767.0;
                        match SDL_GamepadAxis(e.gaxis.axis as i32) {
                            SDL_GAMEPAD_AXIS_LEFTX => self.stick.0 = v,
                            SDL_GAMEPAD_AXIS_LEFTY => self.stick.1 = v,
                            _ => {}
                        }
                    }
                    SDL_EVENT_GAMEPAD_BUTTON_DOWN | SDL_EVENT_GAMEPAD_BUTTON_UP => {
                        match SDL_GamepadButton(e.gbutton.button as i32) {
                            SDL_GAMEPAD_BUTTON_SOUTH if e.gbutton.down => {
                                if let Some(i) = self.chosen {
                                    self.said = PETALS[i].into();
                                    println!("picked {} with {} in front", PETALS[i], self.front);
                                }
                            }
                            SDL_GAMEPAD_BUTTON_BACK => self.back_since = e.gbutton.down.then_some(now),
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
        }
        let (x, y) = self.stick;
        let tilt = x.hypot(y);
        // Harder to leave than to enter, so a petal doesn't flicker at the edge.
        self.chosen = if tilt > if self.chosen.is_some() { 0.35 } else { 0.5 } {
            let turn = (y.atan2(x) + PI / 2.0).rem_euclid(TAU);
            let nearest = (turn / (TAU / 8.0)).round() as usize % 8;
            let off = |i: usize| (turn - i as f32 * TAU / 8.0 + PI).rem_euclid(TAU) - PI;
            Some(self.chosen.filter(|&i| off(i).abs() < TAU / 16.0 + 0.12).unwrap_or(nearest))
        } else {
            None
        };
        let ease = 1.0 - (-step.as_secs_f32() * 22.0).exp();
        for (i, l) in self.lift.iter_mut().enumerate() {
            let to = if self.chosen == Some(i) { 1.0 } else { 0.0 };
            *l += (to - *l) * ease;
        }
        if now - self.checked > Duration::from_millis(500) {
            self.checked = now;
            let (name, ours) = front_app();
            if ours {
                self.took_focus += 1;
                println!("PROBLEM: the overlay is in front");
            }
            if name != self.front {
                println!("in front: {name}");
                self.front = name;
            }
        }
        now - self.started < self.limit && self.back_since.is_none_or(|t| now - t < Duration::from_secs(1))
    }
}

fn at(c: Point<Pixels>, r: f32, a: f32) -> Point<Pixels> {
    point(c.x + px(r * a.cos()), c.y + px(r * a.sin()))
}

fn petal(c: Point<Pixels>, i: usize, lift: f32) -> Option<gpui::Path> {
    let (mid, gap) = (i as f32 * TAU / 8.0 - PI / 2.0, 0.022);
    let (from, to) = (mid - TAU / 16.0 + gap, mid + TAU / 16.0 - gap);
    let (inner, outer) = (INNER, OUTER - 14.0 + 14.0 * lift);
    let mut b = PathBuilder::fill();
    b.move_to(at(c, outer, from));
    b.arc_to(point(px(outer), px(outer)), px(0.), false, true, at(c, outer, to));
    b.line_to(at(c, inner, to));
    b.arc_to(point(px(inner), px(inner)), px(0.), false, false, at(c, inner, from));
    b.close();
    b.build().ok()
}

impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let start = Instant::now();
        if !self.tick() {
            println!("\n===== SUMMARY =====");
            println!("ran {:.0}s, {} frames, slowest frame's work {:.1} ms", self.started.elapsed().as_secs_f32(), self.frames, self.slowest.as_secs_f32() * 1000.0);
            println!("took focus: {}", if self.took_focus == 0 { "never".into() } else { format!("{} times", self.took_focus) });
            #[cfg(target_os = "windows")]
            quiet::report();
            cx.quit();
        }
        window.request_animation_frame();
        self.frames += 1;
        let (lift, stick) = (self.lift, self.stick);
        let mut root = div().size_full().relative().child(
            canvas(
                |_, _, _| {},
                move |bounds: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
                    let c = bounds.center();
                    for (i, l) in lift.iter().enumerate() {
                        if let Some(p) = petal(c, i, *l) {
                            window.paint_path(p, rgb(0x14161c).alpha(0.80));
                        }
                        if *l > 0.01 {
                            if let Some(p) = petal(c, i, *l) {
                                window.paint_path(p, rgb(0x4c8dff).alpha(0.92 * *l));
                            }
                        }
                    }
                    // Where the stick points.
                    let dot = point(c.x + px(stick.0 * (INNER - 22.0)), c.y + px(stick.1 * (INNER - 22.0)));
                    let r = px(9.);
                    window.paint_quad(gpui::fill(Bounds { origin: point(dot.x - r, dot.y - r), size: size(r * 2., r * 2.) }, rgb(0xffffff).alpha(0.9)).corner_radii(r));
                },
            )
            .absolute()
            .size_full(),
        );
        for (i, name) in PETALS.iter().enumerate() {
            let a = i as f32 * TAU / 8.0 - PI / 2.0;
            let r = (INNER + OUTER) / 2.0 + 6.0 * lift[i];
            let (w, h) = (110.0, 28.0);
            root = root.child(
                div()
                    .absolute()
                    .left(px(SIDE / 2.0 + r * a.cos() - w / 2.0))
                    .top(px(SIDE / 2.0 + r * a.sin() - h / 2.0))
                    .w(px(w))
                    .h(px(h))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(17.))
                    .text_color(rgb(0xffffff))
                    .child(*name),
            );
        }
        if !self.said.is_empty() {
            root = root.child(
                div().absolute().bottom_0().w_full().flex().justify_center().child(
                    div().px_3().py_1().rounded_md().bg(rgb(0x14161c).alpha(0.85)).text_color(rgb(0xffffff)).child(format!("Picked {}", self.said)),
                ),
            );
        }
        self.slowest = self.slowest.max(start.elapsed());
        root
    }
}

fn main() {
    let limit = Duration::from_secs(std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(120));
    unsafe {
        SDL_SetHint(SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS, c"1".as_ptr());
        SDL_SetHint(SDL_HINT_JOYSTICK_MFI, c"0".as_ptr());
        SDL_SetHint(SDL_HINT_JOYSTICK_HIDAPI_STEAM, c"1".as_ptr());
        if !SDL_Init(SDL_INIT_GAMEPAD) {
            println!("SDL could not start: {}", CStr::from_ptr(SDL_GetError()).to_string_lossy());
            std::process::exit(1);
        }
    }
    #[cfg(target_os = "windows")]
    quiet::start(std::env::args().any(|a| a == "--let-windows-react"));
    println!("Left stick points, A picks. Hold View/Back for a second to quit. Ends by itself after {}s.", limit.as_secs());
    println!("in front before opening: {}", front_app().0);
    // "Headless" on a Mac is an app with no Dock icon that isn't brought to the
    // front at launch. Its windows still show. Elsewhere they wouldn't.
    let app = gpui_platform::application();
    #[cfg(target_os = "macos")]
    let app = app.with_windowing(gpui::WindowingRequest::Headless);
    app.run(move |cx: &mut App| {
        let Some(screen) = cx.primary_display() else { return cx.quit() };
        let s = size(px(SIDE), px(SIDE));
        let c = screen.bounds().center();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds { origin: point(c.x - s.width / 2., c.y - s.height / 2.), size: s })),
            display_id: Some(screen.id()),
            titlebar: None,
            window_background: WindowBackgroundAppearance::Transparent,
            focus: false,
            show: true,
            kind: WindowKind::PopUp,
            is_movable: false,
            inactive_frame_interval: None,
            ..Default::default()
        };
        let opened = cx.open_window(options, move |window, cx| {
            let_clicks_through(window);
            let now = Instant::now();
            cx.new(|_| Menu {
                stick: (0.0, 0.0),
                chosen: None,
                lift: [0.0; 8],
                said: String::new(),
                back_since: None,
                last: now,
                started: now,
                limit,
                frames: 0,
                slowest: Duration::ZERO,
                front: String::new(),
                took_focus: 0,
                checked: now,
            })
        });
        cx.spawn(async move |cx| {
            if let Err(e) = opened.await {
                println!("couldn't open the overlay: {e}");
                let _ = cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}
