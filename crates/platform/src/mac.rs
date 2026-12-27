//! macOS. Events are sent as if from hardware, the route that reached every
//! prompt in `docs/test-runs/0.4-macos.md`.

use std::ffi::c_void;
use std::time::{Duration, Instant};

use ce_core::{Hold, Tap};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Point {
    x: f64,
    y: f64,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect {
    origin: Point,
    size: Point,
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    static kAXTrustedCheckOptionPrompt: *const c_void;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
    fn CGEventSourceCreate(state: i32) -> *mut c_void;
    fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
    fn CGEventCreate(source: *const c_void) -> *mut c_void;
    fn CGEventGetLocation(event: *const c_void) -> Point;
    fn CGEventCreateMouseEvent(source: *const c_void, kind: u32, at: Point, button: u32) -> *mut c_void;
    fn CGEventCreateKeyboardEvent(source: *const c_void, key: u16, down: bool) -> *mut c_void;
    fn CGEventCreateScrollWheelEvent2(source: *const c_void, units: u32, count: u32, w1: i32, w2: i32, w3: i32) -> *mut c_void;
    fn CGEventSetIntegerValueField(event: *mut c_void, field: u32, value: i64);
    fn CGEventKeyboardSetUnicodeString(event: *mut c_void, length: std::ffi::c_ulong, string: *const u16);
    fn CGEventSetFlags(event: *mut c_void, flags: u64);
    fn CGEventPost(tap: u32, event: *const c_void);
    fn CGGetDisplaysWithPoint(at: Point, max: u32, displays: *mut u32, count: *mut u32) -> i32;
    fn CGMainDisplayID() -> u32;
    fn CGDisplayBounds(display: u32) -> Rect;
    static kCGWindowLayer: *const c_void;
    static kCGWindowOwnerPID: *const c_void;
    static kCGWindowBounds: *const c_void;
    fn CGWindowListCopyWindowInfo(options: u32, relative_to: u32) -> *const c_void;
    fn CGRectMakeWithDictionaryRepresentation(dictionary: *const c_void, rect: *mut Rect) -> bool;
}
#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOHIDCheckAccess(request: u32) -> u32;
    fn IOHIDRequestAccess(request: u32) -> bool;
    fn IOServiceMatching(name: *const std::ffi::c_char) -> *mut c_void;
    fn IOServiceGetMatchingService(port: u32, matching: *const c_void) -> u32;
    fn IOObjectRelease(object: u32) -> i32;
}
/// `kIOHIDRequestTypeListenEvent`.
const LISTEN: u32 = 1;
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> bool;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: *const c_void;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFDictionaryCreate(alloc: *const c_void, keys: *const *const c_void, values: *const *const c_void, n: isize, k: *const c_void, v: *const c_void) -> *const c_void;
    fn CFRelease(object: *const c_void);
    fn CFStringCreateWithCString(alloc: *const c_void, text: *const std::ffi::c_char, encoding: u32) -> *const c_void;
    fn CFNumberCreate(alloc: *const c_void, kind: isize, value: *const c_void) -> *const c_void;
    fn CFDictionarySetValue(dictionary: *mut c_void, key: *const c_void, value: *const c_void);
    fn CFArrayGetCount(array: *const c_void) -> isize;
    fn CFArrayGetValueAtIndex(array: *const c_void, i: isize) -> *const c_void;
    fn CFDictionaryGetValue(dictionary: *const c_void, key: *const c_void) -> *const c_void;
    fn CFNumberGetValue(number: *const c_void, kind: isize, value: *mut c_void) -> bool;
    fn CFURLCreateFromFileSystemRepresentation(alloc: *const c_void, path: *const u8, length: isize, folder: bool) -> *const c_void;
    fn CFBundleCopyInfoDictionaryForURL(url: *const c_void) -> *const c_void;
    fn CFStringCreateWithBytes(alloc: *const c_void, bytes: *const u8, length: isize, encoding: u32, external: bool) -> *const c_void;
    fn CFStringGetCString(string: *const c_void, buffer: *mut std::ffi::c_char, size: isize, encoding: u32) -> bool;
    fn CFGetTypeID(object: *const c_void) -> usize;
    fn CFStringGetTypeID() -> usize;
}
#[link(name = "Foundation", kind = "framework")]
unsafe extern "C" {}
#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const std::ffi::c_char) -> *mut c_void;
    fn sel_registerName(name: *const std::ffi::c_char) -> *mut c_void;
    fn objc_msgSend();
}

const CLICK_STATE: u32 = 1;
const AUTOREPEAT: u32 = 8;
const COMMAND: u64 = 0x0010_0000;
const COMMAND_KEY: u16 = 55;
const DOUBLE_CLICK: Duration = Duration::from_millis(500);

/// Mouse button number, and the kinds for down, up and dragged.
fn mouse_button(h: Hold) -> Option<(u32, u32, u32, u32)> {
    match h {
        Hold::LeftClick => Some((0, 1, 2, 6)),
        Hold::RightClick => Some((1, 3, 4, 7)),
        Hold::MiddleClick => Some((2, 25, 26, 27)),
        _ => None,
    }
}

fn key(h: Hold) -> u16 {
    match h {
        Hold::Enter => 36,
        Hold::Backspace => 51,
        Hold::Left => 123,
        Hold::Right => 124,
        Hold::Down => 125,
        Hold::Up => 126,
        Hold::LeftClick | Hold::RightClick | Hold::MiddleClick => unreachable!("a mouse button"),
    }
}

/// Posts what `make` makes of an event source, once `change` has had it.
fn post(make: impl FnOnce(*const c_void) -> *mut c_void, change: impl FnOnce(*mut c_void)) {
    // SAFETY: made, posted and let go here.
    unsafe {
        let source = CGEventSourceCreate(1);
        let e = make(source);
        if !e.is_null() {
            change(e);
            CGEventPost(0, e);
            CFRelease(e);
        }
        if !source.is_null() {
            CFRelease(source);
        }
    }
}

fn mouse(kind: u32, at: Point, button: u32, clicks: i64) {
    post(
        |s| unsafe { CGEventCreateMouseEvent(s, kind, at, button) },
        |e| {
            if clicks > 0 {
                unsafe { CGEventSetIntegerValueField(e, CLICK_STATE, clicks) }
            }
        },
    );
}

fn keyboard(code: u16, down: bool, repeat: bool, flags: Option<u64>) {
    post(
        |s| unsafe { CGEventCreateKeyboardEvent(s, code, down) },
        |e| unsafe {
            if repeat {
                CGEventSetIntegerValueField(e, AUTOREPEAT, 1);
            }
            if let Some(f) = flags {
                CGEventSetFlags(e, f);
            }
        },
    );
}

fn pointer() -> Point {
    // SAFETY: an event made to read where the pointer is, then let go.
    unsafe {
        let e = CGEventCreate(std::ptr::null());
        if e.is_null() {
            return Point::default();
        }
        let p = CGEventGetLocation(e);
        CFRelease(e);
        p
    }
}

fn on_a_display(p: Point) -> bool {
    let (mut id, mut n) = (0, 0);
    unsafe { CGGetDisplaysWithPoint(p, 1, &mut id, &mut n) == 0 && n > 0 }
}

#[derive(Default)]
pub struct Output {
    /// Where we put the pointer, finer than it's reported.
    at: Point,
    /// The mouse button held, for a move to be its drag.
    dragging: Option<Hold>,
    last_click: Option<(Hold, Instant, Point, i64)>,
    scroll: Point,
    scale: Option<(f64, Instant)>,
}

impl Output {
    pub fn new() -> Self {
        Self::default()
    }

    /// Points here for each on a screen 1080 high.
    fn scale(&mut self) -> f64 {
        match self.scale {
            Some((s, at)) if at.elapsed() < Duration::from_secs(5) => s,
            _ => {
                let h = unsafe { CGDisplayBounds(CGMainDisplayID()) }.size.y;
                let s = if h > 0.0 { (h / 1080.0).clamp(0.6, 3.0) } else { 1.0 };
                self.scale = Some((s, Instant::now()));
                s
            }
        }
    }

    pub fn move_by(&mut self, dx: f32, dy: f32) {
        let real = pointer();
        // Moved by something else, a mouse for one: go on from there.
        if (real.x - self.at.x).abs() > 1.5 || (real.y - self.at.y).abs() > 1.5 {
            self.at = real;
        }
        let s = self.scale();
        let (x, y) = (self.at.x + dx as f64 * s, self.at.y + dy as f64 * s);
        // Off the edge one way, it still slides along it the other.
        let to = [Point { x, y }, Point { x, y: self.at.y }, Point { x: self.at.x, y }].into_iter().find(|p| on_a_display(*p));
        let Some(to) = to else { return };
        self.at = to;
        let (kind, button) = self.dragging.and_then(mouse_button).map_or((5, 0), |b| (b.3, b.0));
        mouse(kind, to, button, 0);
    }

    pub fn scroll(&mut self, dx: f32, dy: f32) {
        self.scroll.x += dx as f64;
        self.scroll.y += dy as f64;
        let (x, y) = (self.scroll.x.trunc(), self.scroll.y.trunc());
        if x != 0.0 || y != 0.0 {
            self.scroll.x -= x;
            self.scroll.y -= y;
            // In pixels. Up and left are positive here.
            post(|s| unsafe { CGEventCreateScrollWheelEvent2(s, 0, 2, -y as i32, -x as i32, 0) }, |_| {});
        }
    }

    pub fn hold(&mut self, what: Hold, down: bool) {
        let Some((button, press, lift, _)) = mouse_button(what) else { return keyboard(key(what), down, false, None) };
        let (at, now) = (pointer(), Instant::now());
        if down {
            let again = self.last_click.filter(|(h, t, p, _)| *h == what && now - *t < DOUBLE_CLICK && (p.x - at.x).hypot(p.y - at.y) < 6.0);
            let n = again.map_or(1, |c| c.3 + 1);
            self.last_click = Some((what, now, at, n));
            self.dragging = Some(what);
            mouse(press, at, button, n);
        } else {
            if self.dragging == Some(what) {
                self.dragging = None;
            }
            mouse(lift, at, button, self.last_click.filter(|c| c.0 == what).map_or(1, |c| c.3));
        }
    }

    /// macOS never refuses a release, so there's none to try again.
    pub fn settle(&mut self) {}

    pub fn repeat(&mut self, what: Hold) {
        if mouse_button(what).is_none() {
            keyboard(key(what), true, true, None);
        }
    }

    /// By what it is, so any keyboard layout will do.
    pub fn type_char(&mut self, c: char) {
        if c == ' ' {
            // The real key, which also presses buttons and plays videos.
            for down in [true, false] {
                keyboard(49, down, false, Some(0));
            }
            return;
        }
        let mut units = [0; 2];
        let units = c.encode_utf16(&mut units);
        for down in [true, false] {
            post(
                |s| unsafe { CGEventCreateKeyboardEvent(s, 0, down) },
                |e| unsafe {
                    CGEventSetFlags(e, 0);
                    CGEventKeyboardSetUnicodeString(e, units.len() as _, units.as_ptr());
                },
            );
        }
    }

    pub fn tap(&mut self, what: Tap) {
        let (code, command) = match what {
            Tap::Escape => (53, false),
            Tap::Enter => (36, false),
            Tap::Backspace => (51, false),
            Tap::Back => (33, true),
            Tap::Forward => (30, true),
            Tap::Launcher => (49, true),
        };
        if command {
            keyboard(COMMAND_KEY, true, false, Some(COMMAND));
        }
        for down in [true, false] {
            keyboard(code, down, false, command.then_some(COMMAND));
        }
        if command {
            keyboard(COMMAND_KEY, false, false, Some(0));
        }
    }
}

/// What's being typed into. macOS itself keeps keys from
/// other programs then, in password boxes and wherever else an app asks.
#[derive(Default)]
pub struct Focus(());

impl Focus {
    /// `None` until it's known. It doesn't look for the text cursor yet.
    pub fn look(&mut self, typing: bool) -> Option<crate::Focused> {
        // SAFETY: a plain query.
        typing.then(|| crate::Focused { private: unsafe { IsSecureEventInputEnabled() }, text: None })
    }
}

/// Whether any mouse button is down.
pub fn mouse_down() -> bool {
    (0..3).any(|b| unsafe { CGEventSourceButtonState(0, b) })
}

pub fn near_pointer() -> Option<crate::Near> {
    let at = pointer();
    near((at.x as i32, at.y as i32))
}

pub fn near(global: (i32, i32)) -> Option<crate::Near> {
    let (at, mut id, mut n) = (Point { x: global.0 as f64, y: global.1 as f64 }, 0, 0);
    // SAFETY: plain queries, with room for the one display asked for.
    let b = unsafe {
        if CGGetDisplaysWithPoint(at, 1, &mut id, &mut n) != 0 || n == 0 {
            return None;
        }
        CGDisplayBounds(id)
    };
    let (w, h) = (b.size.x as f32, b.size.y as f32);
    // Below the menu bar.
    Some(crate::Near { screen: id as u64, at: ((at.x - b.origin.x) as f32, (at.y - b.origin.y) as f32), global, room: (0.0, 38.0, w, h), height: h })
}

/// Keeps a window from taking the keyboard when it's clicked.
///
/// # Safety
/// `view` is its live NSView, on the main thread.
pub unsafe fn float(view: *mut c_void) {
    // SAFETY: the messages match the methods' types, and a nil window ignores them.
    unsafe {
        let get: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
        let set: extern "C" fn(*mut c_void, *mut c_void, bool) = std::mem::transmute(objc_msgSend as *const ());
        let window = get(view, sel_registerName(c"window".as_ptr()));
        set(window, sel_registerName(c"setBecomesKeyOnlyIfNeeded:".as_ptr()), true);
    }
}

/// Puts a window at this place, given like `near`'s. GPUI hears of it at
/// once, so not while it's busy.
///
/// # Safety
/// `view` is its live NSView, on the main thread.
pub unsafe fn move_window(view: *mut c_void, near: &crate::Near, (x, y, _, _): (f32, f32, f32, f32)) {
    // SAFETY: the messages match the methods' types, and a nil window ignores them.
    unsafe {
        let get: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
        let set: extern "C" fn(*mut c_void, *mut c_void, Point) = std::mem::transmute(objc_msgSend as *const ());
        let window = get(view, sel_registerName(c"window".as_ptr()));
        // AppKit counts up from the bottom of the main screen.
        let (on, main) = (CGDisplayBounds(near.screen as u32), CGDisplayBounds(CGMainDisplayID()));
        let to = Point { x: on.origin.x + x as f64, y: main.size.y - (on.origin.y + y as f64) };
        set(window, sel_registerName(c"setFrameTopLeftPoint:".as_ptr()), to);
    }
}

/// Puts the pointer somewhere in a window of ours, `at` from the top left of what
/// it draws, which is `height` tall.
///
/// # Safety
/// `view` is its live NSView, on the main thread.
pub unsafe fn point_in(view: *mut c_void, at: (f32, f32), height: f32, _scale: f32) {
    // SAFETY: the messages match the methods' types.
    let (on_screen, main) = unsafe {
        let get: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
        let convert: extern "C" fn(*mut c_void, *mut c_void, Point) -> Point = std::mem::transmute(objc_msgSend as *const ());
        let window = get(view, sel_registerName(c"window".as_ptr()));
        if window.is_null() {
            return;
        }
        // AppKit counts up from the bottom, of the window and of the main screen.
        (convert(window, sel_registerName(c"convertPointToScreen:".as_ptr()), Point { x: at.0 as f64, y: (height - at.1) as f64 }), CGDisplayBounds(CGMainDisplayID()))
    };
    mouse(5, Point { x: on_screen.x, y: main.size.y - on_screen.y }, 0, 0);
}

/// The app whose window is on top, by the list of windows, which needs no
/// permission and is always up to date.
pub fn front() -> Option<crate::Front> {
    const ON_SCREEN: u32 = 1;
    const MENU_BAR: i32 = 24;
    let mut windows = Vec::new();
    // SAFETY: the keys and types are the documented ones, whatever is missing is
    // skipped, and the list outlives what's read from it.
    unsafe {
        let list = CGWindowListCopyWindowInfo(ON_SCREEN, 0);
        if list.is_null() {
            return None;
        }
        for i in 0..CFArrayGetCount(list) {
            let w = CFArrayGetValueAtIndex(list, i);
            let number = |key| {
                let (n, mut v) = (CFDictionaryGetValue(w, key), 0i32);
                (!n.is_null() && CFNumberGetValue(n, 3, (&raw mut v).cast())).then_some(v)
            };
            let (at, mut r) = (CFDictionaryGetValue(w, kCGWindowBounds), Rect::default());
            if let (Some(layer), Some(pid)) = (number(kCGWindowLayer), number(kCGWindowOwnerPID))
                && !at.is_null()
                && CGRectMakeWithDictionaryRepresentation(at, &mut r)
            {
                windows.push((layer, pid, r));
            }
        }
        CFRelease(list);
    }
    // Some apps keep a window of a dot or so.
    let (_, pid, r) = *windows.iter().find(|(layer, _, r)| *layer == 0 && r.size.x > 100.0 && r.size.y > 100.0)?;
    let middle = Point { x: r.origin.x + r.size.x / 2.0, y: r.origin.y + r.size.y / 2.0 };
    let (mut id, mut n) = (0, 0);
    // SAFETY: room for the one display asked for.
    let screen = unsafe { (CGGetDisplaysWithPoint(middle, 1, &mut id, &mut n) == 0 && n > 0).then(|| CGDisplayBounds(id)) };
    let fills = screen.is_some_and(|s| {
        let bar = windows.iter().any(|(layer, _, b)| *layer == MENU_BAR && b.size.x >= s.size.x && b.origin.x == s.origin.x && (b.origin.y - s.origin.y).abs() < 1.0);
        // Beside a camera, full screen starts a little lower.
        !bar && r.size.x >= s.size.x && r.size.y >= s.size.y - 40.0
    });
    let mut path = [0u8; 4096];
    // SAFETY: a buffer and its length.
    let length = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
    let path = std::path::Path::new(std::str::from_utf8(path.get(..usize::try_from(length).ok().filter(|n| *n > 0)?)?).ok()?);
    // The outermost .app, since some have others inside.
    let path = path.ancestors().filter(|p| p.extension().is_some_and(|e| e == "app")).last().unwrap_or(path).to_path_buf();
    Some(crate::Front { process: pid as u32, game: says_game(&path), path, fills })
}

fn says_game(app: &std::path::Path) -> bool {
    const UTF8: u32 = 0x0800_0100;
    let path = app.as_os_str().as_encoded_bytes();
    let key = b"LSApplicationCategoryType";
    let mut text = [0 as std::ffi::c_char; 128];
    // SAFETY: made and let go here, with nothing used that's null or of another type.
    unsafe {
        let url = CFURLCreateFromFileSystemRepresentation(std::ptr::null(), path.as_ptr(), path.len() as isize, true);
        if url.is_null() {
            return false;
        }
        let info = CFBundleCopyInfoDictionaryForURL(url);
        CFRelease(url);
        if info.is_null() {
            return false;
        }
        let key = CFStringCreateWithBytes(std::ptr::null(), key.as_ptr(), key.len() as isize, UTF8, false);
        let kind = CFDictionaryGetValue(info, key);
        let read = !kind.is_null() && CFGetTypeID(kind) == CFStringGetTypeID() && CFStringGetCString(kind, text.as_mut_ptr(), text.len() as isize, UTF8);
        CFRelease(key);
        CFRelease(info);
        // "public.app-category.games", or a kind of them, such as "puzzle-games".
        read && std::ffi::CStr::from_ptr(text.as_ptr()).to_bytes().ends_with(b"games")
    }
}

/// Folders games are installed in, beyond the ones known by name.
pub fn game_folders() -> Vec<std::path::PathBuf> {
    Vec::new()
}

/// Lets go of something another process left held.
pub fn release(what: Hold) {
    match mouse_button(what) {
        Some((button, _, lift, _)) => mouse(lift, pointer(), button, 1),
        None => keyboard(key(what), false, false, None),
    }
}

/// macOS 27.3's way to ask about every app, not just some: an option and its
/// value. Nothing before it has them.
fn every_app() -> Option<(*const c_void, *const c_void)> {
    let constant = |name: &std::ffi::CStr| {
        // SAFETY: a lookup by name, of a constant that holds a CFStringRef.
        unsafe {
            let p = libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) as *const *const c_void;
            p.as_ref().copied()
        }
    };
    Some((constant(c"kAXTrustedCheckOptionTargetBundleIdentifier")?, constant(c"kAXTrustedCheckTargetAllApplications")?))
}

/// From 27.3, macOS never shows an app like ours its message, nor lists it
/// until a person adds it. Its page has another name too.
pub fn adds_by_hand() -> bool {
    every_app().is_some()
}

fn trusted(ask: bool) -> bool {
    // SAFETY: a dictionary of constants, made and let go.
    unsafe {
        let (mut keys, mut values) = (Vec::new(), Vec::new());
        // Without it, being let into one app would count as all of them.
        if let Some((key, value)) = every_app() {
            keys.push(key);
            values.push(value);
        }
        if ask {
            keys.push(kAXTrustedCheckOptionPrompt);
            values.push(kCFBooleanTrue);
        }
        let options = CFDictionaryCreate(std::ptr::null(), keys.as_ptr(), values.as_ptr(), keys.len() as isize, &raw const kCFTypeDictionaryKeyCallBacks, &raw const kCFTypeDictionaryValueCallBacks);
        let ok = AXIsProcessTrustedWithOptions(options);
        CFRelease(options);
        ok
    }
}

/// Whether macOS lets this app move the pointer and press keys.
pub fn allowed() -> bool {
    trusted(false)
}

/// Whether one of Steam's controllers is connected. It's only looked up, not
/// opened, so it needs no permission.
pub fn steam_controller() -> bool {
    static VALVE: i32 = 0x28de;
    const INT: isize = 3;
    // SAFETY: a dictionary asking for one maker's devices, which the lookup lets
    // go of. The number and what's found are let go here.
    unsafe {
        let matching = IOServiceMatching(c"IOHIDDevice".as_ptr());
        if matching.is_null() {
            return false;
        }
        let key = CFStringCreateWithCString(std::ptr::null(), c"VendorID".as_ptr(), 0x0800_0100);
        let maker = CFNumberCreate(std::ptr::null(), INT, (&raw const VALVE).cast());
        CFDictionarySetValue(matching, key, maker);
        CFRelease(key);
        CFRelease(maker);
        let found = IOServiceGetMatchingService(0, matching);
        found != 0 && IOObjectRelease(found) == 0
    }
}

/// Whether macOS lets this app read what says it's a mouse or a keyboard, as it
/// was when this program first asked: macOS keeps a no until the program ends.
/// `Listening` finds out about a yes since then.
pub fn may_listen() -> bool {
    // SAFETY: a plain question.
    unsafe { IOHIDCheckAccess(LISTEN) == 0 }
}

/// Notices being allowed to listen while running. Allowing Accessibility can
/// allow this too, so it isn't only after asking for it.
#[derive(Default)]
pub struct Listening(Option<std::process::Child>);

impl Listening {
    /// Whether it's allowed by now. It never waits: a new copy of the app is
    /// started to ask, and has answered by the next call or the one after.
    pub fn look(&mut self) -> bool {
        if may_listen() {
            return true;
        }
        let Some(asking) = &mut self.0 else {
            let quiet = std::process::Stdio::null;
            self.0 = std::env::current_exe().ok().and_then(|exe| std::process::Command::new(exe).arg(crate::MAY_LISTEN).stdin(quiet()).stdout(quiet()).stderr(quiet()).spawn().ok());
            return false;
        };
        let Ok(ended) = asking.try_wait() else {
            self.0 = None;
            return false;
        };
        let Some(ended) = ended else { return false };
        self.0 = None;
        if ended.code() != Some(crate::LISTENS) {
            return false;
        }
        // Asking for it, unlike checking, gets this program a new answer. It's
        // allowed already, so macOS shows nothing.
        // SAFETY: a plain request.
        unsafe { IOHIDRequestAccess(LISTEN) };
        may_listen()
    }
}

/// Puts the app in System Settings' list, with macOS's own message where it
/// still has one to show. It skips it soon after another was denied, so the list
/// is opened too, unless that message will lead there.
pub fn ask_permission(what: crate::Permission) {
    // SAFETY: a plain question, then a plain request.
    let never_asked = what == crate::Permission::InputMonitoring && unsafe { IOHIDCheckAccess(LISTEN) == 2 };
    match what {
        crate::Permission::Accessibility => {
            trusted(true);
        }
        crate::Permission::InputMonitoring => {
            // SAFETY: as above.
            unsafe { IOHIDRequestAccess(LISTEN) };
        }
    }
    if !never_asked {
        open_privacy(what);
    }
}

/// Makes a window of ours small, at the right of its screen and above others, so
/// System Settings can be seen beside it. `None` puts it back in the middle, `w`
/// by `h` either way. GPUI hears of it at once, so not from inside anything of its.
///
/// # Safety
/// `view` is its live NSView, on the main thread.
pub unsafe fn set_beside(view: *mut c_void, (w, h): (f32, f32), beside: bool) {
    // SAFETY: the messages match the methods' types, and a nil window ignores them.
    unsafe {
        let get: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
        let level: extern "C" fn(*mut c_void, *mut c_void, isize) = std::mem::transmute(objc_msgSend as *const ());
        let size: extern "C" fn(*mut c_void, *mut c_void, Point) = std::mem::transmute(objc_msgSend as *const ());
        let window = get(view, sel_registerName(c"window".as_ptr()));
        level(window, sel_registerName(c"setLevel:".as_ptr()), if beside { 3 } else { 0 });
        size(window, sel_registerName(c"setContentSize:".as_ptr()), Point { x: w as f64, y: h as f64 });
        if beside {
            let Some(near) = near_pointer() else { return };
            let (_, top, right, bottom) = near.room;
            let y = (top + (bottom - top - h) / 2.0).max(top + 8.0);
            move_window(view, &near, (right - w - 16.0, y - 14.0, w, h));
        } else {
            get(window, sel_registerName(c"center".as_ptr()));
        }
    }
}

/// System Settings, at the list for it.
pub fn open_privacy(what: crate::Permission) {
    let list = match what {
        crate::Permission::Accessibility => "Privacy_Accessibility",
        crate::Permission::InputMonitoring => "Privacy_ListenEvent",
    };
    let _ = std::process::Command::new("/usr/bin/open").arg(format!("x-apple.systempreferences:com.apple.preference.security?{list}")).status();
}

pub fn prepare() {}

pub fn started() {}

pub fn let_front(_: u32) {}

/// Keeps macOS from slowing down an app that has no window in front.
pub fn stay_responsive() {
    type Get = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
    type Text = unsafe extern "C" fn(*mut c_void, *mut c_void, *const std::ffi::c_char) -> *mut c_void;
    type Begin = unsafe extern "C" fn(*mut c_void, *mut c_void, u64, *mut c_void) -> *mut c_void;
    #[allow(clippy::missing_transmute_annotations)]
    // SAFETY: documented Foundation calls with their real signatures. The
    // activity is kept for as long as the app runs.
    unsafe {
        let send = objc_msgSend as unsafe extern "C" fn();
        let (get, text, begin): (Get, Text, Begin) = (std::mem::transmute(send), std::mem::transmute(send), std::mem::transmute(send));
        let info = get(objc_getClass(c"NSProcessInfo".as_ptr()), sel_registerName(c"processInfo".as_ptr()));
        let why = text(objc_getClass(c"NSString".as_ptr()), sel_registerName(c"stringWithUTF8String:".as_ptr()), c"Reading game controllers".as_ptr());
        // User-initiated, allowing the computer to sleep; latency critical.
        const OPTIONS: u64 = (0x00FF_FFFF & !(1 << 20)) | 0xFF_0000_0000;
        let activity = begin(info, sel_registerName(c"beginActivityWithOptions:reason:".as_ptr()), OPTIONS, why);
        get(activity, sel_registerName(c"retain".as_ptr()));
    }
}

/// So that Ctrl+C in a terminal ends the app and not its guard.
pub fn detach(c: &mut std::process::Command) {
    std::os::unix::process::CommandExt::process_group(c, 0);
}

/// Whether an app is whole, ours, and signed by Awesome Machinery with the
/// certificate Apple gives for apps outside its store.
pub fn check_signed(app: &std::path::Path) -> Result<(), String> {
    const OURS: &str = "=anchor apple generic and identifier \"com.controllereverywhere.mac\" and certificate 1[field.1.2.840.113635.100.6.2.6] exists and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and certificate leaf[subject.OU] = \"Q8QUDQ638Y\"";
    let said = std::process::Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict", "-R", OURS]).arg(app).output().map_err(|e| e.to_string())?;
    if said.status.success() { Ok(()) } else { Err(format!("not signed by us: {}", String::from_utf8_lossy(&said.stderr).trim())) }
}

/// Ends the copy of this app that's inside `app`.
pub fn end_in(app: &std::path::Path) {
    let program = app.join("Contents/MacOS/ControllerEverywhere");
    let Ok(program) = std::fs::canonicalize(program) else { return };
    let mut pids = vec![0i32; 8192];
    // SAFETY: buffers with their sizes, plain queries, and our own programs.
    unsafe {
        let n = libc::proc_listallpids(pids.as_mut_ptr().cast(), (pids.len() * 4) as i32).max(0) as usize;
        for pid in pids.into_iter().take(n) {
            let mut path = [0u8; 4096];
            let length = libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32).max(0) as usize;
            if length > 0 && path[..length] == *program.as_os_str().as_encoded_bytes() {
                libc::kill(pid, libc::SIGKILL);
            }
        }
    }
}

/// Ends another copy of this app that's running for the same person. Not the
/// copies it started: its guard lets go of what it held, and they end after it.
pub fn end_other() {
    let mut pids = vec![0i32; 8192];
    // SAFETY: buffers with their sizes, and plain queries.
    let ours: Vec<(i32, i32)> = unsafe {
        let n = libc::proc_listallpids(pids.as_mut_ptr().cast(), (pids.len() * 4) as i32).max(0) as usize;
        let of = |pid: i32| {
            let (mut path, mut info): (_, libc::proc_bsdinfo) = ([0u8; 4096], std::mem::zeroed());
            let length = libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32).max(0) as usize;
            let size = size_of::<libc::proc_bsdinfo>() as i32;
            let known = path[..length].ends_with(b"/ControllerEverywhere") && libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) == size;
            (known && info.pbi_uid == libc::getuid()).then_some((pid, info.pbi_ppid as i32))
        };
        pids.iter().take(n).filter_map(|p| of(*p)).collect()
    };
    let me = std::process::id() as i32;
    for (pid, parent) in &ours {
        if *pid != me && !ours.iter().any(|(p, _)| p == parent) {
            // SAFETY: one of our own programs, by its path.
            unsafe { libc::kill(*pid, libc::SIGTERM) };
        }
    }
}

/// Whether a program of this person's is still running.
pub fn running(process: u32) -> bool {
    // SAFETY: signal 0 only asks.
    unsafe { libc::kill(process as i32, 0) == 0 }
}

pub struct SingleInstance(#[allow(dead_code)] std::fs::File);

impl SingleInstance {
    /// `None` when another copy is running. Freed by the system if this one dies.
    pub fn take() -> Option<Self> {
        use std::os::fd::AsRawFd;
        let path = std::env::temp_dir().join("controller-everywhere.lock");
        let file = std::fs::File::options().create(true).truncate(false).write(true).open(path).ok()?;
        (unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0).then_some(Self(file))
    }
}

/// macOS has no controller navigation of its own to keep quiet.
pub struct Quiet;
impl Quiet {
    pub fn start() -> Self {
        Self
    }
    pub fn set(&self, _: bool) {}
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventTapCreate(tap: u32, place: u32, options: u32, mask: u64, seen: extern "C" fn(*const c_void, u32, *mut c_void, *mut c_void) -> *mut c_void, with: *mut c_void) -> *mut c_void;
    fn CGEventTapEnable(tap: *mut c_void, on: bool);
    fn CGEventGetIntegerValueField(event: *mut c_void, field: u32) -> i64;
    fn CFMachPortCreateRunLoopSource(alloc: *const c_void, port: *mut c_void, order: isize) -> *mut c_void;
    fn CFRunLoopGetCurrent() -> *mut c_void;
    fn CFRunLoopAddSource(to: *mut c_void, source: *mut c_void, mode: *const c_void);
    fn CFRunLoopRun();
    static kCFRunLoopCommonModes: *const c_void;
}

/// Notices Steam moving the pointer or clicking, while it's asked to. macOS says
/// which program sent each. Keys aren't looked at.
#[derive(Default)]
pub struct Others(Option<usize>, bool);

static SENDER: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

extern "C" fn on_mouse(_: *const c_void, _: u32, event: *mut c_void, _: *mut c_void) -> *mut c_void {
    /// kCGEventSourceUnixProcessID. A real mouse has none.
    const FROM: u32 = 41;
    if !event.is_null() {
        // SAFETY: macOS's own event, for the length of this call.
        let from = unsafe { CGEventGetIntegerValueField(event, FROM) } as i32;
        if from != 0 && from != std::process::id() as i32 {
            SENDER.store(from, std::sync::atomic::Ordering::Relaxed);
        }
    }
    event
}

impl Others {
    /// Looks only while `on`, on a thread of its own. It only watches, so
    /// nobody's mouse waits for it.
    pub fn set(&mut self, on: bool) {
        if on == self.1 {
            return;
        }
        self.1 = on;
        let tap = *self.0.get_or_insert_with(|| {
            let (tell, told) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                /// Moves, drags, the buttons and the wheel.
                const MOUSE: u64 = 0b1110 << 24 | 1 << 22 | 0b1111_1110;
                // SAFETY: made on this thread, which keeps them until the app ends.
                unsafe {
                    let tap = CGEventTapCreate(1, 1, 1, MOUSE, on_mouse, std::ptr::null_mut());
                    let _ = tell.send(tap as usize);
                    if !tap.is_null() {
                        CFRunLoopAddSource(CFRunLoopGetCurrent(), CFMachPortCreateRunLoopSource(std::ptr::null(), tap, 0), kCFRunLoopCommonModes);
                        CFRunLoopRun();
                    }
                }
            });
            told.recv().unwrap_or(0)
        });
        if tap != 0 {
            // SAFETY: made above, and never let go.
            unsafe { CGEventTapEnable(tap as *mut c_void, on) };
        }
    }

    /// Whether Steam has moved anything since the last call.
    pub fn moved(&self) -> bool {
        let from = SENDER.swap(0, std::sync::atomic::Ordering::Relaxed);
        if from == 0 {
            return false;
        }
        let mut path = [0u8; 4096];
        // SAFETY: a buffer and its length.
        let n = unsafe { libc::proc_pidpath(from, path.as_mut_ptr().cast(), path.len() as u32) };
        let path = String::from_utf8_lossy(&path[..n.max(0) as usize]).to_lowercase();
        path.rsplit('/').next().is_some_and(|name| name.starts_with("steam")) || path.contains("/steam.app/")
    }

    /// `moved` already knows that it's Steam.
    pub fn steam() -> bool {
        true
    }
}
