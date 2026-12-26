//! Phase 0.4 probe: which macOS prompts can be answered with simulated input?
//!
//! Drives the pointer from a controller with CGEvent, as the app would without
//! a driver, and opens harmless prompts one at a time. Every one is to be
//! cancelled or denied. No real password is needed, or should be typed.
//!
//!   mac-prompts            every test
//!   mac-prompts admin ...  only those named
//!   mac-prompts --check    permissions and tools only; nothing is shown or sent

use std::ffi::{CStr, c_void};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use sdl3_sys::everything::*;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Point {
    x: f64,
    y: f64,
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceCreate(state: i32) -> *mut c_void;
    fn CGEventCreate(source: *const c_void) -> *mut c_void;
    fn CGEventGetLocation(event: *const c_void) -> Point;
    fn CGEventCreateMouseEvent(source: *const c_void, kind: u32, at: Point, button: u32) -> *mut c_void;
    fn CGEventCreateKeyboardEvent(source: *const c_void, key: u16, down: bool) -> *mut c_void;
    fn CGEventSetIntegerValueField(event: *mut c_void, field: u32, value: i64);
    fn CGEventPost(tap: u32, event: *const c_void);
    fn CGPreflightPostEventAccess() -> bool;
    fn CGRequestPostEventAccess() -> bool;
    fn CGGetDisplaysWithPoint(at: Point, max: u32, displays: *mut u32, count: *mut u32) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopDefaultMode: *const c_void;
    fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, one: u8) -> i32;
    fn CFRelease(object: *const c_void);
}

const LEFT_DOWN: u32 = 1;
const LEFT_UP: u32 = 2;
const MOVED: u32 = 5;
const DRAGGED: u32 = 6;
const CLICK_STATE: u32 = 1;
const ESCAPE: u16 = 53;
/// "abc", by key position on a US layout.
const ABC: [u16; 3] = [0, 11, 8];

/// The two ways to send an event: as if from hardware, or into this login
/// session. A prompt may take one and not the other.
#[derive(Clone, Copy, PartialEq)]
enum Route {
    Hardware,
    Session,
}

impl Route {
    fn name(self) -> &'static str {
        match self {
            Route::Hardware => "hardware",
            Route::Session => "session",
        }
    }
    fn state(self) -> i32 {
        match self {
            Route::Hardware => 1,
            Route::Session => 0,
        }
    }
    fn tap(self) -> u32 {
        match self {
            Route::Hardware => 0,
            Route::Session => 1,
        }
    }
}

fn location() -> Point {
    unsafe {
        let e = CGEventCreate(std::ptr::null());
        let p = CGEventGetLocation(e);
        CFRelease(e);
        p
    }
}

fn on_a_display(p: Point) -> bool {
    let (mut id, mut n) = (0, 0);
    unsafe { CGGetDisplaysWithPoint(p, 1, &mut id, &mut n) == 0 && n > 0 }
}

struct Driver {
    route: Route,
    stick: (f64, f64),
    down: bool,
    /// Pointer input is sent only while a prompt is up.
    live: bool,
    clicks: u32,
    last: Option<(&'static str, Instant)>,
    pads: Vec<*mut SDL_Gamepad>,
}

impl Driver {
    fn mouse(&self, kind: u32, at: Point) {
        unsafe {
            let source = CGEventSourceCreate(self.route.state());
            let e = CGEventCreateMouseEvent(source, kind, at, 0);
            if kind == LEFT_DOWN || kind == LEFT_UP {
                CGEventSetIntegerValueField(e, CLICK_STATE, 1);
            }
            CGEventPost(self.route.tap(), e);
            CFRelease(e);
            if !source.is_null() {
                CFRelease(source);
            }
        }
    }

    fn key(&self, code: u16) {
        for down in [true, false] {
            unsafe {
                let source = CGEventSourceCreate(self.route.state());
                let e = CGEventCreateKeyboardEvent(source, code, down);
                CGEventPost(self.route.tap(), e);
                CFRelease(e);
                if !source.is_null() {
                    CFRelease(source);
                }
            }
            std::thread::sleep(Duration::from_millis(12));
        }
    }

    fn release(&mut self) {
        if self.down {
            self.down = false;
            self.mouse(LEFT_UP, location());
        }
    }

    /// One turn, about 5 ms. The button pressed, if any.
    fn turn(&mut self, dt: f64) -> Option<SDL_GamepadButton> {
        let mut pressed = None;
        unsafe {
            CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.0, 0);
            let mut e = SDL_Event::default();
            while SDL_PollEvent(&mut e) {
                match SDL_EventType(e.r#type) {
                    SDL_EVENT_QUIT => {
                        self.release();
                        println!("\nStopped.");
                        std::process::exit(130);
                    }
                    SDL_EVENT_GAMEPAD_ADDED => {
                        let g = SDL_OpenGamepad(e.gdevice.which);
                        if !g.is_null() {
                            println!("Controller: {}", CStr::from_ptr(SDL_GetGamepadName(g)).to_string_lossy());
                            self.pads.push(g);
                        }
                    }
                    SDL_EVENT_GAMEPAD_REMOVED => {
                        self.stick = (0.0, 0.0);
                        self.release();
                    }
                    SDL_EVENT_GAMEPAD_AXIS_MOTION => {
                        let v = e.gaxis.value as f64 / 32767.0;
                        match SDL_GamepadAxis(e.gaxis.axis as i32) {
                            SDL_GAMEPAD_AXIS_LEFTX => self.stick.0 = v,
                            SDL_GAMEPAD_AXIS_LEFTY => self.stick.1 = v,
                            _ => {}
                        }
                    }
                    SDL_EVENT_GAMEPAD_BUTTON_DOWN | SDL_EVENT_GAMEPAD_BUTTON_UP => {
                        let button = SDL_GamepadButton(e.gbutton.button as i32);
                        if e.gbutton.down {
                            pressed = Some(button);
                        }
                        if self.live {
                            self.act(button, e.gbutton.down);
                        }
                    }
                    _ => {}
                }
            }
        }
        if self.live {
            let tilt = self.stick.0.hypot(self.stick.1);
            if tilt > 0.18 {
                let t = ((tilt - 0.18) / 0.82).min(1.0);
                let step = 1500.0 * t * t * dt / tilt;
                let from = location();
                let to = Point { x: from.x + self.stick.0 * step, y: from.y + self.stick.1 * step };
                if on_a_display(to) {
                    self.mouse(if self.down { DRAGGED } else { MOVED }, to);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(5));
        pressed
    }

    fn act(&mut self, button: SDL_GamepadButton, down: bool) {
        match button {
            SDL_GAMEPAD_BUTTON_SOUTH if down && !self.down => {
                self.down = true;
                self.clicks += 1;
                self.last = Some(("click", Instant::now()));
                self.mouse(LEFT_DOWN, location());
            }
            SDL_GAMEPAD_BUTTON_SOUTH if !down => {
                self.release();
                self.last = Some(("click", Instant::now()));
            }
            SDL_GAMEPAD_BUTTON_EAST if down => {
                self.last = Some(("Escape key", Instant::now()));
                self.key(ESCAPE);
            }
            SDL_GAMEPAD_BUTTON_WEST if down => ABC.iter().for_each(|k| self.key(*k)),
            SDL_GAMEPAD_BUTTON_NORTH if down => {
                // Let go the way it was pressed before changing over.
                self.release();
                self.route = if self.route == Route::Hardware { Route::Session } else { Route::Hardware };
                println!("   now sending by the {} route", self.route.name());
            }
            _ => {}
        }
    }

    /// Turns until `done` gives something, or `limit` passes.
    fn until<T>(&mut self, limit: Duration, mut done: impl FnMut(Option<SDL_GamepadButton>) -> Option<T>) -> Option<T> {
        let start = Instant::now();
        let mut last = Instant::now();
        while start.elapsed() < limit {
            let dt = last.elapsed().as_secs_f64().min(0.05);
            last = Instant::now();
            let pressed = self.turn(dt);
            if let Some(t) = done(pressed) {
                return Some(t);
            }
        }
        None
    }

    fn yes(&mut self, question: &str) -> &'static str {
        self.live = false;
        self.release();
        println!("   {question}  A = yes, B = no");
        self.until(Duration::from_secs(300), |b| match b {
            Some(SDL_GAMEPAD_BUTTON_SOUTH) => Some("yes"),
            Some(SDL_GAMEPAD_BUTTON_EAST) => Some("no"),
            _ => None,
        })
        .unwrap_or("not answered")
    }

    /// Waits for Menu to begin or View to skip.
    fn begin(&mut self, name: &str, what: &str) -> bool {
        self.live = false;
        self.release();
        println!("\n=== {name}\n   {what}\n\n   >>> WAITING: press Menu/Start on the controller to begin, or View/Back to skip");
        self.until(Duration::from_secs(900), |b| match b {
            Some(SDL_GAMEPAD_BUTTON_START) => {
                println!("   Started. The prompt should appear now.");
                Some(true)
            }
            Some(SDL_GAMEPAD_BUTTON_BACK) => {
                println!("   Skipped.");
                Some(false)
            }
            Some(other) => {
                let name = unsafe { CStr::from_ptr(SDL_GetGamepadStringForButton(other)) };
                println!("   got \"{}\"; the one to begin is \"start\", the one to skip is \"back\"", name.to_string_lossy());
                None
            }
            None => None,
        })
        .unwrap_or(false)
    }

    /// Runs what shows a prompt until it ends, and says what ended it.
    fn answer(&mut self, mut child: Child) -> (Option<i32>, String) {
        self.live = true;
        self.clicks = 0;
        self.last = None;
        let code = self.until(Duration::from_secs(90), |_| child.try_wait().ok().flatten().map(|s| s.code().unwrap_or(-1)));
        let ended = Instant::now();
        self.live = false;
        self.release();
        let by = match self.last {
            _ if code.is_none() => {
                let _ = child.kill();
                let _ = child.wait();
                "NOTHING GOT THROUGH in 90 seconds".to_string()
            }
            Some((what, at)) if ended.duration_since(at) < Duration::from_secs(2) => format!("closed right after a simulated {what}"),
            _ => "closed, but NOT by simulated input (real mouse, or by itself?)".to_string(),
        };
        (code, format!("{by}; {} clicks tried, {} route", self.clicks, self.route.name()))
    }
}

fn spawn(program: &str, args: &[&str]) -> Option<Child> {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| println!("   couldn't start {program}: {e}"))
        .ok()
}

const CONTACTS_ID: &str = "dev.spike.mac-prompts.contacts";

/// The little app that asks for Contacts. It's an app of its own so the
/// answer is recorded against it, not against your terminal.
fn contacts_app(dir: &Path) -> Result<PathBuf, String> {
    let app = dir.join("Prompt Test.app");
    let bin = app.join("Contents/MacOS");
    std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    let source = dir.join("ask-contacts.swift");
    std::fs::write(&source, include_str!("ask-contacts.swift")).map_err(|e| e.to_string())?;
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>{CONTACTS_ID}</string>
<key>CFBundleName</key><string>Prompt Test</string>
<key>CFBundleExecutable</key><string>ask-contacts</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSContactsUsageDescription</key><string>This is only a test. Please choose Don't Allow.</string>
</dict></plist>"#
    );
    std::fs::write(app.join("Contents/Info.plist"), plist).map_err(|e| e.to_string())?;
    let run = |program: &str, args: &[&std::ffi::OsStr]| {
        let out = Command::new(program).args(args).output().map_err(|e| format!("{program}: {e}"))?;
        if out.status.success() { Ok(()) } else { Err(format!("{program}: {}", String::from_utf8_lossy(&out.stderr))) }
    };
    run("swiftc", &["-O".as_ref(), source.as_ref(), "-o".as_ref(), bin.join("ask-contacts").as_ref()])?;
    run("codesign", &["--force".as_ref(), "--sign".as_ref(), "-".as_ref(), app.as_ref()])?;
    Ok(app)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = std::env::temp_dir().join("mac-prompts");
    let _ = std::fs::create_dir_all(&dir);
    let allowed = unsafe { CGPreflightPostEventAccess() };
    println!("Allowed to send simulated input: {}", if allowed { "yes" } else { "NO" });

    if args.iter().any(|a| a == "--check") {
        println!("Pointer is at {:?}", location());
        println!("Contacts test app: {}", contacts_app(&dir).map_or_else(|e| format!("FAILED: {e}"), |p| format!("built, {}", p.display())));
        return;
    }
    if !allowed {
        unsafe { CGRequestPostEventAccess() };
        println!("Turn on Accessibility for your terminal in System Settings > Privacy & Security > Accessibility,\nquit and reopen the terminal, then run this again. You can turn it off afterwards.");
        std::process::exit(1);
    }
    // Two copies would each send a click for every press. Held until we exit.
    let lock = std::fs::File::create(dir.join("running.lock"));
    if lock.as_ref().is_ok_and(|f| f.try_lock().is_err()) {
        println!("Another copy of this test is already running. Press Ctrl+C in its window first.");
        std::process::exit(1);
    }
    const TESTS: [&str; 6] = ["ordinary", "admin", "keychain", "privacy", "settings", "lock"];
    if let Some(bad) = args.iter().find(|a| !TESTS.contains(&a.as_str())) {
        println!("No test called {bad}. There are: {}", TESTS.join(", "));
        std::process::exit(2);
    }
    let wanted = |t: &str| args.is_empty() || args.iter().any(|a| a == t);

    unsafe {
        SDL_SetHint(SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS, c"1".as_ptr());
        // SDL's own drivers. The Steam one also turns off that controller's
        // built-in mouse, which would pass for simulated input here.
        SDL_SetHint(SDL_HINT_JOYSTICK_MFI, c"0".as_ptr());
        SDL_SetHint(SDL_HINT_JOYSTICK_HIDAPI_STEAM, c"1".as_ptr());
        if !SDL_Init(SDL_INIT_GAMEPAD) {
            println!("SDL could not start: {}", CStr::from_ptr(SDL_GetError()).to_string_lossy());
            std::process::exit(1);
        }
    }
    println!(
        "\nPlease don't touch the mouse, trackpad or keyboard during a test.\n\
         Left stick = pointer   A = click   B = Escape key   X = type abc   Y = switch sending route\n\
         Always choose Cancel, Deny or Don't Allow. Never type a real password.\n\
         If a click does nothing, press Y and try again. A test gives up after 90 seconds."
    );
    let mut d = Driver { route: Route::Hardware, stick: (0.0, 0.0), down: false, live: false, clicks: 0, last: None, pads: Vec::new() };
    let mut results: Vec<(&str, String)> = Vec::new();

    if wanted("ordinary") && d.begin("ordinary", "A plain dialog, to check the setup works. Click Cancel.") {
        if let Some(c) = spawn("osascript", &["-e", "display dialog \"Test: please click Cancel\" buttons {\"Cancel\", \"OK\"} default button \"OK\" cancel button \"Cancel\""]) {
            results.push(("ordinary dialog", d.answer(c).1));
        }
    }
    if wanted("admin") && d.begin("admin", "An administrator password prompt. If approved, it would only run `true`, which does nothing.\n   Click in the password box, press X to type abc, look for dots, then click Cancel.") {
        if let Some(c) = spawn("osascript", &["-e", "do shell script \"/usr/bin/true\" with prompt \"Test: please click Cancel.\" with administrator privileges"]) {
            let (code, how) = d.answer(c);
            let typed = d.yes("Did dots appear in the password box when you pressed X?");
            let note = if code == Some(0) { " (APPROVED, not cancelled)" } else { "" };
            results.push(("admin password", format!("{how}{note}; typing reached it: {typed}")));
        }
    }
    if wanted("keychain") && d.begin("keychain", "A keychain prompt, for a made-up item holding the word \"test\". Try X in its password box, then click Deny.") {
        let item = ["-a", "mac-prompts", "-s", "mac-prompts-test"];
        let security = |head: &str, tail: &[&str]| Command::new("security").arg(head).args(item).args(tail).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        // -T "" trusts no program with it, so reading it always asks.
        if security("add-generic-password", &["-w", "test", "-T", "", "-U"]) {
            if let Some(c) = spawn("security", &["find-generic-password", item[0], item[1], item[2], item[3], "-w"]) {
                let (_, how) = d.answer(c);
                let typed = d.yes("Did dots appear in the password box when you pressed X?");
                results.push(("keychain", format!("{how}; typing reached it: {typed}")));
            }
            if !security("delete-generic-password", &[]) {
                println!("   Couldn't delete the test item. Remove \"mac-prompts-test\" in Keychain Access.");
            }
        } else {
            results.push(("keychain", "not run: couldn't add the test item".into()));
        }
    }
    if wanted("privacy") && d.begin("privacy", "A permission prompt from a test app asking for Contacts. It never reads any. Click Don't Allow.") {
        match contacts_app(&dir) {
            Ok(app) => {
                let answer = dir.join("answer.txt");
                let _ = std::fs::remove_file(&answer);
                // Forgets this test app's earlier answer, and nobody else's.
                let forget = || Command::new("tccutil").args(["reset", "AddressBook", CONTACTS_ID]).stdout(Stdio::null()).stderr(Stdio::null()).status();
                let _ = forget();
                if let Some(c) = spawn("open", &["-n", "-W", &app.to_string_lossy(), "--args", &answer.to_string_lossy()]) {
                    let (_, how) = d.answer(c);
                    let said = std::fs::read_to_string(&answer).unwrap_or_else(|_| "no answer".into());
                    results.push(("privacy permission", format!("{how}; answer: {said}")));
                }
                let _ = forget();
            }
            Err(e) => results.push(("privacy permission", format!("not run: {e}"))),
        }
    }
    if wanted("settings") && d.begin("settings", "System Settings opens at Accessibility. Click the + under the list. If a password prompt or file window\n   opens, click Cancel. Change nothing. Press View/Back when done.") {
        let _ = Command::new("open").arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility").status();
        d.live = true;
        d.until(Duration::from_secs(120), |b| (b == Some(SDL_GAMEPAD_BUTTON_BACK)).then_some(()));
        let plus = d.yes("Did clicking + do something?");
        let cancel = d.yes("Could you cancel what it opened?");
        results.push(("system settings", format!("+ worked: {plus}; cancel worked: {cancel}; {} route", d.route.name())));
    }
    if wanted("lock") && d.begin("lock", "The lock screen. After pressing Menu, lock the Mac with Control-Command-Q. Try the stick, then A on the\n   password box, then X. Then unlock it yourself, as usual. You have 2 minutes; press View/Back once back.") {
        d.live = true;
        d.until(Duration::from_secs(120), |b| (b == Some(SDL_GAMEPAD_BUTTON_BACK)).then_some(()));
        let moved = d.yes("Did the pointer move on the lock screen?");
        let typed = d.yes("Did dots appear in its password box?");
        results.push(("lock screen", format!("pointer: {moved}; typing: {typed}; {} route", d.route.name())));
    }

    d.release();
    println!("\n===== SUMMARY =====");
    for (name, r) in &results {
        println!("{name:<20} {r}");
    }
    let version = Command::new("sw_vers").arg("-productVersion").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    println!("macOS {version}");
    unsafe { SDL_Quit() };
}
